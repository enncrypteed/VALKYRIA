//! Fixed menu controls. Emit every widget background before placing text
//! so localized labels and headings share the same foreground layer.
use std::borrow::Cow;

use super::buttons::{button_text_color, button_uv, push_vanilla_button_bg, push_vanilla_slider};
use super::point_in_rect;
use super::text::push_centered_button_label;
use crate::screens::{ScreenDrawBatches, ScreenTexture, mouse_to_gui};
use crate::ScaledResolution;

type Rect = (i32, i32, i32, i32);

pub(crate) struct Control {
    rect: Rect,
    label: Cow<'static, str>,
    enabled: bool,
    slider: Option<f32>,
}

impl Control {
    pub(crate) fn new(rect: Rect, label: impl Into<Cow<'static, str>>) -> Self {
        Self { rect, label: label.into(), enabled: true, slider: None }
    }

    pub(crate) fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub(crate) fn slider(mut self, ratio: Option<f32>) -> Self {
        self.slider = ratio;
        self
    }
}

pub(crate) fn draw_controls<'a>(
    out: &mut ScreenDrawBatches,
    mouse: Option<(i32, i32)>,
    scale: f32,
    controls: impl Iterator<Item = &'a Control> + Clone,
    header: impl FnOnce(&mut ScreenDrawBatches),
) {
    let hovered = |(x, y, w, h)| {
        mouse.is_some_and(|(mx, my)| point_in_rect(mx, my, x, y, w, h))
    };
    let widgets = out.batch_mut(ScreenTexture::GuiWidgets);
    for control in controls.clone() {
        let (x, y, w, h) = control.rect;
        if let Some(value) = control.slider {
            push_vanilla_slider(widgets, x, y, w, h, value, scale);
        } else {
            let uv = button_uv(control.enabled, hovered(control.rect));
            push_vanilla_button_bg(widgets, x, y, w, h, uv, scale);
        }
    }

    header(out);
    for control in controls {
        let (x, y, w, h) = control.rect;
        let color = button_text_color(control.enabled, hovered(control.rect));
        push_centered_button_label(out, x, y, w, h, &control.label, color, scale);
    }
}

/// Test buttons in screen order. A disabled button can still own the pointer.
pub(crate) fn button_at<A: Copy>(
    res: ScaledResolution,
    [x, y]: [f32; 2],
    buttons: impl IntoIterator<Item = A>,
    rect: fn(ScaledResolution, A) -> Rect,
) -> Option<A> {
    let (mx, my) = mouse_to_gui(res, x, y)?;
    buttons.into_iter().find(|&action| {
        let (x, y, w, h) = rect(res, action);
        point_in_rect(mx, my, x, y, w, h)
    })
}

/// Action-based screens share the same ordered set for hit testing, button
/// states and labels. Keep screen-specific text between sprites and labels.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_buttons<A: Copy + PartialEq, L: AsRef<str>, I: IntoIterator<Item = A>>(
    out: &mut ScreenDrawBatches,
    res: ScaledResolution,
    buttons: I,
    hovered: Option<A>,
    rect: fn(ScaledResolution, A) -> Rect,
    enabled: impl Fn(A) -> bool,
    header: impl FnOnce(&mut ScreenDrawBatches),
    label: impl Fn(A) -> L,
) where
    I::IntoIter: Clone,
{
    let buttons = buttons.into_iter();
    let scale = res.scale_factor as f32;
    let widgets = out.batch_mut(ScreenTexture::GuiWidgets);
    for button in buttons.clone() {
        let (x, y, w, h) = rect(res, button);
        let uv = button_uv(enabled(button), hovered == Some(button));
        push_vanilla_button_bg(widgets, x, y, w, h, uv, scale);
    }
    header(out);
    for button in buttons {
        let (x, y, w, h) = rect(res, button);
        let color = button_text_color(enabled(button), hovered == Some(button));
        push_centered_button_label(out, x, y, w, h, label(button).as_ref(), color, scale);
    }
}
