//! Direct manipulation for the settings inspector. Defaults come from the
//! active mod's schema, including the selected hand pose for Viewmodel.
use super::{
    BoolField, ColorField, HitAction, HitRegion, INK_2, SegField, SliderTarget,
    detail::Part,
    icons::{IconKind, draw_icon},
    motion::alpha,
    rows::SettingsRowCtx,
    widgets,
};
use crate::overlay_state::{ModConfig, ModId, OverlayRuntime};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restore {
    Switch(BoolField),
    Slider(SliderTarget),
    Choice(SegField),
    Color(ColorField),
}

pub(super) fn reset(rt: &mut OverlayRuntime, id: ModId, targets: &[Restore], now: f64) {
    if rt.active_mod_settings != Some(id) || targets.is_empty() {
        return;
    }
    let message = if targets.len() > 1 {
        "Section reset"
    } else {
        "Setting reset"
    };
    rt.reset_with_undo(id, now, message, |rt| {
        let held_item = rt.studio.held_item;
        let c = rt.store.profile_mut().get_mut(id);
        let mut def = ModConfig::default_for(id);
        for &field in targets {
            match field {
                Restore::Switch(f) => {
                    if f.read(c) != f.read(&def) {
                        f.toggle(c);
                    }
                }
                Restore::Slider(target) => match target {
                    SliderTarget::Fine(f) => c.set(f, f.spec().1),
                    SliderTarget::Adjust(f) => {
                        let custom = if id == ModId::Viewmodel {
                            c.hand_pose_mut(held_item)
                        } else {
                            &mut c.custom
                        };
                        *f.value(custom) = *f.value(&mut def.custom);
                    }
                    SliderTarget::Scale => c.scale = def.scale,
                    SliderTarget::BgOpacity => c.style.bg_opacity = def.style.bg_opacity,
                    SliderTarget::CrosshairSize => c.reticle.size = def.reticle.size,
                    SliderTarget::CrosshairGap => c.reticle.gap = def.reticle.gap,
                    SliderTarget::ZoomFactor => c.zoom.factor = def.zoom.factor,
                    SliderTarget::ItemYaw => c.items.item_yaw = def.items.item_yaw,
                    SliderTarget::ItemLandTicks => {
                        c.items.item_land_ticks = def.items.item_land_ticks
                    }
                    SliderTarget::ItemBounceHeight => {
                        c.items.item_bounce_height = def.items.item_bounce_height
                    }
                    SliderTarget::OutlineGap => c.effects.outline_gap = def.effects.outline_gap,
                    SliderTarget::OutlineCycle => {
                        c.effects.outline_cycle = def.effects.outline_cycle
                    }
                    SliderTarget::CapeSpeed => c.effects.cape_speed = def.effects.cape_speed,
                    SliderTarget::CapeLift => c.effects.cape_lift = def.effects.cape_lift,
                    SliderTarget::CapeWind => c.effects.cape_wind = def.effects.cape_wind,
                    SliderTarget::ItemSpinSpeed => c.items.spin_speed = def.items.spin_speed,
                    SliderTarget::ParticleScale => {
                        c.effects.particle_scale = def.effects.particle_scale
                    }
                    SliderTarget::EffectStrength => c.effects.strength = def.effects.strength,
                    SliderTarget::FillOpacity => c.effects.fill_opacity = def.effects.fill_opacity,
                    SliderTarget::OutlineWidth => {
                        c.effects.outline_width = def.effects.outline_width
                    }
                    SliderTarget::GlintSpeed => c.effects.glint_speed = def.effects.glint_speed,
                },
                Restore::Choice(f) => match f {
                    SegField::Mode => c.mode = def.mode,
                    SegField::Font => c.style.set_font(def.style.font_index() as u8),
                    SegField::CpsFormat => {
                        c.hud.cps_both_buttons = def.hud.cps_both_buttons;
                        c.set(crate::details::Field::RightOnly, 0);
                    },
                    SegField::CoordsDecimals => c.hud.decimals = def.hud.decimals,
                    SegField::ClockFormat => c.hud.clock_24h = def.hud.clock_24h,
                    SegField::CrosshairStyle => c.reticle.style = def.reticle.style,
                },
                Restore::Color(f) => {
                    // An animated swatch is itself a departure from its default.
                    if matches!(
                        f,
                        ColorField::Effect | ColorField::TextColor | ColorField::CrosshairColor
                    ) {
                        c.style.chroma = def.style.chroma;
                    }
                    match f {
                        ColorField::Gradient => c.style.gradient_end = def.style.gradient_end,
                        ColorField::Edge => c.style.edge_color = def.style.edge_color,
                        ColorField::Fill => c.effects.fill_color = def.effects.fill_color,
                        ColorField::OutlineEnd => c.effects.outline_end = def.effects.outline_end,
                        ColorField::Effect => c.effects.color = def.effects.color,
                        ColorField::TextColor => c.style.text_color = def.style.text_color,
                        ColorField::PrefixColor => c.style.prefix_color = def.style.prefix_color,
                        ColorField::SuffixColor => c.style.suffix_color = def.style.suffix_color,
                        ColorField::PressColor => {
                            c.keystrokes.press_color = def.keystrokes.press_color
                        }
                        ColorField::Background => c.style.bg_color = def.style.bg_color,
                        ColorField::CrosshairColor => c.reticle.color = def.reticle.color,
                    }
                }
            }
        }
    });
}

fn default_label(field: Restore, d: &ModConfig, id: ModId) -> String {
    use SliderTarget::*;
    match field {
        Restore::Switch(f) => (if f.read(d) { "On" } else { "Off" }).into(),
        Restore::Color(ColorField::PrefixColor | ColorField::SuffixColor) => "text color".into(),
        Restore::Color(f) => {
            let [r, g, b] = f.read(d);
            format!("#{r:02X}{g:02X}{b:02X}")
        }
        Restore::Choice(_) => "default".into(),
        Restore::Slider(t) => match t {
            ItemLandTicks => format!("{} ticks", d.items.landing_ticks()),
            ItemSpinSpeed => format!("{}%", d.items.spin_speed),
            ItemYaw => format!("{}°", d.items.item_yaw),
            ItemBounceHeight => format!("{}%", d.items.item_bounce_height),
            ZoomFactor => format!("{}×", d.zoom.factor),
            CapeSpeed => format!("{}%", d.effects.cape_speed),
            CapeLift => format!("{}%", d.effects.cape_lift),
            CapeWind => format!("{}°", d.effects.cape_wind),
            OutlineCycle => format!("{}%", d.effects.outline_cycle),
            OutlineWidth => d.effects.outline_width.to_string(),
            CrosshairSize => format!("{} px", d.reticle.size),
            CrosshairGap => format!("{} px", d.reticle.gap),
            BgOpacity => format!("{}%", d.style.bg_opacity),
            GlintSpeed => format!("{}%", d.effects.glint_speed),
            ParticleScale => format!("{}%", d.effects.particle_scale),
            OutlineGap => format!("{}%", d.effects.outline_gap),
            EffectStrength if matches!(id, ModId::WavyCapes | ModId::BlockHighlight) => {
                format!("{}%", d.effects.strength)
            }
            FillOpacity => format!("{}%", d.effects.fill_opacity),
            Scale => format!("{:.0}%", d.scale * 100.),
            Adjust(f) => f.label(*f.value(&mut d.custom.clone())),
            Fine(f) => format!("{}{}", f.spec().1, f.spec().3),
            _ => "default".into(),
        },
    }
}

#[derive(Default)]
pub(super) struct Group {
    pub header: Option<[f32; 3]>,
    pub fields: Vec<Restore>,
    pub count: usize,
    pub partial: bool,
}

impl SettingsRowCtx<'_, '_> {
    /// Conditional child settings still belong to their section even if their
    /// parent toggle hides the row. They do not add visible rows to the count.
    pub(super) fn hidden_slider(&mut self, field: SliderTarget, changed: bool) {
        if changed && self.group.header.is_some() {
            self.group.fields.push(Restore::Slider(field));
        }
    }

    pub(super) fn group_actions(&mut self) {
        let group = std::mem::take(&mut self.group);
        let Some([cy, left, closed]) = group.header else {
            return;
        };
        let dp = self.dp;
        if cy - 13. * dp < self.y_top || cy + 13. * dp > self.y_bottom {
            return;
        }
        let right = self.x + self.w;
        let ink = widgets::focus_ink(self.accent, self.canvas.light);
        if closed > 0.01 && group.count > 0 && right - left > 164. * dp {
            let label = if group.count == 1 {
                "1 option".into()
            } else {
                format!("{} options", group.count)
            };
            self.canvas.text(
                left,
                cy - 6.5 * dp,
                13. * dp,
                false,
                true,
                &label,
                alpha(INK_2, closed),
                false,
            );
        }
        if group.partial || group.fields.is_empty() || right - left < 150. * dp {
            return;
        }
        let hit = HitRegion::new(
            [right - 99. * dp, cy - 13. * dp, 103. * dp, 26. * dp],
            HitAction::RestoreGroup(self.id, group.fields),
        );
        let over = hit.contains(self.mouse_x, self.mouse_y);
        let heading = self.mouse_x >= self.x - 13. * dp
            && self.mouse_x <= right + 5. * dp
            && (self.mouse_y - cy).abs() <= 16. * dp;
        let amount = self
            .ui
            .motion
            .over(Part::GroupReset(self.section_no), heading);
        if amount > 0.005 {
            self.canvas.fade(amount, |c| {
                let col = if over { ink } else { INK_2 };
                draw_icon(c, IconKind::Reset, hit.x + 10. * dp, cy, 14. * dp, col);
                c.text_centered_in(
                    hit.x + 19. * dp,
                    hit.y,
                    hit.w - 19. * dp,
                    hit.h,
                    12.5 * dp,
                    true,
                    true,
                    "Reset group",
                    col,
                    false,
                );
            });
        }
        if heading {
            self.ui.hits.push(hit);
        }
    }

    /// Keep a predictable target next to the label. Only a deliberate hover
    /// on the arrow expands its hint. No idle markers or permanent gutters.
    pub(super) fn restore_mark(
        &mut self,
        field: Restore,
        index: usize,
        [x, cy]: [f32; 2],
        right: f32,
        changed: bool,
        name: Option<&str>,
    ) {
        let dp = self.dp;
        if right - x < 28. * dp || cy - 12. * dp < self.y_top || cy + 12. * dp > self.y_bottom {
            return;
        }
        let action = HitAction::Restore(self.id, field);
        let focus = self.focused == Some(&action);
        let near = self.row_hot && self.mouse_x < right && (changed || self.mouse_x < x + 32. * dp);
        let mut hit = HitRegion::new([x + 4. * dp, cy - 12. * dp, 24. * dp, 24. * dp], action);
        let over = near && hit.contains(self.mouse_x, self.mouse_y);
        let t = self.ui.motion.over(Part::Reset(index), near || focus);
        if t > 0.005 {
            let ink = widgets::focus_ink(self.accent, self.canvas.light);
            let col = if changed {
                ink
            } else {
                alpha(self.canvas.foreground(INK_2), 0.66)
            };
            let mut caption = String::new();
            if changed && right - x > 60. * dp {
                let value = name
                    .map(str::to_owned)
                    .unwrap_or_else(|| default_label(field, self.defaults, self.id));
                for candidate in [format!("Reset to {value}"), value] {
                    let width = self.canvas.measure(12.5 * dp, true, true, &candidate) + 32. * dp;
                    if width + 8. * dp <= right - x {
                        hit.w = width;
                        caption = candidate;
                        break;
                    }
                }
            }
            let reveal = focus || (near && hit.contains(self.mouse_x, self.mouse_y));
            if !reveal {
                caption.clear();
                hit.w = 24. * dp;
            }
            self.canvas.fade(t, |c| {
                if reveal {
                    c.push_solid(|d| {
                        d.push_rounded_rect(
                            hit.x,
                            hit.y,
                            hit.w,
                            hit.h,
                            7. * dp,
                            alpha(self.accent, if changed { 0.19 } else { 0.07 }),
                        )
                    });
                }
                draw_icon(c, IconKind::Reset, hit.x + 12. * dp, cy, 15. * dp, col);
                if !caption.is_empty() {
                    let px = 12.5 * dp;
                    c.text(
                        hit.x + 23. * dp,
                        cy - px * 0.5,
                        px,
                        true,
                        true,
                        &caption,
                        col,
                        false,
                    );
                }
            });
        }
        // A default value is informative only. Keep its icon from toggling
        // the switch behind it when the user clicks the hint.
        if changed && (near || self.focused.is_some()) {
            self.ui.hits.push(hit);
        } else if over && !changed {
            hit.action = HitAction::ModalConsume;
            self.ui.hits.push(hit);
        }
    }
}
