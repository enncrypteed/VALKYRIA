//! Personal cape prints stay on this machine. Only normalized RGBA reaches the renderer.
use valkyria_ui::{
    overlay_state::OverlayRuntime,
    overlay_ui::wardrobe::{LOCAL_CAPES, LOCAL_PRINT, LocalAction, Wardrobe},
};
use image::{ImageFormat, RgbaImage, imageops::FilterType};
use std::{
    path::{Path, PathBuf},
    sync::{
        RwLock,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
};

const COUNT: usize = LOCAL_CAPES.len();
type Library = [Option<Vec<u8>>; COUNT];
static PRINTS: RwLock<Library> = RwLock::new([const { None }; COUNT]);
static REVISION: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn revision() -> usize {
    REVISION.load(Ordering::Acquire)
}

pub(crate) fn available(i: usize) -> bool {
    PRINTS.read().unwrap()[i].is_some()
}

// Static and animated prints share the same local-only slots. Animated
// copies are vertical PNG strips with one normalized frame per 12 Hz tick.
const STRIDE: usize = 160 * 256 * 4;
const MAX_TICKS: usize = 96;

pub(crate) fn animated(index: usize) -> bool {
    PRINTS
        .read()
        .unwrap()
        .get(index - LOCAL_PRINT)
        .and_then(Option::as_ref)
        .is_some_and(|p| p.len() > STRIDE)
}

fn frame(data: &[u8], time: f32) -> &[u8] {
    let start = ((time * 12.).round() as usize % (data.len() / STRIDE)) * STRIDE;
    &data[start..start + STRIDE]
}

pub(crate) fn pixels(index: usize, time: f32) -> Vec<u8> {
    PRINTS
        .read()
        .unwrap()
        .get(index - LOCAL_PRINT)
        .and_then(Option::as_ref)
        .map(|p| frame(p, time).to_vec())
        .unwrap_or_else(|| vec![0; STRIDE])
}

fn stored(file: &Path) -> Option<Vec<u8>> {
    let img = crate::user_image::decode(file, 160, 256 * MAX_TICKS as u32, 256).ok()?;
    (img.width() == 160 && img.height() % 256 == 0).then(|| img.into_rgba8().into_raw())
}

// Only exact cape-sized GIFs use this path. Other sizes keep the old static crop.
fn animation(file: &Path) -> Result<Option<RgbaImage>, &'static str> {
    use image::{AnimationDecoder, ImageDecoder, codecs::gif::GifDecoder};
    let f = std::fs::File::open(file).map_err(|_| "Cannot read GIF")?;
    if f.metadata().map_err(|_| "Cannot read GIF")?.len() > 16 * 1024 * 1024 {
        return Err("GIF exceeds 16 MiB");
    }
    let mut decoder = GifDecoder::new(std::io::BufReader::new(f)).map_err(|_| "Invalid GIF")?;
    if decoder.dimensions() != (160, 256) {
        return Ok(None);
    }
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(32 * 1024 * 1024);
    decoder.set_limits(limits).map_err(|_| "GIF too large")?;
    let mut data = Vec::new();
    let mut elapsed = 0.0;
    for (i, f) in decoder.into_frames().enumerate() {
        if i >= 240 {
            return Err("Too many GIF frames");
        }
        let f = f.map_err(|_| "Invalid GIF frame")?;
        let (num, den) = f.delay().numer_denom_ms();
        elapsed += if num == 0 {
            1000. / 12.
        } else {
            f64::from(num) / f64::from(den)
        };
        let end = ((elapsed * 0.012).round() as usize).max(1);
        if end > MAX_TICKS {
            return Err("GIF exceeds 8 seconds");
        }
        let image = f.into_buffer();
        if image.dimensions() != (160, 256) {
            return Err("Invalid GIF size");
        }
        while data.len() / STRIDE < end {
            data.extend_from_slice(image.as_raw());
        }
    }
    if data.is_empty() || data.chunks_exact(4).all(|p| p[3] == 0) {
        return Err("Empty GIF");
    }
    Ok(Some(
        RgbaImage::from_raw(160, (data.len() / 640) as u32, data).ok_or("Invalid GIF")?,
    ))
}

fn path(root: &Path, i: usize) -> PathBuf {
    root.join("local-capes")
        .join(format!("cape-{:02}.png", i + 1))
}

fn read_library(root: &Path) -> Library {
    std::array::from_fn(|i| {
        let file = path(root, i);
        if !file.is_file() {
            return None;
        }
        stored(&file)
    })
}

pub(crate) fn load(root: &Path, wardrobe: &mut Wardrobe) {
    let images = read_library(root);
    let mask = images.each_ref().map(Option::is_some);
    *PRINTS.write().unwrap() = images;
    REVISION.fetch_add(1, Ordering::Release);
    wardrobe.local_result(mask, Ok(None));
}

fn normalize(file: &Path) -> Result<RgbaImage, &'static str> {
    if file
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("gif"))
        && let Some(strip) = animation(file)?
    {
        return Ok(strip);
    }
    let mut image = crate::user_image::decode(file, 8192, 8192, 1024)?;
    let (w, h) = (image.width(), image.height());
    // Standard cape atlas. Extract the outside face, excluding the side seam.
    if w >= 64 && w % 64 == 0 && w == h * 2 {
        let unit = w / 64;
        image = image.crop_imm(unit, unit, 10 * unit, 16 * unit);
    }
    // Crop before resizing to avoid a huge intermediate for very narrow images.
    let (w, h) = (image.width(), image.height());
    let cw = w.min((h * 5 / 8).max(1));
    let ch = h.min((w * 8 / 5).max(1));
    if (cw, ch) != (w, h) {
        image = image.crop_imm((w - cw) / 2, (h - ch) / 2, cw, ch);
    }
    let filter = if image.width() <= 160 && image.height() <= 256 {
        FilterType::Nearest
    } else {
        FilterType::Lanczos3
    };
    let art = image.resize_exact(160, 256, filter).into_rgba8();
    if art.pixels().all(|p| p[3] == 0) {
        return Err("Image is transparent");
    }
    Ok(art)
}

type Change = (usize, Option<Vec<u8>>);
type ResultMsg = Result<Option<Change>, &'static str>;

fn import(root: &Path, source: &Path) -> ResultMsg {
    let image = normalize(source)?;
    let pixels = image.as_raw();
    if let Some(i) = PRINTS
        .read()
        .unwrap()
        .iter()
        .position(|v| v.as_ref() == Some(pixels))
    {
        return Ok(Some((i, Some(image.into_raw()))));
    }
    let mut bytes = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, ImageFormat::Png)
        .map_err(|_| "Cannot encode cape")?;
    std::fs::create_dir_all(root.join("local-capes")).map_err(|_| "Cannot create cape folder")?;
    for i in 0..COUNT {
        if available(i) {
            continue;
        }
        let dest = path(root, i);
        let mut f = match std::fs::File::create_new(&dest) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err("Cannot save cape"),
        };
        use std::io::Write;
        if f.write_all(bytes.get_ref())
            .and_then(|_| f.sync_all())
            .is_err()
        {
            drop(f);
            let _ = std::fs::remove_file(dest);
            return Err("Cannot save cape");
        }
        return Ok(Some((i, Some(image.into_raw()))));
    }
    Err("Local slots full")
}

fn perform(root: &Path, action: LocalAction) -> ResultMsg {
    match action {
        LocalAction::Import => {
            let Some(file) = crate::session::choose_image() else {
                return Ok(None);
            };
            import(root, &file)
        }
        LocalAction::Delete(i) if i < COUNT && available(i) => {
            let file = path(root, i);
            // Never delete a replacement file dropped into this directory externally.
            let img = stored(&file).ok_or("Local file changed")?;
            if PRINTS.read().unwrap()[i].as_ref() != Some(&img) {
                return Err("Local file changed");
            }
            std::fs::remove_file(file).map_err(|_| "Cannot delete local copy")?;
            Ok(Some((i, None)))
        }
        _ => Err("Cape unavailable"),
    }
}

#[derive(Default, Debug)]
pub(crate) struct Picker(Option<mpsc::Receiver<ResultMsg>>);
impl Picker {
    pub(crate) fn tick(&mut self, root: &Path, rt: &mut OverlayRuntime) {
        if let Some(action) = rt.wardrobe.local_request() {
            let root = root.to_owned();
            let (tx, rx) = mpsc::channel();
            self.0 = Some(rx);
            let _ = std::thread::Builder::new()
                .name("local-cape".into())
                .spawn(move || {
                    let _ = tx.send(perform(&root, action));
                });
        }
        let Some(rx) = &self.0 else { return };
        let change = match rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Cape import failed"),
        };
        self.0 = None;
        let selection = change.map(|change| {
            let (index, pixels) = change?;
            let selected = pixels.is_some().then_some(index);
            PRINTS.write().unwrap()[index] = pixels;
            REVISION.fetch_add(1, Ordering::Release);
            selected
        });
        let mask = PRINTS.read().unwrap().each_ref().map(Option::is_some);
        rt.wardrobe.local_result(mask, selection);
        rt.invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    #[test]
    fn wardrobe_import_normalizes_and_reloads_without_source() {
        let root = std::env::temp_dir().join(format!(
            "valk-import-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let file = root.join("original.png");
        std::fs::write(&file, b"broken").unwrap();
        assert!(import(&root, &file).is_err());
        let mut atlas = RgbaImage::new(64, 32);
        atlas.save(&file).unwrap();
        assert!(import(&root, &file).is_err());
        let solid = Rgba([1, 50, 203, 255]);
        for x in 1..11 {
            for y in 1..17 {
                atlas.put_pixel(x, y, solid);
            }
        }
        atlas.save(&file).unwrap();
        let (i, copy) = import(&root, &file).unwrap().unwrap();
        assert_eq!(i, 0);
        assert!(copy.as_ref().unwrap().chunks_exact(4).all(|p| p == solid.0));
        assert_eq!(image::open(&file).unwrap().width(), 64);
        std::fs::remove_file(&file).unwrap();
        assert_eq!(read_library(&root)[0], copy);
        let mut saved = valkyria_ui::overlay_ui::wardrobe::SavedWardrobe::default();
        saved.slots[0][1] = Some(LOCAL_CAPES[0]);
        saved.save(&root).unwrap();
        let mut ui = Wardrobe::default();
        let mut mask = [false; COUNT];
        mask[0] = true;
        ui.local_result(mask, Ok(None));
        ui.sync_local(&root, 0.);
        assert_eq!(ui.equipped(), saved.slots[0]);
        ui.local_result([false; COUNT], Ok(None));
        assert_eq!(ui.equipped()[1], None);
        std::fs::remove_dir_all(&root).unwrap();
    }
}

#[cfg(test)]
#[test]
fn wardrobe_gif_import_roundtrip() {
    use image::{Delay, Frame, Rgba, codecs::gif::GifEncoder};
    let root = std::env::temp_dir().join(format!(
        "valk-anim-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let source = root.join("sample.gif");
    {
        let mut writer = GifEncoder::new(std::fs::File::create(&source).unwrap());
        for v in [32, 191] {
            let rgba = RgbaImage::from_pixel(160, 256, Rgba([v, v, v, 255]));
            writer
                .encode_frame(Frame::from_parts(
                    rgba,
                    0,
                    0,
                    Delay::from_numer_denom_ms(250, 1),
                ))
                .unwrap();
        }
    }
    let (_, Some(data)) = import(&root, &source).unwrap().unwrap() else {
        panic!()
    };
    assert_eq!(data.len(), STRIDE * 6);
    assert_eq!(frame(&data, 0.)[0], 32);
    assert_eq!(frame(&data, 0.25)[0], 191);
    assert_eq!(frame(&data, 0.5), frame(&data, 0.));
    assert_eq!(read_library(&root)[0].as_ref(), Some(&data));
    std::fs::remove_dir_all(&root).unwrap();
}

#[cfg(test)]
#[test]
#[ignore = "Render a supplied local GIF on a test player in an isolated output directory"]
fn export_wardrobe_gif() {
    use valkyria_ui::overlay_state::OverlayPage;
    use valkyria_ui::overlay_ui::{AvatarInfo, avatar_request};
    use std::io::Write;
    let root = PathBuf::from(std::env::var_os("VALK_GIF_REVIEW").unwrap());
    std::fs::create_dir(&root).unwrap();
    let file = PathBuf::from(std::env::var_os("VALK_GIF_SOURCE").unwrap());
    let (slot, Some(data)) = import(&root, &file).unwrap().unwrap() else {
        panic!()
    };
    let mut rt = OverlayRuntime::default();
    load(&root, &mut rt.wardrobe);
    assert!(animated(LOCAL_PRINT + slot));
    let n = data.len() / STRIDE;
    assert_eq!(
        pixels(LOCAL_PRINT + slot, 0.),
        pixels(LOCAL_PRINT + slot, n as f32 / 12.)
    );
    let mut outfit = [None; 3];
    outfit[1] = Some(LOCAL_CAPES[slot]);
    let upload = |time, paused| {
        let mut layer = crate::session::Worn::default();
        let mut uploads = Vec::new();
        layer.sync(outfit, true, time, paused, false, &mut uploads);
        uploads.pop().unwrap().1
    };
    let different = data.chunks_exact(STRIDE)
        .position(|frame| frame != &data[..STRIDE])
        .expect("Animation has no distinct frames");
    let time = (different as f64 + 0.25) / 12.;
    let first = upload(0., false);
    assert!(first == upload(time, true), "Reduced motion should freeze frame zero");
    assert!(first != upload(time, false), "Animated print should change");
    rt.open_menu();
    rt.page = OverlayPage::Wardrobe;
    let mut req = avatar_request(&mut rt, 0.).unwrap();
    req.outfit = Some(outfit);
    req.pitch = 3.;
    req.zoom = 1.15;
    let mut actor = crate::session::AvatarPreview::default();
    let mut out = std::io::BufWriter::new(std::fs::File::create(root.join("worn.rgba")).unwrap());
    for i in 0..n {
        req.time = i as f64 / 12.;
        req.yaw = 178. + 8. * (std::f32::consts::TAU * i as f32 / n as f32).sin();
        let (_, _, _, img) = actor
            .frame(req, None, false, None, &mut AvatarInfo::default())
            .unwrap();
        let mut canvas = image::RgbaImage::from_pixel(768, 768, image::Rgba([41, 44, 55, 255]));
        let player = RgbaImage::from_raw(768, 768, img[..768 * 768 * 4].to_vec()).unwrap();
        image::imageops::overlay(&mut canvas, &player, 0, 0);
        out.write_all(canvas.as_raw()).unwrap();
    }
    println!("Rendered {n} frames");
}
