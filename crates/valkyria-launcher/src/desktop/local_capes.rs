//! Read the same normalized local cape strips as the game. The launcher never imports or writes them.
use valkyria_ui::overlay_ui::wardrobe::{LOCAL_CAPES, LOCAL_PRINT};
use std::path::Path;
use std::sync::RwLock;

const STRIDE: usize = 160 * 256 * 4;
const SLOTS: usize = LOCAL_CAPES.len();
static FRAMES: RwLock<[Option<Vec<u8>>; SLOTS]> = RwLock::new([const { None }; SLOTS]);

pub(crate) fn load(root: &Path) {
    let images = std::array::from_fn(|i| {
        let path = root
            .join("local-capes")
            .join(format!("cape-{:02}.png", i + 1));
        let input = std::io::BufReader::new(std::fs::File::open(path).ok()?);
        let decoder = image::codecs::png::PngDecoder::new(input).ok()?;
        let (w, h) = image::ImageDecoder::dimensions(&decoder);
        if w != 160 || h == 0 || h % 256 != 0 || h > 96 * 256 {
            return None;
        }
        Some(
            image::DynamicImage::from_decoder(decoder)
                .ok()?
                .into_rgba8()
                .into_raw(),
        )
    });
    *FRAMES.write().unwrap() = images;
}

#[allow(dead_code)]
pub(crate) fn animated(index: usize) -> bool {
    FRAMES
        .read()
        .unwrap()
        .get(index.wrapping_sub(LOCAL_PRINT))
        .and_then(Option::as_ref)
        .is_some_and(|frames| frames.len() > STRIDE)
}

pub(crate) fn pixels(index: usize, time: f32) -> Vec<u8> {
    let library = FRAMES.read().unwrap();
    let Some(data) = library
        .get(index.wrapping_sub(LOCAL_PRINT))
        .and_then(Option::as_ref)
    else {
        return vec![0; STRIDE];
    };
    let start = ((time * 12.).round() as usize % (data.len() / STRIDE)) * STRIDE;
    data[start..start + STRIDE].to_vec()
}
