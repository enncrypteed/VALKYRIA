//! Common two-column settings pages. All controls share one widget layer.
//! The title and optional tabs are drawn before the labels.
use crate::components::background::push_scrolled_background;
pub(crate) use crate::components::controls::Control;
use crate::components::controls::draw_controls;
use crate::components::is_valid_resolution;
use crate::i18n_bridge::tr;
use crate::screens::{ScreenDrawBatches, ScreenTexture, mouse_to_gui};
use crate::vanilla_hud::ScaledResolution;

type Rect = (i32, i32, i32, i32);

pub(crate) fn draw<const N: usize>(
    res: ScaledResolution,
    [mx, my]: [f32; 2],
    done: Rect,
    controls: impl FnOnce() -> [Control; N],
    header: impl FnOnce(&mut ScreenDrawBatches, Option<(i32, i32)>),
) -> ScreenDrawBatches {
    let mut out = ScreenDrawBatches::new();
    if !is_valid_resolution(res) {
        return out;
    }
    let scale = res.scale_factor as f32;
    let mouse = mouse_to_gui(res, mx, my);
    push_scrolled_background(
        out.batch_mut(ScreenTexture::OptionsBackground),
        0, 0, res.scaled_width as i32, res.scaled_height as i32, scale, false, 0,
    );

    let controls = controls();
    let done = Control::new(done, tr("gui.done", "Done"));
    let all = controls.iter().chain(std::iter::once(&done));
    draw_controls(&mut out, mouse, scale, all, |out| header(out, mouse));
    out.prune_empty();
    out
}
