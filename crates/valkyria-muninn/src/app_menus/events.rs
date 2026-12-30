use super::input::apply_gui_text_field_input;
use crate::app_controller::{AppMode, AppController};
use valkyria_render::FrameInput;
use valkyria_ui::{
    ScaledResolution, ScreenDrawBatches,
    settings_screens::{EventAction::*, VISIBLE_SOUNDS, build_event_screen, event_percent},
};

impl AppController {
    pub(super) fn update_events(
        &mut self,
        i: &FrameInput,
        r: ScaledResolution,
        pending: &mut Option<String>,
    ) -> ScreenDrawBatches {
        let now = self.elapsed_secs;
        let mixer = &mut self.event_mixer;
        let (x, y) = (i.mouse_x_px, i.mouse_y_px);
        let gy = (y / r.scale_factor as f32).floor() as i32;
        let mut back = false;
        let mut apply = false;
        if self
            .sound_preview
            .is_some_and(|(voice, end)| now >= end || !self.menu_audio.is_voice_playing(voice))
        {
            if let Some((id, _)) = self.sound_preview.take() {
                self.menu_audio.stop_voice(id);
            }
            mixer.playing = None;
        }
        if i.escape_pressed {
            if !mixer.search.text.is_empty() || mixer.search.is_focused {
                mixer.search.set_text("");
                mixer.search.set_focused(false);
                mixer.first = 0;
            } else {
                back = true;
            }
        }
        if i.left_click_pressed {
            mixer.search.mouse_clicked(r, x, y, 0);
            mixer.notice.clear();
        }
        if i.ctrl_down && i.was_key_pressed("KeyF") {
            mixer.search.set_focused(true);
            mixer.search.select_all();
        } else {
            let (changed, copy) = apply_gui_text_field_input(&mut mixer.search, i);
            if changed {
                mixer.first = 0;
                mixer.notice.clear();
                mixer.confirm_until = 0.;
            }
            if copy.is_some() {
                *pending = copy;
            }
        }

        if !i.left_mouse_down {
            mixer.drag = None;
            mixer.scroll_drag = None;
        }
        let results = mixer.results();
        let max = results.len().saturating_sub(VISIBLE_SOUNDS);
        if mixer.drag.is_none() && mixer.scroll_drag.is_none() {
            mixer.first =
                (mixer.first as i64 - i.scroll_delta as i64 * 2).clamp(0, max as i64) as usize;
        }
        if i.left_click_pressed {
            let action = mixer.action(r, x, y, results.len());
            if action != Some(ResetAll) {
                mixer.confirm_until = 0.;
            }
            match action {
                Some(Categories) => mixer.open = false,
                Some(Done) => back = true,
                Some(Changed) => {
                    mixer.changed_only = !mixer.changed_only;
                    mixer.first = 0;
                }
                Some(Scroll) => {
                    let (t, h) = mixer.scroll_thumb(results.len());
                    mixer.scroll_drag = Some(if gy >= t && gy < t + h { gy - t } else { h / 2 });
                }
                Some(ResetAll) if !mixer.levels.is_empty() => {
                    if mixer.confirm_until > now {
                        mixer.levels.clear();
                        mixer.dirty = true;
                        mixer.confirm_until = 0.;
                        apply = true;
                    } else {
                        mixer.confirm_until = now + 3.;
                    }
                }
                Some(Preview(row) | Volume(row) | Reset(row)) => {
                    let key = mixer.names[results[mixer.first + row]].clone();
                    match action {
                        Some(Preview(_)) => {
                            if let Some((id, _)) = self.sound_preview.take() {
                                self.menu_audio.stop_voice(id);
                            }
                            if mixer.playing.take().as_ref() != Some(&key) {
                                if mixer.levels.get(&key) == Some(&0) {
                                    mixer.notice = "Sound is muted".into();
                                } else if let Some(id) = self.menu_audio.play_sound_event(
                                    &key,
                                    valkyria_core::SoundCategory::Master,
                                    None,
                                    1.,
                                    1.,
                                ) {
                                    self.sound_preview = Some((id, now + 4.));
                                    mixer.playing = Some(key);
                                } else {
                                    mixer.notice = "Check category volume or sound files".into();
                                }
                            }
                        }
                        Some(Volume(_)) => mixer.drag = Some(key),
                        _ => {
                            mixer.set(&key, 100);
                            apply = true;
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(grab) = mixer.scroll_drag {
            mixer.scroll_to(gy, results.len(), grab);
        }
        if let Some(key) = mixer.drag.clone() {
            let p = event_percent(r, x);
            if mixer.levels.get(&key).copied().unwrap_or(100) != p {
                mixer.set(&key, p);
                apply = true;
            }
        }
        if apply {
            self.menu_audio.set_event_levels(&mixer.levels);
            if let Some(session) = self.mode.live_session() {
                session.audio.set_event_levels(&mixer.levels);
            }
            mixer.first = mixer
                .first
                .min(mixer.results().len().saturating_sub(VISIBLE_SOUNDS));
        }
        let save = mixer.dirty && (back || !mixer.open || mixer.drag.is_none());
        if save {
            mixer.dirty = false;
        }
        let batches = build_event_screen(r, mixer, x, y, now);
        if back || !mixer.open {
            if let Some((id, _)) = self.sound_preview.take() {
                self.menu_audio.stop_voice(id);
            }
            mixer.playing = None;
            mixer.open = false;
            mixer.drag = None;
            mixer.scroll_drag = None;
            mixer.search.set_focused(false);
            mixer.notice.clear();
            mixer.confirm_until = 0.;
            if back {
                let return_session = self.mode.take_settings_session();
                self.mode = AppMode::Options { return_session };
            }
        }
        if save {
            self.persist_options();
        }
        batches
    }
}
