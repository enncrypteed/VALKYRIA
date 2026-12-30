//! Shared control rows for mod-specific settings.

use super::canvas::LabelRole;
use super::{
    BoolField, ColorField, ColorTarget, HitAction, HitRegion, INK, INK_2, LINE, LINE_2, OverlayUiState,
    RAISE_2, RAISE_3, SegField, WHITE, color,
};
use super::canvas::Canvas;
use super::detail::{self,Part};
use super::motion::{alpha, mix};
use super::widgets::draw_switch_visual;
use crate::overlay_state::{COLOR_SWATCHES, ModConfig, ModId, SliderTarget, rgb_u8};

pub(super) struct SettingsRowCtx<'a, 'b> {
    pub(super) id:ModId,
    pub(super) defaults: &'a ModConfig,
    pub(super) focused: Option<&'a HitAction>,
    pub(super) group: super::refine::Group,
    pub(super) row_hot: bool,
    pub(super) edit: Option<&'a (SliderTarget, String)>,
    pub(super) section_no:usize,
    pub(super) advanced_open:bool,
    pub(super) entering: Option<super::regroup::Reveal>,
    pub(super) group_layer:Option<usize>,
    pub(super) group_color:[f32;4],
    pub(super) group_y:f32,
    pub(super) detail_mode:bool,
    pub(super) query:String,
    pub(super) alias:Option<&'static str>,
    pub(super) folded:&'a std::collections::BTreeSet<(ModId,String)>,
    pub(super) skip:bool,
    pub(super) group_match:bool,
    pub(super) found:bool,
    pub(super) search_target: Option<&'static str>,
    pub(super) parent_query: &'a str,
    pub(super) canvas: &'a mut Canvas<'b>,
    pub(super) ui: &'a mut OverlayUiState,
    pub(super) x: f32,
    pub(super) w: f32,
    pub(super) y_top: f32,
    pub(super) y_bottom: f32,
    pub(super) mouse_x: f32,
    pub(super) mouse_y: f32,
    pub(super) dp: f32,
    pub(super) accent: [f32; 4],
    pub(super) grouped: bool,
    pub(super) first_section: bool,
    pub(super) row_index: usize,
    pub(super) spacious: bool,
    pub(super) hover: f32,
}

impl<'a, 'b> SettingsRowCtx<'a, 'b> {
    /// Keep the native size of every control. Only the exposed height and
    /// hit rectangles change while the section opens or closes.
    pub(super) fn finish_group(&mut self, bottom:f32)->f32 {
        let mut edge=bottom;
        let mut opacity=1.;
        if let Some(reveal)=self.entering.take() {
            edge=self.group_y+(bottom-self.group_y)*reveal.amount;
            opacity=(reveal.amount*1.6).min(1.);
            let (start,mut skip)=reveal.mark;
            for (_,batch) in &mut self.canvas.batches.batches[start..] {
                super::canvas::clip_quads_y(batch,skip/4,self.y_top,edge.clamp(self.y_top,self.y_bottom));
                skip=0;
            }
            self.canvas.modulate_since(reveal.mark, |_|opacity);
            if reveal.opening {
                for hit in &mut self.ui.hits[reveal.hit_start..] {
                    hit.h=hit.h.min((edge-hit.y).max(0.));
                }
            } else {
                self.ui.hits.truncate(reveal.hit_start);
            }
        }
        self.group_actions();
        let Some(layer)=self.group_layer else{return edge;};
        let dp=self.dp;
        let y=self.group_y;
        if edge-y<dp || y>self.y_bottom || edge<self.y_top {return edge;}
        let radius = self.canvas.metrics.radius(super::tokens::PANEL) * dp;
        let panel=&mut self.canvas.batches.batches[layer].1;
        let start=panel.quad_count();
        let x=self.x-16.*dp;
        let w=self.w+32.*dp;
        let h=edge-y+6.*dp;
        if self.canvas.glass {
            super::frost::pane(panel, [x, y - 3. * dp, w, h], radius,
                alpha(self.group_color, 0.51 * opacity), self.accent, self.canvas.light, 0.1);
        } else {
            panel.push_rounded_rect(x,y-3.*dp,w,h,radius,alpha(self.group_color,opacity));
            panel.push_rounded_border(x,y-3.*dp,w,h,radius,false,alpha(INK,0.075*opacity));
        }
        super::canvas::clip_quads_y(panel,start,self.y_top,self.y_bottom);
        edge
    }
    pub(super) fn section(&mut self, y: f32, title: &str) -> f32 {
        let modern = self.canvas.modern_menu;
        if self.detail_mode && title != "LIVE PREVIEW" {
            let dp = self.dp;
            let name = title.to_lowercase();
            self.group_match = !self.query.is_empty() && name.contains(&self.query);
            let index = self.section_no + 1;
            let key = (self.id, title.to_owned());
            let advanced = title == "ADVANCED STYLE";
            let collapsed = self.query.is_empty()
                && if advanced {
                    !self.advanced_open
                } else {
                    self.search_target.is_none() && self.folded.contains(&key)
                };
            if !self.query.is_empty() {
                self.skip=false;
                return y;
            }
            let y=self.finish_group(y);
            self.section_no = index;
            let dt=self.ui.motion.layout_dt();
            let expanded=self.ui.motion.sections.value(index,!collapsed,dt);
            self.skip=expanded<=0.;
            let h = if self.first_section { 35. * dp } else { 43. * dp };
            self.first_section = false;
            self.group_y = y + h;
            let indent = if self.group_layer.is_some() { -13. * dp } else { 12. * dp };
            if y + h >= self.y_top && y <= self.y_bottom {
                let mut label = name;
                if let Some(first) = label.get_mut(0..1) {
                    first.make_ascii_uppercase();
                }
                let text = if title.starts_with("PRESETS") { "Presets" }
                    else if title.eq_ignore_ascii_case(self.id.meta().name) { "Controls" }
                    else { &label };
                let action = if advanced {
                    HitAction::Studio(super::StudioAction::Advanced)
                } else {
                    HitAction::FoldSection(key.0, key.1)
                };
                let hit = HitRegion { x: self.x + indent, y, w: self.w - indent, h, action };
                let can_fold = advanced || self.search_target.is_none();
                let over = can_fold
                    && hit.contains(self.mouse_x, self.mouse_y)
                    && self.mouse_y >= self.y_top
                    && self.mouse_y < self.y_bottom;
                let hover = self.ui.motion.over(Part::Heading(index), over);
                let color = mix(INK, super::catalog::accent_ink(self.accent,self.canvas.light), hover);
                let cy = y + h - 20. * dp;
                let left = self.x + indent;
                let accent = super::catalog::accent_ink(self.accent,self.canvas.light);
                let number = format!("{index:02}");
                let badge_w = 28.*dp;
                self.canvas.push_solid(|d| d.push_rounded_rect(left, cy-10.*dp, badge_w, 20.*dp, 6.*dp, alpha(self.accent,0.14)));
                self.canvas.value([left,cy-10.*dp,badge_w,20.*dp],12.*dp,&number,accent);
                let left=left+badge_w+9.*dp;
                let heading = super::tokens::SECTION * dp;
                let tw = self.canvas.label(left, cy - 0.5*heading, heading, LabelRole::Section, text, color);
                if can_fold {
                    let cx = left + tw + (14. + 2. * hover) * dp;
                    self.group.header = Some([cy,cx+14.*dp,1.-expanded]);
                    let angle = expanded * std::f32::consts::FRAC_PI_2;
                    let (sn, cs) = angle.sin_cos();
                    let chevron = self.canvas.foreground(mix(INK_2, accent, hover));
                    let point = |u: f32, v: f32| (cx + (u * cs - v * sn) * dp, cy + (u * sn + v * cs) * dp);
                    let (tx, ty) = point(1.8, 0.);
                    if cy - 6. * dp > self.y_top && cy + 6. * dp < self.y_bottom {
                        self.canvas.push_solid(|d| {
                            for side in [-1., 1.] {
                                let (ex, ey) = point(-1.8, side * 4.);
                                d.push_solid_line(
                                    tx,
                                    ty,
                                    ex,
                                    ey,
                                    (1.35 * dp).max(1.),
                                    0.3 * dp,
                                    chevron,
                                );
                            }
                        });
                    }
                    self.ui.hits.push(hit);
                }
            }
            if !self.skip && (expanded<1. || collapsed) {
                self.entering=Some(super::regroup::Reveal {
                    mark:self.canvas.vertex_mark(), hit_start:self.ui.hits.len(), amount:expanded,opening:!collapsed,
                });
            }
            return y + h;
        }
        if self.grouped && self.first_section {
            self.first_section = false;
            return y;
        }
        let sy = y + 9.0 * self.dp;
        if sy + 20.0 * self.dp >= self.y_top && sy <= self.y_bottom {
            let dp = self.dp;
            if modern {
                let col = if self.canvas.light { self.accent } else { mix(self.accent, WHITE, 0.19) };
                self.canvas.push_solid(|d| d.push_rounded_rect(self.x, sy, 3. * dp, 14. * dp, 1.5 * dp, col));
                self.canvas.label(self.x + 11. * dp, sy, 13. * dp, LabelRole::Section, title, col);
            } else {
                self.canvas.text(self.x, sy, 12. * dp, true, false, title, mix(self.accent, WHITE, 0.58), false);
            }
        }
        sy + 20.0 * self.dp
    }

    /// One right column for regular settings. On a narrow window keep room
    /// for the longest label and its reset icon before stacking the control.
    pub(super) fn control_width(&self) -> f32 {
        (self.w * 0.65).clamp(372.*self.dp, 462.*self.dp).min(self.w*0.72)
    }

    pub(super) fn option_span(&self, n:usize) -> f32 {
        let w = self.control_width();
        match n {
            1 | 2 => w.min(268.*self.dp),
            3 => w.min(338.*self.dp),
            _ => w,
        }
    }

    /// Inline actions use the same inset and type metrics as the label.
    pub(super) fn label_layout(&self) -> (f32, f32, bool) {
        let inset = if self.group_layer.is_some() { 2. } else { 12. };
        let size = if self.canvas.modern_menu && self.detail_mode { 15.25 } else { super::tokens::LABEL };
        (self.x + inset*self.dp, size*self.dp, self.grouped || self.spacious || self.detail_mode)
    }

    pub(super) fn row_bg_and_label(&mut self, y: f32, label: &str, changed: bool) -> f32 {
        self.row(y, label, changed, "", 0., true, None, None, None).0
    }

    /// Total row height and the center of the control. Reserve its measured width
    /// before wrapping the hint, or move it below a long title.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn row(&mut self, y: f32, label: &str, changed: bool, hint: &str, control: f32, highlight_row: bool, state: Option<f32>, restore: Option<super::Restore>, reset_name:Option<&str>) -> (f32, f32) {
        if self.group.header.is_some() {
            self.group.count += 1;
            if changed {
                if let Some(field) = restore {
                    self.group.fields.push(field);
                } else {
                    self.group.partial = true;
                }
            }
        }
        if self.skip
            || !(self.query.is_empty()
                || self.group_match
                || self.alias == Some(label)
                || label.to_lowercase().contains(&self.query)
                || hint.to_lowercase().contains(&self.query))
        {
            return (0., y);
        }
        self.found = true;
        // Reserve the second line for units, side effects and limits.
        let detail = (self.grouped || self.detail_mode) && !hint.is_empty();
        let index = self.row_index;
        self.row_index += 1;
        let large = self.spacious;
        let modern = self.canvas.modern_menu;
        let dp = self.dp;
        let (left,size,bold) = self.label_layout();
        let px = if modern && self.detail_mode { 12.75 * dp } else { super::tokens::CAPTION * dp };
        let available = self.w - (left-self.x) - (if restore.is_some() {34.} else {18.})*dp;
        let stack = modern && control > 0. && self.canvas.measure(size,bold,true,label) > available-control;
        let limit = if stack {available} else {available-control};
        let (first,second) = if detail && self.canvas.measure(px,false,modern,hint)>limit {
            let at = hint.match_indices(' ').map(|(i,_)|i)
                .take_while(|&i| self.canvas.measure(px,false,modern,&hint[..i])<=limit)
                .last().unwrap_or(hint.len());
            (&hint[..at], hint[at..].trim_start())
        } else { (hint,"") };
        let text_h = if !detail {size} else if second.is_empty() {35.*dp} else {53.*dp};
        // Short editors can afford the taller rhythm. Reserve space for
        // both headings on the eight-row particle page.
        let min_h: f32 = if modern && self.detail_mode && self.id.is_readout() {
            39.
        } else if modern && self.detail_mode && self.id == ModId::Particles {
            ((self.y_bottom - self.y_top) / dp - 94.).div_euclid(8.).clamp(39., 54.)
        } else if modern && self.detail_mode && matches!(self.id,
            ModId::WavyCapes | ModId::SkinLayers | ModId::Zoom | ModId::FovChanger | ModId::LowFire) {
            56.
        }
            else if self.detail_mode && self.grouped { 53. }
            else if self.grouped || large { 49. } else if self.detail_mode { 40. } else { 38. };
        let label_h = self.canvas.metrics.row(if detail && self.grouped { 62. }
            else if detail { 56. } else { min_h }) * dp;
        let label_h = label_h.max(text_h+16.*dp);
        let rh = label_h + if stack {38.*dp} else {0.};
        let mid = if stack {y+rh-23.*dp} else {y+rh*0.5};
        if rh > 0. && y + rh >= self.y_top && y <= self.y_bottom {
            let line = if self.canvas.light { super::DARK_INK } else { WHITE };
            self.canvas.push_solid(|d| {
                if self.grouped || self.group_layer.is_some() {
                    // Only separate adjacent rows, including in single-panel editors.
                    if (self.group_y - y).abs() >= 0.2 {
                        // Grouped panels already supply a 16 dp inset on each side.
                        let inset = if self.group_layer.is_some() { 2. } else { 12. } * dp;
                        d.push_rect(self.x + inset, y.round(), (self.w - 2. * inset).max(0.),
                            dp.round().max(1.), alpha(line, 0.083));
                    }
                } else if modern {
                    d.push_rect(
                        self.x + 12. * self.dp,
                        y + rh - self.dp,
                        self.w - 12. * self.dp,
                        self.dp.max(1.),
                        alpha(line, 0.065),
                    );
                } else {
                    d.push_rect(self.x, y, self.w, rh - self.dp, alpha(WHITE, 0.025));
                }
            });
            let in_clip = self.mouse_y >= self.y_top && self.mouse_y <= self.y_bottom;
            let hov = highlight_row && in_clip
                && self.mouse_x >= self.x - 8.0 * self.dp
                && self.mouse_x <= self.x + self.w + 8.0 * self.dp
                && self.mouse_y >= y
                && self.mouse_y <= y + rh;
            let over_value_label = !matches!(restore,Some(super::Restore::Slider(_))) || changed;
            let hover = self.ui.motion.settings_hover(index, hov && over_value_label);
            self.hover = hover;
            self.row_hot = hov;
            let top = (label_h-text_h)*0.5;
            // Emphasize the matching text without painting a selected row.
            let matches_search = self.search_target == Some(label)
                || (!self.query.is_empty() && (self.alias == Some(label) || label.to_lowercase().contains(&self.query)));
            let pulse = if matches_search {self.ui.motion.match_strength()} else {0.};
            let emphasis = hover.max(pulse);
            let ink = match state {
                Some(level) => super::widgets::state_label(level, emphasis),
                None => mix(INK, WHITE, 0.60 * emphasis),
            };
            let tw = if modern && bold {
                let query = if !self.query.is_empty() { &self.query }
                    else if self.search_target == Some(label) { self.parent_query } else { "" };
                let focus = super::widgets::search_ink(self.accent,self.canvas.light);
                let base = if matches_search && query.is_empty() { mix(ink,focus,0.62*pulse) } else { ink };
                // Following a result from the grid should leave glyph geometry
                // untouched. Weight changes are reserved for active text search.
                let hit_role = if self.query.is_empty() {LabelRole::Label} else {LabelRole::Section};
                self.canvas.matched_label(left,y+top,size,LabelRole::Label,label,base,query,focus,hit_role)
            } else {
                self.canvas.text(left, y + top, size, bold, modern, label, ink, false)
            };
            if let Some(field) = restore && modern && self.edit.is_none() {
                let right = self.x + self.w - if stack {0.} else {control};
                self.restore_mark(field, index, [left + tw, y + top + size * 0.5], right, changed, reset_name);
            }
            if detail {
                for (line, offset) in [(first,21.),(second,39.)] {
                    if line.is_empty() {continue;}
                    self.canvas.label(left,y+top+offset*dp,px,LabelRole::Description,line,alpha(INK_2,0.93));
                }
            }
        }
        (rh,mid)
    }

    pub(super) fn switch_row(
        &mut self,
        y: f32,
        label: &str,
        val: bool,
        changed: bool,
        id: ModId,
        field: BoolField,
    ) -> f32 {
        let level = self.ui.motion.setting_switch(field, val);
        let (rh,mid) = self.row(y, label, changed, "", 36.*self.dp, true, Some(level), Some(super::Restore::Switch(field)), None);
        if rh > 0. && y + rh >= self.y_top && y <= self.y_bottom {
            let sw_w = 36.0 * self.dp;
            let sw_h = super::tokens::SWITCH * self.dp;
            let sw_x = self.x + self.w - sw_w;
            let sw_y = mid - sw_h * 0.5;
            if self.canvas.modern_menu {
                super::widgets::switch(
                    self.canvas,
                    [sw_x + sw_w * 0.5, mid],
                    sw_h,
                    level,
                    self.accent,
                    self.hover,
                );
            } else {
                draw_switch_visual(self.canvas, sw_x, sw_y, sw_w, sw_h, level, self.accent);
            }
            let cy0 = y.max(self.y_top);
            let cy1 = (y + rh).min(self.y_bottom);
            if cy1 > cy0 {
                let hit=HitRegion {
                    x: self.x, y: cy0, w: self.w + 6. * self.dp, h: cy1 - cy0,
                    action: HitAction::ToggleField(id, field),
                };
                // Hit testing walks backwards. The small reset target wins over the row.
                let reset = self.ui.hits.last().is_some_and(|h| h.y>=cy0 && h.y<cy1 && (h.action ==
                    HitAction::Restore(id, super::Restore::Switch(field)) || h.action==HitAction::ModalConsume));
                self.ui.hits.insert(self.ui.hits.len() - usize::from(reset), hit);
            }
        }
        y + rh
    }

    pub(super) fn seg_row(
        &mut self,
        y: f32,
        label: &str,
        opts: &[&str],
        active: usize,
        changed: bool,
        id: ModId,
        field: SegField,
    ) -> f32 {
        let modern = self.canvas.modern_menu;
        let pad = 3.0 * self.dp;
        let bh = 26.0 * self.dp;
        let widths: Vec<f32> =
            opts.iter().map(|o| self.canvas.measure(12.0 * self.dp, true, modern, o) + 22.0 * self.dp).collect();
        let total_w = if modern && self.ui.grouped_settings {
            let needed = widths.iter().copied().fold(0.,f32::max) * opts.len() as f32;
            self.option_span(opts.len()).max(needed.min(self.w*0.75))
        } else {
            widths.iter().sum::<f32>() + pad * 2. + 2.*self.dp*opts.len().saturating_sub(1) as f32
        };
        let d = self.defaults;
        let default = match field {
            SegField::CrosshairStyle => d.reticle.style as usize,
            SegField::Mode => d.mode as usize,
            SegField::Font => d.style.font_index(),
            SegField::CpsFormat => usize::from(!d.hud.cps_both_buttons),
            SegField::CoordsDecimals => usize::from(d.hud.decimals != 0),
            SegField::ClockFormat => usize::from(!d.hud.clock_24h),
        };
        let (rh,mid) = self.row(y,label,changed,"",total_w,true,None,
            Some(super::Restore::Choice(field)),opts.get(default).copied());
        if rh > 0. && y + rh >= self.y_top && y <= self.y_bottom {
            let sx = self.x + self.w - total_w;
            let sy = mid - (bh + pad * 2.) * 0.5;
            if self.ui.grouped_settings && modern {
                detail::segments(
                    self.canvas,
                    self.ui,
                    [sx, sy, total_w, bh + pad * 2.],
                    [self.mouse_x, self.mouse_y],
                    self.dp,
                    field as usize,
                    opts,
                    active,
                    self.accent,
                    |i| HitAction::SetSegment(id, field, i as u8),
                );
                return y + rh;
            }
            let radius = if modern { 7. * self.dp } else { 0. };
            let track = if self.canvas.light { alpha(self.accent, 0.12) } else { RAISE_2 };
            let selected = if self.canvas.light { alpha(self.accent, 0.19) } else { self.accent };
            let ink = if self.canvas.light { super::widgets::focus_ink(self.accent, true) } else { super::menu::bar_ink(self.accent, WHITE) };
            self.canvas.push_solid(|d| {
                d.push_rounded_rect(sx, sy, total_w, bh + pad * 2.0, radius, track);
                d.push_rounded_border(sx, sy, total_w, bh + pad * 2.0, radius, false, LINE);
            });
            let mut bx = sx + pad;
            let by = sy + pad;
            for (i, (&opt, &bw)) in opts.iter().zip(widths.iter()).enumerate() {
                let is_on = i == active;
                if is_on {
                    self.canvas.push_solid(|d| d.push_rounded_rect(bx, by, bw, bh, radius * 0.7, selected));
                }
                self.canvas.text_centered_in(
                    bx,
                    by,
                    bw,
                    bh,
                    12.0 * self.dp,
                    true,
                    modern,
                    opt,
                    if is_on { ink } else { INK_2 },
                    false,
                );
                let cy0 = by.max(self.y_top);
                let cy1 = (by + bh).min(self.y_bottom);
                if cy1 > cy0 {
                    self.ui.hits.push(HitRegion::new(
                        [bx, cy0, bw, cy1 - cy0],
                        HitAction::SetSegment(id, field, i as u8),
                    ));
                }
                bx += bw + 2.0 * self.dp;
            }
        }
        y + rh
    }

    pub(super) fn adjust(
        &mut self,
        y: f32,
        label: &str,
        id: ModId,
        param: crate::customization::Adjustment,
        cfg: &ModConfig,
        default: &ModConfig,
    ) -> f32 {
        let (min, max) = param.range();
        let raw = (*param.value(&mut cfg.custom.clone())).clamp(min, max);
        let changed = raw != *param.value(&mut default.custom.clone());
        let frac = (raw - min) as f32 / (max - min) as f32;
        self.slider_row(y, label, frac, &param.label(raw), changed, id, SliderTarget::Adjust(param))
    }

    pub(super) fn slider_row(
        &mut self,
        y: f32,
        label: &str,
        frac: f32,
        readout: &str,
        changed: bool,
        id: ModId,
        target: SliderTarget,
    ) -> f32 {
        let time;
        let hint = match (id, target) {
            (ModId::Fullbright, SliderTarget::Fine(crate::details::Field::Brightness)) => "0% uses your video settings.",
            (ModId::Fullbright, SliderTarget::Fine(crate::details::Field::LightFade)) => "0 ms for instant changes.",
            (ModId::Speed, SliderTarget::Fine(crate::details::Field::SpeedSmooth)) => "0 ms shows each game tick.",
            (ModId::SessionTime, SliderTarget::Fine(crate::details::Field::TimerLimit)) => "0 min turns the reminder off.",
            (ModId::Fps, SliderTarget::Fine(crate::details::Field::HideFast)) => "0 FPS keeps the counter visible.",
            (ModId::SkinLayers, SliderTarget::EffectStrength) => "3D layers are visible within 14 blocks.",
            (_, SliderTarget::OutlineGap) => "At maximum, only the corners remain.",
            (ModId::ItemPhysics, SliderTarget::ItemLandTicks) => {
                let ticks = 1 + (frac.clamp(0., 1.) * 11.).round() as u16;
                time = format!("{} ms", ticks * 50);
                &time
            },
            (_, SliderTarget::ItemYaw) => "Applies to all dropped items.",
            _ => "",
        };
        let modern = self.canvas.modern_menu;
        let val_w = (if modern && self.detail_mode { 70. } else if self.grouped { 78. } else { 64. }) * self.dp;
        let track_w = if modern && self.detail_mode {
            // Shrink the rail before stacking a long label and its reset.
            let name_w = self.canvas.measure(15.25*self.dp, true, true, label);
            let margin = if self.group_layer.is_some() {37.} else {47.};
            let column = self.control_width().min(self.w-name_w-margin*self.dp);
            (column - val_w - (if self.grouped {26.} else {20.})*self.dp).max(92.*self.dp)
        } else if self.grouped { self.w * 0.29 } else { (200.0 * self.dp).min(self.w * 0.42) };
        let gap = (if self.grouped { 18. } else { 12. }) * self.dp;
        let controls = val_w + gap + track_w + 8. * self.dp;
        let over_label = self.mouse_x < self.x + self.w - controls;
        let (rh,mid_y) = self.row(y, label, changed, hint, controls, !modern || over_label, None, Some(super::Restore::Slider(target)), None);
        if rh > 0. && y + rh >= self.y_top && y <= self.y_bottom {
            let track_x = self.x + self.w - val_w - gap - track_w;
            let f = frac.clamp(0.0, 1.0);
            let f = if modern {
                let held = self.ui.motion.dragging == Some((id, target));
                self.ui.motion.track(target, f, held)
            } else { f };
            let fill_w = (track_w * f).max(0.0);
            let knob_x = track_x + fill_w;
            // The label, drag target and numeric editor have different hit areas.
            // Use the clipped drag target for both pointer feedback and input.
            let dp = self.dp;
            let cy0 = y.max(mid_y - 23. * dp).max(self.y_top);
            let cy1 = (y + rh).min(self.y_bottom);
            let drag = HitRegion::new(
                [track_x - 8. * dp, cy0, track_w + 16. * dp, cy1 - cy0],
                HitAction::DragSlider(id, target, track_x, track_x + track_w),
            );
            let dragging = self.ui.motion.dragging;
            let hot = modern && dragging.is_none() && drag.h > 0. && drag.contains(self.mouse_x, self.mouse_y);
            let grip = self.ui.motion.over(Part::Grip(self.row_index), dragging == Some((id, target)));
            let hover = self.ui.motion.over(Part::Slider(self.row_index), hot);
            let active = if modern { hover.max(grip) } else { 0. };
            // A small mark previews the click position without moving the real thumb.
            let aim = hot.then(|| {
                let fraction = ((self.mouse_x - track_x) / track_w.max(1.)).clamp(0., 1.);
                track_x + track_w * self.ui.motion.slider_aim(target, fraction)
            });
            let track = if self.canvas.light {
                alpha(super::DARK_INK, 0.21 + 0.08 * active)
            } else {
                alpha(RAISE_3, RAISE_3[3] + 0.065 * active)
            };
            let edit = self.edit.filter(|(t, _)| *t == target);
            let range = target.precision_range(id);
            if let (Some((lo,hi)), Some((_,draft))) = (range,edit) {
                let result = super::values::preview(target,draft,lo,hi);
                let mut expression = format!("{draft}|");
                while expression.len()>1 && self.canvas.measure(14.*dp, false, true, &expression)>track_w-14.*dp {
                    expression.remove(0);
                }
                let ink = super::widgets::focus_ink(self.accent,self.canvas.light);
                let h = 30.*dp;
                self.canvas.panel([track_x, mid_y-h/2., track_w, h], 8.*dp, dp,
                    alpha(self.accent,0.12),alpha(ink,0.55));
                self.canvas.text(track_x+8.*dp, mid_y-7.*dp, 14.*dp, false, true, &expression,INK,false);
                let box_x = self.x + self.w - val_w;
                let size=13.*dp;
                let px=size*((val_w-2.*dp)/self.canvas.value_width(size,&result).max(1.)).min(1.);
                self.canvas.value([box_x,mid_y-h/2.,val_w,h],px,&result,ink);
                self.ui.hits.push(HitRegion {x:track_x,y:cy0,w:track_w,h:cy1-cy0,action:HitAction::ModalConsume});
                return y+rh;
            }
            let radius = (1.75 + 0.75 * active) * dp;
            let ink = if self.canvas.light { super::widgets::interaction(self.accent, true) }
                else { super::widgets::detail_ink(self.accent) };
            self.canvas.push_solid(|d| {
                d.push_rounded_rect(track_x, mid_y - radius, track_w, 2. * radius, radius, track);
                if fill_w > 1. {
                    d.push_rounded_rect(track_x, mid_y - radius, fill_w, 2. * radius, radius, ink);
                }
                if modern {
                    if active > 0.005 {
                        d.push_clipped_glow([knob_x, mid_y], 20.*dp,
                            [drag.x, cy0, drag.w-0.1, cy1-cy0], 0., alpha(ink, 0.33 * active));
                    }
                    if let Some(at) = aim {
                        let distance = ((at - knob_x).abs() / dp - 10.).clamp(0., 8.) / 8.;
                        if distance > 0. {
                            let tint = if at < knob_x { super::catalog::on_fill(ink) } else { ink };
                            d.push_circle(at, mid_y, 3. * dp, alpha(tint, 0.83 * hover * distance));
                        }
                    }
                    super::widgets::slider_thumb(d, [knob_x, mid_y], dp, ink, active, grip);
                } else {
                    d.push_rect(knob_x - 5. * dp, mid_y - 9. * dp, 10. * dp, 18. * dp, WHITE);
                }
            });
            if modern {
                let box_x = self.x + self.w - val_w;
                let box_h = (rh - 10. * self.dp).min(32. * self.dp);
                let box_y = mid_y - box_h * 0.5;
                let mut value_hot = false;
                if range.is_some() {
                    let top = box_y.max(self.y_top);
                    let bottom = (box_y + box_h).min(self.y_bottom);
                    if bottom > top {
                        let hit = HitRegion {
                            x: box_x, y: top, w: val_w, h: bottom - top,
                            action: HitAction::EditValue(target),
                        };
                        value_hot = dragging.is_none() && hit.contains(self.mouse_x, self.mouse_y);
                        self.ui.hits.push(hit);
                    }
                }
                let over_value = self.ui.motion.over(Part::SliderValue(self.row_index), value_hot);
                let focus = grip.max(over_value);
                let neutral = if self.canvas.light { super::DARK_INK } else { WHITE };
                let fill = alpha(neutral, if range.is_some() { 0.046 } else { 0. });
                let rim = alpha(neutral, if range.is_some() { 0.065 } else { 0. });
                self.canvas.panel(
                    [box_x, box_y, val_w, box_h],
                    7. * dp,
                    dp,
                    mix(fill, alpha(self.accent, 0.12), focus),
                    mix(rim, alpha(ink, 0.55), focus),
                );
                let px = super::tokens::CAPTION * self.dp;
                let px = px * ((val_w - 8. * self.dp) / self.canvas.value_width(px, readout).max(1.)).min(1.);
                let label = mix(INK_2, INK, 0.75 + 0.25 * focus);
                let highlight = super::widgets::search_ink(self.accent, self.canvas.light);
                self.canvas.value([box_x,box_y,val_w,box_h], px, readout, mix(label, highlight, grip * 0.9));
            } else {
                let rw = self.canvas.measure(12. * self.dp, false, modern, readout);
                self.canvas.text(
                    self.x + self.w - rw - 10. * self.dp,
                    mid_y - 6.5 * self.dp,
                    12. * self.dp,
                    false,
                    modern,
                    readout,
                    INK_2,
                    false,
                );
            }
            if drag.h > 0. {
                self.ui.hits.push(drag);
            }
        }
        y + rh
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn color_row(
        &mut self,
        y: f32,
        label: &str,
        cur: [u8; 3],
        chroma_on: bool,
        changed: bool,
        id: ModId,
        field: ColorField,
        allow_chroma: bool,
    ) -> f32 {
        let sw_sz = 21.0 * self.dp;
        let gap = 6.0 * self.dp;
        let chroma_w = if allow_chroma { 56.0 * self.dp } else { 0.0 };
        let total_w =
            (COLOR_SWATCHES.len() as f32) * (sw_sz + gap) - gap + if allow_chroma { gap + chroma_w } else { 0.0 };
        let hex_width = if self.canvas.modern_menu && self.detail_mode {
            (self.control_width() - total_w - 12.*self.dp).max(122.*self.dp)
        } else {142.*self.dp};
        let (rh,mid) = self.row(y,label,changed,"",total_w + hex_width + 12.*self.dp, true, None,
            Some(super::Restore::Color(field)), None);
        if rh > 0. && y + rh >= self.y_top && y <= self.y_bottom {
            let mut sx = self.x + self.w - total_w;
            let sy = mid - sw_sz * 0.5;
            let cy0 = sy.max(self.y_top);
            let cy1 = (sy + sw_sz).min(self.y_bottom);
            color::custom_button(
                self.canvas,
                self.ui,
                sx,
                mid,
                self.dp,
                hex_width,
                cur,
                ColorTarget::Widget(id, field),
                [self.y_top, self.y_bottom],
                [self.mouse_x, self.mouse_y],
            );
            for (n, col) in COLOR_SWATCHES.into_iter().enumerate() {
                let selected = !chroma_on && cur == col;
                let radius = if self.canvas.modern_menu { sw_sz * 0.5 } else { 0. };
                let edge = if self.canvas.light { super::DARK_INK } else { WHITE };
                let hot = (sx..sx + sw_sz).contains(&self.mouse_x) && (cy0..cy1).contains(&self.mouse_y);
                let over = self.ui.motion.over(Part::Swatch(field as usize, n), hot);
                let choose = self.ui.motion.over(Part::Color(field as usize, n), selected);
                self.canvas.push_solid(|d| {
                    let lift = over * self.dp;
                    d.push_rounded_rect(
                        sx - lift,
                        sy - lift,
                        sw_sz + 2. * lift,
                        sw_sz + 2. * lift,
                        radius + lift,
                        rgb_u8(col, 1.),
                    );
                    d.push_rounded_border(sx, sy, sw_sz, sw_sz, radius, selected, alpha(edge, 0.22 + over * 0.69));
                    if choose > 0.01 {
                        let mark = super::menu::bar_ink(rgb_u8(col, 1.), WHITE);
                        d.push_circle(sx + sw_sz * 0.5, sy + sw_sz * 0.5, sw_sz * 0.18 * choose, alpha(mark, choose));
                    }
                });
                if cy1 > cy0 {
                    self.ui.hits.push(HitRegion::new(
                        [sx, cy0, sw_sz, cy1 - cy0],
                        HitAction::PickColor(id, field, col),
                    ));
                }
                sx += sw_sz + gap;
            }
            if allow_chroma {
                let modern = self.canvas.modern_menu;
                let sw_sz = if modern && self.detail_mode {29.*self.dp} else {sw_sz};
                let sy = mid - sw_sz*0.5;
                let cy0 = sy.max(self.y_top);
                let cy1 = (sy+sw_sz).min(self.y_bottom);
                let bg = if self.canvas.light {
                    alpha(self.accent, if chroma_on { 0.20 } else { 0.07 })
                } else if chroma_on {
                    self.accent
                } else {
                    RAISE_2
                };
                let radius = if modern { 8. * self.dp } else { 0. };
                self.canvas.push_solid(|d| {
                    d.push_rounded_rect(sx, sy, chroma_w, sw_sz, radius, bg);
                    d.push_rounded_border(
                        sx,
                        sy,
                        chroma_w,
                        sw_sz,
                        radius,
                        chroma_on,
                        if chroma_on { WHITE } else { LINE_2 },
                    );
                });
                self.canvas.text_centered_in(
                    sx,
                    sy,
                    chroma_w,
                    sw_sz,
                    12.0 * self.dp,
                    true,
                    modern,
                    "RGB",
                    if chroma_on && self.canvas.light {
                        self.accent
                    } else if chroma_on {
                        super::menu::bar_ink(self.accent, WHITE)
                    } else {
                        INK_2
                    },
                    false,
                );
                if cy1 > cy0 {
                    self.ui.hits.push(HitRegion::new(
                        [sx, cy0, chroma_w, cy1 - cy0],
                        HitAction::ToggleChroma(id),
                    ));
                }
            }
        }
        y + rh
    }
}
