//! Launcher colors. Keep the game and its overlay preferences independent.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Theme {
    #[default]
    #[serde(alias = "winter", alias = "violet", alias = "system")]
    Black,
    Light,
}

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub surface: Color32,
    pub line: Color32,
    pub ink: Color32,
    pub sub: Color32,
    pub accent: Color32,
    pub purple: Color32,
    pub primary: Color32,
    pub on_primary: Color32,
    pub red: Color32,
    pub green: Color32,
    pub field: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub light: bool,
    pub black: bool,
    pub neutral: bool,
}
impl Theme {
    pub(super) fn colors(self) -> Palette {
        let light = self == Self::Light;
        let tone = |dark, day| Color32::from_gray(if light { day } else { dark });
        Palette {
            bg: tone(8, 246),
            panel: tone(18, 255),
            field: tone(11, 241),
            surface: if light {
                Color32::from_rgb(237, 233, 248)
            } else {
                Color32::from_rgb(30, 26, 39)
            },
            line: tone(47, 215),
            hover: if light {
                Color32::from_rgb(226, 219, 245)
            } else {
                Color32::from_rgb(43, 35, 60)
            },
            selected: if light {
                Color32::from_rgb(210, 198, 237)
            } else {
                Color32::from_rgb(48, 36, 74)
            },
            ink: tone(247, 18),
            sub: tone(169, 92),
            accent: if light {
                Color32::from_rgb(83, 53, 144)
            } else {
                Color32::from_rgb(176, 148, 237)
            },
            purple: if light {
                Color32::from_rgb(113, 77, 189)
            } else {
                Color32::from_rgb(135, 95, 209)
            },
            primary: if light { Color32::from_rgb(89, 61, 207) } else { Color32::from_rgb(105, 72, 237) },
            on_primary: Color32::from_rgb(253, 252, 255),
            red: if light {
                Color32::from_rgb(172, 41, 58)
            } else {
                RED
            },
            green: if light {
                Color32::from_rgb(18, 110, 75)
            } else {
                GREEN
            },
            light,
            black: !light,
            neutral: false,
        }
    }
    pub fn install(self, ctx: &Context) {
        let resolved = self;
        let key = Id::new("valk_theme");
        if ctx.data(|d| d.get_temp::<Theme>(key)) == Some(resolved) {
            return;
        }
        ctx.data_mut(|d| d.insert_temp(key, resolved));
        apply_visuals(ctx, resolved.colors());
    }
}

fn apply_visuals(ctx: &Context, p: Palette) {
    ctx.set_theme(if p.light {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    });
    let mut v = if p.light {
        Visuals::light()
    } else {
        Visuals::dark()
    };
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.window_rounding = Rounding::same(14.);
    v.extreme_bg_color = p.field;
    v.override_text_color = Some(p.ink);
    v.faint_bg_color = p.surface;
    v.selection.bg_fill = p.selected;
    v.selection.stroke = Stroke::new(1_f32, p.accent);
    v.hyperlink_color = p.accent;
    for (w, fill, border) in [
        (&mut v.widgets.noninteractive, p.panel, p.line),
        (&mut v.widgets.inactive, p.surface, p.line),
        (&mut v.widgets.hovered, p.hover, p.accent),
        (&mut v.widgets.active, p.selected, p.accent),
        (&mut v.widgets.open, p.selected, p.line),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1_f32, border);
        w.fg_stroke = Stroke::new(1.4_f32, p.ink);
        w.rounding = Rounding::same(buttons::CONTROL_RADIUS);
    }
    ctx.set_visuals(v);
}
const SETTINGS: &str = "neutral-settings";

/// Settings use the scene for color. Only status indicators and theme
/// previews keep their own colors.
pub(super) fn settings_ui(ui: &mut Ui) -> Ui {
    let mut child = ui.new_child(UiBuilder::new().ui_stack_info(UiStackInfo::default().with_tag(SETTINGS)));
    settings_controls(&mut child);
    child
}

pub(super) fn settings_controls(ui: &mut Ui) {
    let light = context_palette(ui.ctx()).light;
    let ink = if light { Color32::BLACK } else { Color32::WHITE };
    let tint = |amount| ink.gamma_multiply(amount);
    let border = tint(0.18);
    let field = tint(if light { 0.06 } else { 0.085 });
    let focus = tint(0.60);
    let v = ui.visuals_mut();
    v.extreme_bg_color = field;
    v.window_fill = if light { Color32::WHITE.gamma_multiply(0.58) } else { rgba(24, 25, 27, 134) };
    v.popup_shadow.color = Color32::from_black_alpha(45);
    v.window_stroke = Stroke::new(1_f32, border);
    v.menu_rounding = Rounding::same(buttons::PANEL_RADIUS);
    v.selection.bg_fill = tint(0.19);
    v.selection.stroke = Stroke::new(1_f32, focus);
    for (state, fill, line) in [
        (&mut v.widgets.inactive, field, border),
        (&mut v.widgets.hovered, tint(0.13), tint(0.34)),
        (&mut v.widgets.active, tint(0.17), focus),
        (&mut v.widgets.open, tint(0.15), focus),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1_f32, line);
    }
}

pub(super) fn current(ctx: &Context) -> Theme {
    ctx.data(|d| d.get_temp::<Theme>(Id::new("valk_theme")))
        .unwrap_or(Theme::Black)
}

pub(super) fn palette(ui: &Ui) -> Palette {
    let mut p = context_palette(ui.ctx());
    if ui.stack().iter().any(|layer| layer.tags().contains(SETTINGS)) {
        p.neutral = true;
        p.accent = blend(p.ink, p.sub, 0.20);
        p.purple = p.accent;
        p.primary = p.ink;
        p.on_primary = p.bg;
        p.surface = p.ink.gamma_multiply(0.08);
        p.hover = p.ink.gamma_multiply(0.14);
        p.selected = p.ink.gamma_multiply(0.20);
        p.line = p.ink.gamma_multiply(0.17);
    }
    p
}
pub(super) fn context_palette(ctx: &Context) -> Palette {
    current(ctx).colors()
}

impl Desktop {
    pub(super) fn change_theme(&mut self, ctx: &Context, choice: Theme) {
        if self.session.cfg.theme == choice {
            return;
        }
        let previous = self.session.cfg.theme;
        self.session.cfg.theme = choice;
        if self.preview.is_none()
            && let Err(error) = self.session.save()
        {
            self.session.cfg.theme = previous;
            self.session.error(error);
            return;
        }
        self.draft.theme = choice;
        choice.install(ctx);
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_glass_is_translucent_and_neutral_in_both_themes() {
        for theme in [Theme::Black, Theme::Light] {
            let ctx = Context::default();
            theme.install(&ctx);
            let _ = ctx.run(RawInput::default(), |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let before = ui.visuals().extreme_bg_color;
                    let content = settings_ui(ui);
                    let v = content.visuals();
                    assert!(palette(&content).neutral && !palette(ui).neutral);
                    assert_eq!(v.extreme_bg_color, v.widgets.inactive.weak_bg_fill);
                    for color in [buttons::glass_panel(palette(&content)), v.extreme_bg_color,
                                  v.widgets.open.bg_fill, v.selection.bg_fill,
                                  Frame::popup(content.style()).fill] {
                        assert!((1..255).contains(&color.a()));
                        assert!(color.r().abs_diff(color.b()) <= 3);
                        assert!(color.r() <= color.a() && color.b() <= color.a());
                    }
                    assert_eq!(ui.visuals().extreme_bg_color, before);
                });
            });
        }
    }

    #[test]
    fn old_themes_load_without_resetting_game_preferences() {
        for old in ["system", "winter", "violet", "black", "light"] {
            let config: LauncherConfig = serde_json::from_value(serde_json::json!({
                "theme":old, "launcher_accent":"#f48bde", "low_memory_mode":true
            }))
            .unwrap();
            assert!(config.low_memory_mode);
            assert_eq!(
                config.theme,
                if old == "light" {
                    Theme::Light
                } else {
                    Theme::Black
                }
            );
            let p = config.theme.colors();
            for tint in [
                p.surface,
                p.hover,
                p.selected,
                p.accent,
                p.primary,
                p.on_primary,
            ] {
                assert!(tint.b() > tint.r() && tint.r() >= tint.g());
            }
            assert!(p.primary.g().abs_diff(p.on_primary.g()) > 160);
            for c in [p.bg, p.panel, p.field, p.line, p.ink, p.sub] {
                assert_eq!(c.r(), c.g());
                assert_eq!(c.r(), c.b());
            }
        }
    }
}
