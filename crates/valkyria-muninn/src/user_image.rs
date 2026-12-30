//! Content-aware, bounded decoding for the three user-facing image pickers.
//! Game resource packs and network skins keep their protocol-specific decoders.
use image::{DynamicImage, ImageDecoder, ImageFormat as F, ImageReader};
use std::path::Path;

pub(crate) const FORMATS: &[(&str, F)] = &[
    ("png", F::Png),
    ("apng", F::Png),
    ("jpg", F::Jpeg),
    ("jpeg", F::Jpeg),
    ("jpe", F::Jpeg),
    ("jfif", F::Jpeg),
    ("webp", F::WebP),
    ("bmp", F::Bmp),
    ("gif", F::Gif),
    ("tga", F::Tga),
    ("tif", F::Tiff),
    ("tiff", F::Tiff),
    ("ico", F::Ico),
    ("qoi", F::Qoi),
    ("dds", F::Dds),
    ("hdr", F::Hdr),
    ("exr", F::OpenExr),
    ("pam", F::Pnm),
    ("pnm", F::Pnm),
    ("ppm", F::Pnm),
    ("pgm", F::Pnm),
    ("pbm", F::Pnm),
    ("ff", F::Farbfeld),
];

fn ext(p: &Path) -> &str {
    p.extension().and_then(|v| v.to_str()).unwrap_or_default()
}
fn format(p: &Path) -> Option<F> {
    FORMATS
        .iter()
        .find(|(e, _)| ext(p).eq_ignore_ascii_case(e))
        .map(|(_, f)| *f)
}
pub(crate) fn supported(p: &Path) -> bool {
    format(p).is_some() || ext(p).eq_ignore_ascii_case("svg")
}
pub(crate) fn filter() -> String {
    let masks = FORMATS
        .iter()
        .map(|(e, _)| format!("*.{e}"))
        .chain(std::iter::once("*.svg".to_owned()))
        .collect::<Vec<_>>()
        .join(";");
    format!("Supported images\0{masks}\0All files\0*.*\0\0")
}

fn vector(path: &Path, max_side: u32) -> Result<DynamicImage, &'static str> {
    use resvg::{tiny_skia, usvg};
    if path.metadata().map_err(|_| "Cannot read SVG")?.len() > 4 * 1024 * 1024 {
        return Err("SVG exceeds 4 MiB");
    }
    let xml = std::fs::read_to_string(path).map_err(|_| "Invalid SVG")?;
    // Only draw the paths in this file. No external files, nested images or scripts.
    let opts = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(&xml, &opts).map_err(|_| "Invalid SVG")?;
    let size = tree.size();
    let scale = max_side as f32 / size.width().max(size.height());
    let (w, h) = (
        (size.width() * scale).round().max(1.) as u32,
        (size.height() * scale).round().max(1.) as u32,
    );
    let mut surface = tiny_skia::Pixmap::new(w, h).ok_or("SVG dimensions are too large")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut surface.as_mut(),
    );
    let mut rgba = surface.take();
    for pixel in rgba.chunks_exact_mut(4) {
        let a = pixel[3] as u32;
        if a > 0 {
            for c in &mut pixel[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Ok(DynamicImage::ImageRgba8(
        image::RgbaImage::from_raw(w, h, rgba).ok_or("Invalid SVG buffer")?,
    ))
}

pub(crate) fn decode(
    path: &Path,
    max_width: u32,
    max_height: u32,
    vector_size: u32,
) -> Result<DynamicImage, &'static str> {
    let meta = path.metadata().map_err(|_| "Cannot open image")?;
    if !meta.is_file() || meta.len() > 128 * 1024 * 1024 {
        return Err("Choose an image under 128 MiB");
    }
    if ext(path).eq_ignore_ascii_case("svg") {
        return vector(path, vector_size);
    }
    let mut reader = ImageReader::open(path)
        .map_err(|_| "Cannot open image")?
        .with_guessed_format()
        .map_err(|_| "Cannot identify image")?;
    if let Some(fmt) = format(path).filter(|_| reader.format().is_none()) {
        reader.set_format(fmt);
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(max_width);
    limits.max_image_height = Some(max_height);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits.clone());
    let mut decoder = reader
        .into_decoder()
        .map_err(|_| "Invalid, unsupported or oversized image")?;
    let (w, h) = decoder.dimensions();
    if w == 0
        || h == 0
        || w > max_width
        || h > max_height
        || u64::from(w) * u64::from(h) > 33_554_432
    {
        return Err("Image dimensions are too large");
    }
    limits
        .reserve(decoder.total_bytes())
        .map_err(|_| "Image too large to decode")?;
    decoder
        .set_limits(limits)
        .map_err(|_| "Image too large to decode")?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut decoded = DynamicImage::from_decoder(decoder).map_err(|_| "Cannot decode image")?;
    decoded.apply_orientation(orientation);
    Ok(decoded)
}
