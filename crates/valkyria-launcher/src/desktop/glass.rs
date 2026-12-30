//! Frost the pixels already painted beneath the header and floating menus.
use super::*;
use eframe::{egui_glow, glow::{self, HasContext}};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
struct Capture {
    texture: glow::Texture,
    id: TextureId,
    format: u32,
    size: Arc<Mutex<[i32; 2]>>,
}

#[derive(Clone, Copy, Hash)]
pub(super) enum HeaderBar {
    Navigation,
    Account,
}

impl HeaderBar {
    fn key(self) -> Id {
        Id::new(("header-framebuffer", self))
    }
}

pub(super) fn prepare(ctx: &Context, frame: &mut eframe::Frame) {
    // Keep the three sizes independent and borrow existing entries in one
    // context access. Only the paint callback needs an owned capture handle.
    let keys = [HeaderBar::Account.key(), HeaderBar::Navigation.key(), Id::new("popup-framebuffer")];
    ctx.data_mut(|data| {
        for key in keys {
            data.get_temp_mut_or_insert_with(key, || create_texture(frame));
        }
    });
}

fn create_texture(frame: &mut eframe::Frame) -> Option<Capture> {
    frame.gl().and_then(|gl| {
        // SAFETY: eframe makes the window context current for update. Registering
        // the texture below transfers its ownership to the same window painter.
        let texture = unsafe { gl.create_texture() }.ok()?;
        let srgb = gl.supported_extensions().iter().any(|e| e.contains("sRGB"));
        Some((texture, if srgb { glow::SRGB8 } else { glow::RGB8 }))
    }).map(|(texture, format)| Capture {
        texture,
        format,
        id: frame.register_native_glow_texture(texture),
        size: Default::default(),
    })
}

pub(super) fn header(p: &Painter, bounds: Rect, radius: f32, bar: HeaderBar) {
    frost(p, bounds, radius, bar.key(), 12.);
}

pub(super) fn blur(p: &Painter, bounds: Rect, radius: f32) -> bool {
    frost(p, bounds, radius, Id::new("popup-framebuffer"), 20.)
}

/// Filter between mip levels to keep the blur radius in logical points.
fn frost(p: &Painter, bounds: Rect, radius: f32, key: Id, spread: f32) -> bool {
    let Some(capture) = p.ctx().data(|d| d.get_temp::<Option<Capture>>(key)).flatten() else {
        return false;
    };
    let id = capture.id;
    let callback = egui_glow::CallbackFn::new(move |info, painter| {
        let v = info.viewport_in_pixels();
        let size = [v.width_px, v.height_px];
        if size.contains(&0) { return; }
        let gl = painter.gl();
        let target = glow::TEXTURE_2D;
        let mut allocated = capture.size.lock().unwrap();
        // SAFETY: this callback runs inline on the GL render thread. The viewport
        // is clamped to the framebuffer, and egui rebinds its texture on the next draw.
        unsafe {
            gl.bind_texture(target, Some(capture.texture));
            if *allocated != size {
                gl.copy_tex_image_2d(target, 0, capture.format, v.left_px, v.from_bottom_px,
                    v.width_px, v.height_px, 0);
                gl.tex_parameter_i32(target, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
                gl.tex_parameter_i32(target, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                gl.tex_parameter_i32(target, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
                gl.tex_parameter_i32(target, glow::TEXTURE_WRAP_T, glow::MIRRORED_REPEAT as i32);
                *allocated = size;
            } else {
                gl.copy_tex_sub_image_2d(target, 0, 0, 0, v.left_px, v.from_bottom_px,
                    v.width_px, v.height_px);
            }
            gl.tex_parameter_f32(target, glow::TEXTURE_MIN_LOD, (spread * info.pixels_per_point).log2());
            gl.generate_mipmap(target);
            gl.bind_texture(target, None);
        }
    });
    p.add(PaintCallback { rect: bounds, callback: Arc::new(callback) });
    let mut image = epaint::RectShape::filled(bounds, radius, Color32::WHITE);
    image.fill_texture_id = id;
    // OpenGL starts at the bottom. The second mirrored tile flips vertical UVs
    // while keeping the positive UV rectangle required by egui rounded images.
    image.uv = Rect::from_min_max(pos2(0., 1.), pos2(1., 2.));
    p.add(image);
    true
}

/// The standard combo menu is a foreground area. Insert its blur between the
/// complete page and the menu so the selection and text stay sharp.
pub(super) fn behind_combo(response: &Response) {
    let popup = response.id.with("popup");
    if let Some(bounds) = response.ctx.memory(|m| m.area_rect(popup).filter(|_| m.is_popup_open(popup))) {
        let p = response.ctx.layer_painter(LayerId::new(Order::Middle, popup.with("glass")));
        if !blur(&p, bounds, buttons::PANEL_RADIUS) {
            p.rect_filled(bounds, buttons::PANEL_RADIUS, theme::context_palette(&response.ctx).panel);
        }
    }
}
