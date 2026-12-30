//! Local picture assets are keyed by content. The profile only stores the key.
use valkyria_ui::{
    details::Field,
    overlay_state::{ModId, OverlayRuntime},
    overlay_ui::layers::PICTURE_KEY,
};
use image::imageops::FilterType;
use sha1::{Digest, Sha1};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};

type Upload = (u64, u32, u32, Vec<u8>);
type ResultImage = Result<(String, Upload), &'static str>;
#[derive(Default, Debug)]
pub(crate) struct Picture {
    pending: Option<(String, String, bool, bool, mpsc::Receiver<ResultImage>)>,
    current: Option<(String, bool)>,
}
fn source(dir: &Path, id: &str) -> Result<PathBuf, &'static str> {
    if id.len() != 40 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Relink the picture");
    }
    Ok(dir.join(format!("{id}.png")))
}
fn decode(dir: &Path, id: &str, path: Option<&Path>, sharp: bool) -> ResultImage {
    let existing;
    let input = if let Some(p) = path {
        p
    } else {
        existing = source(dir, id)?;
        &existing
    };
    let img = crate::user_image::decode(input, 8192, 8192, 1024)?;
    let mut rgba = if img.width().max(img.height()) > 1024 {
        img.resize(1024, 1024, FilterType::Lanczos3).into_rgba8()
    } else {
        img.into_rgba8()
    };
    if rgba.is_empty() || rgba.pixels().all(|p| p[3] == 0) {
        return Err("No visible image pixels");
    }
    let key = if path.is_some() {
        let bytes =
            valkyria_render::client_extras::encode_rgba_png(rgba.width(), rgba.height(), &rgba)
                .map_err(|_| "Cannot encode picture")?;
        let key = format!("{:x}", Sha1::digest(&bytes));
        std::fs::create_dir_all(dir).map_err(|_| "Cannot create the pictures folder")?;
        valkyria_core::storage::atomic_write(&source(dir, &key)?, &bytes)
            .map_err(|_| "Cannot save picture")?;
        key
    } else {
        id.to_owned()
    };
    let edge = rgba.width().max(rgba.height());
    if sharp && edge < 768 {
        let k = (1024 / edge).min(32);
        rgba = image::imageops::resize(
            &rgba,
            rgba.width() * k,
            rgba.height() * k,
            FilterType::Nearest,
        );
    }
    Ok((
        key,
        (PICTURE_KEY, rgba.width(), rgba.height(), rgba.into_raw()),
    ))
}

impl Picture {
    pub(crate) fn invalidate(&mut self) {
        self.current = None;
    }
    pub(crate) fn sync(
        &mut self,
        rt: &mut OverlayRuntime,
        path: &Path,
        now: f64,
    ) -> Option<Upload> {
        if let Some((profile, old, sharp, import, rx)) = &self.pending {
            let msg = rx.try_recv();
            if matches!(msg, Err(mpsc::TryRecvError::Empty)) {
                return None;
            }
            let ok = profile == &rt.store.active_profile
                && *old == rt.store.profile().get(ModId::Picture).picture_id;
            let (sharp, import) = (*sharp, *import);
            self.pending = None;
            if ok {
                match msg.unwrap_or(Err("Interrupted image import")) {
                    Ok((key, upload)) => {
                        if import {
                            let c = rt.store.profile_mut().get_mut(ModId::Picture);
                            c.enabled = true;
                            c.picture_id = key.clone();
                            rt.mark_changed(now);
                            rt.push_toast("Picture added", now);
                        }
                        self.current = Some((key.clone(), sharp));
                        rt.picture.loaded = key;
                        rt.picture.dimensions = [upload.1, upload.2];
                        rt.picture.error = false;
                        rt.invalidate();
                        return Some(upload);
                    }
                    Err(reason) => {
                        if !import {
                            rt.picture.error = true;
                            rt.picture.loaded.clear();
                            rt.picture.dimensions = [0, 0];
                        }
                        rt.push_toast(
                            if import {
                                reason
                            } else {
                                "Picture missing. Open Picture HUD to relink."
                            },
                            now,
                        );
                        rt.invalidate();
                    }
                }
            }
        }
        let c = rt.store.profile().get(ModId::Picture);
        let id = &c.picture_id;
        let sharp = c.val(Field::PictureSharp) != 0;
        let import = std::mem::take(&mut rt.picture.import);
        if !import {
            if id.is_empty() {
                self.current = None;
                rt.picture = Default::default();
                return None;
            }
            if (!c.enabled && rt.active_mod_settings != Some(ModId::Picture))
                || self
                    .current
                    .as_ref()
                    .is_some_and(|(k, f)| k == id && *f == sharp)
            {
                return None;
            }
            self.current = Some((id.clone(), sharp));
        }
        let dir = path.parent()?.join("pictures");
        let (tx, rx) = mpsc::channel();
        self.pending = Some((
            rt.store.active_profile.clone(),
            id.clone(),
            sharp,
            import,
            rx,
        ));
        let id = id.clone();
        let _ = std::thread::Builder::new()
            .name("hud-picture".into())
            .spawn(move || {
                let result = if import {
                    super::panorama::choose()
                        .ok_or("Import cancelled")
                        .and_then(|p| decode(&dir, &id, Some(&p), sharp))
                } else {
                    decode(&dir, &id, None, sharp)
                };
                let _ = tx.send(result);
            });
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picture_import_roundtrip_preserves_aspect_alpha_and_original() {
        let root = std::env::temp_dir().join(format!("valk-image-fixture-{}",std::process::id()));
        let local = root.join("pictures");
        let original = root.join("input.png");
        std::fs::create_dir_all(&root).unwrap();
        let pixels = [21, 22, 23, 0, 100, 92, 83, 255];
        let png=valkyria_render::client_extras::encode_rgba_png(2,1,&pixels).unwrap();
        std::fs::write(&original,&png).unwrap();
        let (key,(_,w,h,bytes))=decode(&local,"",Some(&original),false).unwrap();
        assert_eq!((w,h),(2,1));
        assert_eq!(bytes,pixels);
        assert_eq!(std::fs::read(&original).unwrap(),png);
        std::fs::remove_file(original).unwrap();
        let (_,(_,w,h,bytes))=decode(&local,&key,None,true).unwrap();
        assert!(w>2 && w==2*h && bytes[3]==0 && bytes.last()==Some(&255));
        assert!(source(&local,"../external").is_err());
        std::fs::remove_file(source(&local,&key).unwrap()).unwrap();
        std::fs::remove_dir(local).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
