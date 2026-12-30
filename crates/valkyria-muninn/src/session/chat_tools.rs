//! Client-only chat navigation. The search field never touches the outgoing draft.
use super::{GameSession, SessionScreen};
use valkyria_render::FrameInput;
use valkyria_ui::{
    ScaledResolution, ScreenDrawBatches, ScreenTexture,
    debug_and_widgets::GuiTextField,
    vanilla_hud::{calculate_chatbox_height, calculate_chatbox_width},
};

#[derive(Default)]
pub(super) struct ChatTools {
    pub heads: i16,
    pub peek: bool,
    pub own_tag: bool,
    pub ping: bool,
    pub roster_revision: u64,
    pub arrival_ms: i16,
    pub scroll_ms: i16,
    pub search: Option<GuiTextField>,
    pub matched: Option<usize>,
    matches: Vec<usize>,
    index: usize,
    version: u64,
    start: f64,
    added: usize,
    arrival_version: u64,
    scroll_from: f32,
    scroll_to: usize,
    scroll_start: f64,
}
impl ChatTools {
    pub fn arrive(&mut self, now: f64, added: usize, version: u64) {
        self.added = if self.start == now {
            self.added + added
        } else {
            added
        };
        self.start = now;
        self.arrival_version = version;
    }
    pub fn arrival(&self, now: f64, version: u64) -> (f32, usize) {
        if self.arrival_ms <= 0 || self.added == 0 || self.arrival_version != version {
            return (1., 0);
        }
        let phase = ((now - self.start) * 1000. / self.arrival_ms as f64).clamp(0., 1.) as f32;
        if phase >= 1. {
            return (1., 0);
        }
        (1. - (1. - phase).powi(4), self.added)
    }
    pub fn position(&self, now: f64, actual: usize) -> f32 {
        if self.scroll_ms <= 0 || self.scroll_to != actual {
            return actual as f32;
        }
        let p = ((now - self.scroll_start) * 1000. / self.scroll_ms as f64).clamp(0., 1.) as f32;
        actual as f32 + (self.scroll_from - actual as f32) * (1. - p).powi(2)
    }
    pub fn scroll(&mut self, now: f64, from: f32, to: usize) {
        self.scroll_from = from;
        self.scroll_to = to;
        self.scroll_start = now;
    }
    pub fn reset(&mut self) {
        self.search = None;
        self.matched = None;
        self.matches.clear();
        self.scroll_from = 0.;
        self.scroll_to = 0;
    }
}

impl GameSession {
    pub(super) fn chat_navigation(
        &mut self,
        input: &FrameInput,
        res: ScaledResolution,
        peek: bool,
    ) -> bool {
        let open = matches!(self.screen, SessionScreen::ChatInput);
        let tools = &mut self.extras.chat_tools;
        let height = calculate_chatbox_height(
            self.tuning
                .chat
                .map_or(self.chat_height_focused, |c| c.open),
        );
        let lines = (height / (9 + self.tuning.chat_gap as i32)).max(1) as usize;
        if tools.peek && !peek {
            self.chat.reset_scroll();
        }
        tools.peek = peek;
        if !open {
            if tools.search.is_some() || !peek && tools.scroll_to != 0 {
                tools.reset();
            }
            if peek && input.scroll_delta != 0 {
                let from = tools.position(self.elapsed_secs, self.chat.scroll_pos());
                self.chat
                    .scroll(input.scroll_delta.signum() as isize * 3, lines);
                tools.scroll(self.elapsed_secs, from, self.chat.scroll_pos());
            }
            return false;
        }
        let find = input.ctrl_down && input.was_key_pressed("KeyF");
        if find {
            let mut field = GuiTextField::new(998, 24, 12, 180, 10);
            field.enable_background_drawing=false;
            field.max_string_length = 96;
            field.set_focused(true);
            field.can_lose_focus = false;
            tools.search = Some(field);
            tools.index = 0;
            tools.matched = None;
            tools.matches.clear();
            tools.added = 0;
            return true;
        }
        let Some(field) = &mut tools.search else {
            return false;
        };
        if input.escape_pressed || input.focus_lost {
            tools.reset();
            self.chat.reset_scroll();
            return true;
        }
        let width = (res.scaled_width as i32 - 128).clamp(70, 220);
        field.width = width;
        if input.left_click_pressed {
            field.mouse_clicked(res, input.mouse_x_px, input.mouse_y_px, 0);
        }
        let (changed, copy) = crate::app_menus::apply_gui_text_field_input(field, input);
        if let Some(text) = copy {
            self.pending_set_clipboard = Some(text);
        }
        if changed || tools.version != self.chat.version() {
            let q = field.text().trim().to_lowercase();
            tools.matches.clear();
            if !q.is_empty() {
                tools.matches.extend(
                    self.chat
                        .messages()
                        .iter()
                        .enumerate()
                        .filter_map(|(i, m)| m.plain_text.to_lowercase().contains(&q).then_some(i)),
                );
            }
            if changed {
                tools.index = 0;
            }
        }
        let n = tools.matches.len();
        if n > 0 {
            let backwards = input.up_pressed
                || (input.enter_pressed && input.shift_down)
                || input.scroll_delta < 0;
            let forward = input.enter_pressed || input.down_pressed || input.scroll_delta > 0;
            tools.index = (tools.index
                + if backwards {
                    n - 1
                } else {
                    usize::from(forward)
                })
                % n;
        }
        tools.matched = tools.matches.get(tools.index).copied();
        let target = tools
            .matched
            .unwrap_or(0)
            .saturating_sub(lines / 2)
            .min(self.chat.len().saturating_sub(lines));
        if target != self.chat.scroll_pos() {
            self.chat
                .scroll(target as isize - self.chat.scroll_pos() as isize, lines);
        }
        tools.scroll(self.elapsed_secs, target as f32, target);
        tools.version = self.chat.version();
        true
    }

    pub(super) fn search_panel(&self, res: ScaledResolution) -> ScreenDrawBatches {
        let mut out = ScreenDrawBatches::new();
        let Some(field) = &self.extras.chat_tools.search else {
            return out;
        };
        let s = res.scale_factor as f32;
        let mut field = field.clone();
        field.width = (res.scaled_width as i32 - 128).clamp(70, 220);
        let x = (field.width + 30) as f32 * s;
        out.batch_mut(ScreenTexture::Solid).push_rounded_rect(
            4. * s,
            3. * s,
            x + 103. * s,
            26. * s,
            5. * s,
            [0.055, 0.055, 0.082, 0.82],
        );
        let d=out.batch_mut(ScreenTexture::Solid);
        let ink=[0.81,0.75,1.,1.];
        d.push_circle_ring(14.*s,15.*s,4.*s,false,ink);
        d.push_solid_line(17.*s,18.*s,20.*s,21.*s,1.3*s,0.,ink);
        d.push_rect(x-5.*s,9.*s,1.,14.*s,[1.,1.,1.,0.22]);
        field.render_into(&mut out, res, self.elapsed_secs);
        let tools = &self.extras.chat_tools;
        let n = tools.matches.len();
        let status = if field.text().is_empty() {
            "Find in chat".into()
        } else if n == 0 {
            "No results".into()
        } else {
            format!("{}/{}  Enter >", tools.index + 1, n)
        };
        valkyria_ui::screens::push_screen_text(
            &mut out,
            x,
            12. * s,
            s,
            &status,
            [0.83, 0.76, 1., 1.],
            false,
        );
        out.prune_empty();
        out
    }

    pub(super) fn chat_crop(&self, res: ScaledResolution) -> Option<[u32; 4]> {
        if self.chat_visibility >= 2 || self.chat.messages().is_empty() {
            return None;
        }
        let (left, bottom) = self.chat_origin(res);
        let s = res.scale_factor as f32;
        let scale = self
            .tuning
            .chat
            .map_or(self.chat_scale, |c| c.scale)
            .clamp(0.05, 2.5);
        let width =
            calculate_chatbox_width(self.tuning.chat.map_or(self.chat_width, |c| c.width)) as f32;
        let height = calculate_chatbox_height(
            self.tuning
                .chat
                .map_or(self.chat_height_focused, |c| c.open),
        );
        let step = 9 + self.tuning.chat_gap as i32;
        let rows = (height / step).max(1) as usize;
        let rows = rows.min(self.chat.len().saturating_sub(self.chat.scroll_pos()));
        let x = (left * s).floor().max(0.) as u32;
        let y = ((bottom - rows as f32 * step as f32 * scale) * s)
            .floor()
            .max(0.) as u32;
        let right = ((left + ((width / scale).ceil() + 4.) * scale) * s).ceil() as u32;
        let end = (bottom * s).ceil() as u32;
        let w = right.min(res.display_width).saturating_sub(x);
        let h = end.min(res.display_height).saturating_sub(y);
        (w > 0 && h > 0).then_some([x, y, w, h])
    }
}
