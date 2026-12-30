use valkyria_ui::overlay_state::{CrosshairStyle, ModId, OverlayRuntime, encode_base64url};
use std::sync::mpsc::{self, Receiver};

#[derive(Debug, Default)]
pub(crate) struct Reticle {
    pending: Option<(String, Receiver<Result<String, &'static str>>)>,
    loaded: String,
    cutout: bool,
}

fn read(path: &std::path::Path) -> Result<String, &'static str> {
    let src = crate::user_image::decode(path, 8192, 8192, 512)?.into_rgba8();
    let (w, h) = src.dimensions();
    let scale = 32. / w.max(h) as f32;
    let size = |v: u32| (v as f32 * scale).round().clamp(1., 32.) as u32;
    // Keep pixel art sharp. Premultiply before reducing larger artwork to
    // prevent RGB from transparent texels bleeding into the edges.
    let pixels = if scale >= 1. {
        image::imageops::resize(&src, size(w), size(h), image::imageops::FilterType::Nearest)
    } else {
        // Area samples in premultiplied space, keeping thin crosshair lines.
        let (dw, dh) = (size(w), size(h));
        let mut sums = vec![[0u64; 5]; (dw * dh) as usize];
        for (x, y, p) in src.enumerate_pixels() {
            let col = (2 * x + 1) * dw / (2 * w);
            let row = (2 * y + 1) * dh / (2 * h);
            let sum = &mut sums[(row * dw + col) as usize];
            let a = u64::from(p[3]);
            for i in 0..3 {
                sum[i] += u64::from(p[i]) * a;
            }
            sum[3] += a;
            sum[4] += 1;
        }
        image::RgbaImage::from_fn(dw, dh, |x, y| {
            let [r, g, b, a, count] = sums[(y * dw + x) as usize];
            if a == 0 {
                return image::Rgba([0; 4]);
            }
            let rgb = |v: u64| ((v + a / 2) / a) as u8;
            image::Rgba([
                rgb(r),
                rgb(g),
                rgb(b),
                ((a + count / 2) / count).max(1) as u8,
            ])
        })
    };
    if pixels.pixels().all(|p| p[3] == 0) {
        return Err("The image is fully transparent");
    }
    let mut square = image::RgbaImage::new(32, 32);
    image::imageops::replace(
        &mut square,
        &pixels,
        ((32 - pixels.width()) / 2).into(),
        ((32 - pixels.height()) / 2).into(),
    );
    Ok(encode_base64url(square.as_raw()))
}

impl Reticle {
    pub fn sync(&mut self, rt: &mut OverlayRuntime, now: f64) -> Option<Vec<u8>> {
        if std::mem::take(&mut rt.studio.import_png) && self.pending.is_none() {
            let (tx, rx) = mpsc::channel();
            self.pending = Some((rt.store.active_profile.clone(), rx));
            std::thread::spawn(move || {
                let result = super::panorama::choose()
                    .ok_or("Import cancelled")
                    .and_then(|path| read(&path));
                let _ = tx.send(result);
            });
        }
        if let Some((profile, rx)) = &self.pending {
            let result = rx.try_recv();
            if !matches!(result, Err(mpsc::TryRecvError::Empty)) {
                if profile == &rt.store.active_profile {
                    match result.unwrap_or(Err("Import interrupted")) {
                        Ok(data) => {
                            let cfg = rt.store.profile_mut().get_mut(ModId::Crosshair);
                            cfg.reticle.png = data;
                            cfg.reticle.cutout = false;
                            cfg.reticle.style = CrosshairStyle::Png;
                            rt.mark_changed(now);
                            rt.push_toast("Image added to Crosshair", now);
                        }
                        Err(msg) => rt.push_toast(msg, now),
                    }
                }
                self.pending = None;
            }
        }
        let cfg = rt.store.profile().get(ModId::Crosshair);
        if cfg.reticle.style != CrosshairStyle::Png
            || (self.loaded == cfg.reticle.png && self.cutout == cfg.reticle.cutout)
        {
            return None;
        }
        let data = cfg
            .reticle
            .image_rgba()
            .or_else(|| valkyria_ui::overlay_state::decode_base64url(&cfg.reticle.png).ok())?;
        if data.len() != 4096 {
            return None;
        }
        self.loaded.clone_from(&cfg.reticle.png);
        self.cutout = cfg.reticle.cutout;
        Some(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transparent_png_fit_is_centered_and_uploaded_once() {
        let path = std::env::temp_dir().join(format!("reticle-{}-fit.png", std::process::id()));
        let mut image = image::RgbaImage::new(64, 32);
        image.save(&path).unwrap();
        assert!(read(&path).is_err());
        for pixel in image.pixels_mut() {
            *pixel = image::Rgba([1, 2, 3, 200]);
        }
        image.save(&path).unwrap();
        let png = read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let mut rt = OverlayRuntime::new(Default::default());
        let cfg = rt.store.profile_mut().get_mut(ModId::Crosshair);
        cfg.reticle.style = CrosshairStyle::Png;
        cfg.reticle.png = png;
        let mut reticle = Reticle::default();
        let data = reticle.sync(&mut rt, 0.).unwrap();
        assert_eq!(data.len(), 4096);
        assert!(data[..8 * 32 * 4].iter().all(|v| *v == 0));
        assert_eq!(&data[2048..2052], &[1, 2, 3, 200]);
        assert!(reticle.sync(&mut rt, 1.).is_none());
    }
}

#[cfg(test)]
mod images {
    use super::*;
    use valkyria_ui::overlay_state::decode_base64url;
    #[test]
    fn image_picker_formats_preserve_fit_and_validate_before_use() {
        use image::ImageFormat as F;
        let dir=std::env::temp_dir().join(format!("valk-aim-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&dir).unwrap();
        for (ext,fmt) in [("png",F::Png),("jpg",F::Jpeg),("webp",F::WebP),("bmp",F::Bmp),
            ("gif",F::Gif),("tga",F::Tga),("tiff",F::Tiff),("ico",F::Ico),("qoi",F::Qoi),("ppm",F::Pnm)] {
            let path=dir.join(format!("aim.{ext}"));
            let rgb=image::RgbImage::from_pixel(32,16,image::Rgb([20,202,198]));
            let image = image::DynamicImage::ImageRgb8(rgb);
            // An ICO containing PNG requires 32 bits per pixel.
            let image = if fmt == F::Ico { image.into_rgba8().into() } else { image };
            image.save_with_format(&path,fmt).unwrap();
            let bytes=decode_base64url(&read(&path).unwrap_or_else(|e|panic!("{ext}: {e}"))).unwrap();
            assert_eq!(bytes.len(),4096);
            assert_eq!(bytes[3],0,"{ext}");
            assert!(bytes[2048+3]>0,"{ext}");
        }
        let path=dir.join("vector.SVG");
        std::fs::write(&path, r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><circle cx="32" cy="32" r="8" fill="white"/></svg>"#).unwrap();
        let pixels=decode_base64url(&read(&path).unwrap()).unwrap();
        assert!(pixels[(16*32+16)*4+3]>200 && pixels[3]==0);
        let path=dir.join("fake.png");
        std::fs::write(&path,b"not a real png").unwrap();
        assert!(read(&path).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
