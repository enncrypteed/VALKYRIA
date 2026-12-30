//! Batching, text measurement and clipping shared by the overlay and HUD editor.

use crate::modern_font::{ModernFontAtlas, PINNED_MODERN_FONT_ATLAS_KEY};
use crate::overlay_state::{MenuStyle, OverlayPrefs};
use crate::quad::{UiDrawList, measure_text};
use crate::screens::{ScreenDrawBatches, ScreenTexture};

/// Immediate-mode batching canvas that preserves exact painter's order while merging consecutive
/// same-texture draws and supporting smooth Y-axis viewport clipping.
pub(super) struct Canvas<'a> {
    pub(super) batches: ScreenDrawBatches,
    pub(super) modern_font: Option<&'a ModernFontAtlas>,
    pub(super) metrics: super::tokens::Metrics,
    pub(super) modern_menu: bool,
    pub(super) glass: bool,
    pub(super) light: bool,
    dusk: bool,
    pub(super) native: bool,
    pub(super) minecraft_text: bool,
    pub(super) clip_y: Option<(f32, f32)>,
    hud_text: Option<(ScreenTexture, usize)>,
    pub(super) backdrop_span: Option<super::hud_panels::Span>,
    pub(super) text_outline: bool,
    pub(super) fixed_pixel: bool,
}

pub(super) use crate::modern_font::LabelRole;

/// Match literal text only. Search aliases may lead to a row without a
/// visible match. Never reinterpret offsets from a lowercased Unicode string.
fn match_span(text: &str, query: &str) -> Option<std::ops::Range<usize>> {
    if query.is_empty() {
        return None;
    }
    if query.is_ascii() {
        let start = text
            .as_bytes()
            .windows(query.len())
            .position(|s| s.eq_ignore_ascii_case(query.as_bytes()))?;
        return Some(start..start + query.len());
    }
    let chars = query.chars().count();
    for (start, _) in text.char_indices() {
        let mut substring = text[start..].chars();
        let same = substring
            .by_ref()
            .take(chars)
            .flat_map(char::to_lowercase)
            .eq(query.chars().flat_map(char::to_lowercase));
        if same {
            return Some(start..text.len() - substring.as_str().len());
        }
    }
    None
}

impl<'a> Canvas<'a> {
    pub(super) fn new(modern_font: Option<&'a ModernFontAtlas>) -> Self {
        Self { fixed_pixel:false, backdrop_span: None, text_outline:false, dusk: false, metrics: Default::default(), batches: ScreenDrawBatches::new(), modern_font, modern_menu: false, glass: false, light:false, native: false, minecraft_text: false, clip_y: None, hud_text: None }
    }

    pub(super) fn overlay(font: Option<&'a ModernFontAtlas>, prefs: &OverlayPrefs) -> Self {
        Self {
            dusk: prefs.before_dusk.is_some(),
            metrics: prefs.into(),
            modern_menu: prefs.menu_style == MenuStyle::Modern,
            glass: prefs.catalog_layout() && prefs.glass_menu,
            minecraft_text: prefs.overlay_pixel_text,
            ..Self::new(font)
        }
    }

    pub(super) fn foreground(&self, ink:[f32;4])->[f32;4] {
        if self.dusk && !self.light {
            let tone = if ink[..3] == super::INK_2[..3] { Some([164,173,201]) }
                else if ink[..3] == super::INK_3[..3] { Some([149,159,189]) }
                else if ink[..3] == super::INK[..3] { Some([217,223,246]) } else { None };
            if let Some(rgb) = tone { return crate::overlay_state::rgb_u8(rgb,ink[3]); }
        }
        if !self.light {return ink;}
        let [r,g,b,a]=ink;
        let min=r.min(g).min(b);
        let max=r.max(g).max(b);
        if min>0.48 && max-min<0.2 {
            let from=crate::menus::TitleTheme::Light.colors();
            let color=if min>0.86 {from.text} else {from.muted};
            [color[0],color[1],color[2],a]
        }else{ink}
    }

    fn text_font(&self, modern: bool, text: &str) -> Option<&'a ModernFontAtlas> {
        // The bitmap atlas cannot represent Cyrillic profile names or queries.
        if modern && (!self.minecraft_text || !text.is_ascii()) { self.modern_font } else { None }
    }

    /// Hide the rectangular shadow seam under translucent rounded panels.
    pub(super) fn shadow(&mut self, [x, y, w, h]: [f32; 4], radius: f32, spread: f32, opacity: f32) {
        let inset = if self.modern_menu { radius.min(w * 0.5).min(h * 0.5) * 0.6 } else { 0. };
        self.push_solid(|d| {
            let (ix, iy, iw, ih) = (x + inset, y + inset, w - inset * 2., h - inset * 2.);
            let shade = [0., 0., 0., if inset > 0. { opacity * 0.7 } else { opacity }];
            d.push_soft_shadow(ix, iy, iw, ih, spread + inset, shade);
            if inset > 0. {
                d.push_rect(ix, iy, iw, ih, shade);
            }
        });
    }

    /// One thin rim and two fading bands outside the mod menu. Keep the
    /// interior clear so the Glass opacity and the sidebar tint stay intact.
    pub(super) fn accent_frame(&mut self, bounds: [f32; 4], radius: f32, rt: &crate::overlay_state::OverlayRuntime) {
        use super::{ColorTarget, catalog, motion::alpha};
        use crate::quad::{SOLID_UV, UiVertex};

        let [x, y, w, h] = bounds;
        if !self.modern_menu || radius < 1. || w < 2. * radius || h < 2. * radius {
            return;
        }
        let accent = rt.color_picker.as_ref()
            .and_then(|picker| picker.preview_rgb(ColorTarget::Accent))
            .map_or_else(|| catalog::accent(rt), |rgb| crate::overlay_state::rgb_u8(rgb, 1.));
        let spread = (radius * 1.18).clamp(9., 32.).min(x.min(y).max(0.));
        let strength = if self.light { 0.76 } else { 1. };
        let glass = self.glass;

        let neutral = if self.light { super::DARK_INK } else { super::WHITE };
        self.push_solid(|list| {
            let r = radius;
            let corners = [
                [x + w - r, y + r], [x + w - r, y + h - r],
                [x + r, y + h - r], [x + r, y + r],
            ];
            let power=if glass {0.139-0.069*catalog::luminance(accent)} else {0.035};
            let levels = [(0., power), (spread * 0.32, power*0.36), (spread, 0.)];
            let mut last = [[x + r, y]; 3];
            for (p, (offset, _)) in last.iter_mut().zip(levels) {
                p[1] -= offset;
            }
            for (i, [cx, cy]) in corners.into_iter().enumerate() {
                for step in 0..=8 {
                    let angle = (i as f32 - 1. + step as f32 / 8.) * std::f32::consts::FRAC_PI_2;
                    let (dy, dx) = angle.sin_cos();
                    let next = levels.map(|(offset, _)| [cx + dx * (r + offset), cy + dy * (r + offset)]);
                    for j in 0..2 {
                        let point = |pos, k: usize| UiVertex {
                            pos, uv: SOLID_UV, color: alpha(accent, strength * levels[k].1),
                        };
                        list.append_quad([
                            point(last[j + 1], j + 1), point(next[j + 1], j + 1),
                            point(next[j], j), point(last[j], j),
                        ]);
                    }
                    last = next;
                }
            }
            // The halo already defines the glass silhouette. A second stroke
            // creates a horizontal seam against dark skies.
            if !glass {
                list.push_rounded_border(x,y,w,h,r,false,alpha(neutral,0.115*strength));
            }
        });
    }

    /// Shared fill and border for a menu control. Keep the Minecraft stroke pixel-aligned.
    pub(super) fn panel(&mut self, [x, y, w, h]: [f32; 4], radius: f32, stroke: f32, fill: [f32; 4], edge: [f32; 4]) {
        // Snap opposite edges together so adjacent panels retain equal gutters.
        let (x, y, w, h) = if self.modern_menu {
            (x.round(), y.round(), (x + w).round() - x.round(), (y + h).round() - y.round())
        } else { (x, y, w, h) };
        let modern = self.modern_menu;
        let glass = self.glass;
        let light = self.light;
        let radius = self.metrics.radius(if self.native { radius.min(stroke * 9.) } else { radius });
        self.push_solid(|d| {
            if glass && fill[3] >= 0.70 && edge[3] < 0.8 {
                super::frost::pane(d, [x, y, w, h], radius, fill, edge, light, edge[3] * 0.8);
                if edge[3] > 0.22 {
                    d.push_rounded_border(x, y, w, h, radius, false, edge);
                }
            } else if glass && fill[3] < 0.70 {
                let mut rim = edge;
                rim[3] = (rim[3] + 0.012).min(1.);
                d.push_rounded_rect(x,y,w,h,radius,fill);
                d.push_rounded_border(x,y,w,h,radius,false,rim);
            } else if modern {
                d.push_rounded_rect(x, y, w, h, radius, fill);
                d.push_rounded_border(x, y, w, h, radius, false, edge);
            } else {
                d.push_rect(x, y, w, h, fill);
                d.push_border(x, y, w, h, stroke, edge);
            }
        });
    }

    pub(super) fn current_list_mut(&mut self, tex: ScreenTexture) -> &mut UiDrawList {
        // Bound each CPU allocation. The renderer joins adjacent runs of the
        // same texture into one indexed draw without copying growing vectors.
        let atlas = self.modern_menu && tex == ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY);
        let matches_last = self.batches.batches.last().is_some_and(|(t, d)| {
            *t == tex && !d.is_frozen() && (!atlas || d.vertices.len() < 4 * 224)
        });
        if !matches_last {
            let capacity = if atlas && !self.minecraft_text {
                // In item grids a short label and the next cell's background
                // usually finish before the next item changes the texture.
                let after_item = self.batches.batches.last().is_some_and(|(texture, _)| {
                    matches!(texture, ScreenTexture::ItemAtlas | ScreenTexture::BlockAtlas | ScreenTexture::BlockIconAtlas)
                });
                if after_item { 48 } else { 256 }
            } else if let Some((font, quads)) = self.hud_text && font == tex {
                quads
            } else {
                16
            };
            self.batches.batches.push((tex, UiDrawList::with_capacity(capacity).into()));
        }
        &mut self.batches.batches.last_mut().expect("just pushed").1
    }

    /// Backgrounds use negative UVs, so ui.wgsl never samples their texture.
    /// Draw them in the same list as the following label without sorting quads.
    pub(super) fn use_hud_font(&mut self, modern: bool, initial_quads: usize) {
        let font = if modern && self.modern_font.is_some() {
            ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY)
        } else if self.fixed_pixel {
            ScreenTexture::DynamicUiIcon(crate::quad::PIXEL_FONT_KEY)
        } else {
            ScreenTexture::FontAscii
        };
        self.hud_text = Some((font, initial_quads));
    }

    pub(super) fn push_solid(&mut self, f: impl FnOnce(&mut UiDrawList)) {
        let clip = self.clip_y;
        // The UI shader identifies solid/SDF vertices by negative UVs without
        // sampling the atlas. Keep them in the text stream, in painter's order.
        let texture = if let Some((font, _)) = self.hud_text {
            font
        } else if self.modern_font.is_some() && self.modern_menu && !self.minecraft_text {
            ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY)
        } else {
            ScreenTexture::Solid
        };
        let list = self.current_list_mut(texture);
        let start_quad = list.quad_count();
        f(list);
        if let Some((ymin, ymax)) = clip {
            clip_quads_y(list, start_quad, ymin, ymax);
        }
    }

    /// Record the current tail so effects also cover geometry merged into the last batch.
    pub(super) fn vertex_mark(&self) -> (usize, usize) {
        let batches = &self.batches.batches;
        (batches.len().saturating_sub(1), batches.last().map_or(0, |(_, list)| list.vertices.len()))
    }

    pub(super) fn modulate_since(&mut self, (start, mut skip): (usize, usize), opacity: impl Fn(f32) -> f32) {
        for (_, list) in &mut self.batches.batches[start..] {
            for v in &mut list.vertices[skip..] {
                v.color[3] *= opacity(v.pos[1]);
            }
            skip = 0;
        }
    }

    pub(super) fn fade(&mut self, opacity: f32, draw: impl FnOnce(&mut Self)) {
        if opacity <= 0.001 {
            return;
        }
        let start = self.vertex_mark();
        draw(self);
        if opacity < 0.999 {
            self.modulate_since(start, |_| opacity);
        }
    }

    fn font_size(&self, px: f32) -> f32 {
        if self.modern_menu {
            // Give small labels enough pixels for distinct counters and stems.
            let lift = ((19. - px) / 10.).clamp(0., 1.);
            (px * (1.21 + lift * 0.13)).max(12_f32.min(px * 1.65))
        } else {
            px * 1.19
        }
    }

    pub(super) fn measure(&self, px: f32, bold: bool, modern: bool, text: &str) -> f32 {
        if let Some(mf) = self.text_font(modern, text) {
            mf.measure_text(self.font_size(px), bold, text)
        } else {
            let scale = (px / 8.0).max(0.5);
            if self.fixed_pixel { crate::quad::measure_bitmap::<true>(scale, text) } else { measure_text(scale, text) }
        }
    }

    pub(super) fn value_width(&self, px: f32, text: &str) -> f32 {
        if self.modern_menu
            && let Some(mf) = self.text_font(true, text)
        {
            mf.measure_value(self.font_size(px), text)
        } else {
            self.measure(px, false, self.modern_menu, text)
        }
    }

    /// Keep a fixed cap line and center by advance, not the visible pixels of
    /// individual glyphs. In particular, "11" should not slide within its box.
    pub(super) fn value(&mut self, rect: [f32; 4], px: f32, text: &str, ink: [f32; 4]) {
        let [x, y, w, h] = rect;
        let width = self.value_width(px, text);
        self.label(
            x + (w - width) * 0.5,
            y + (h - px) * 0.5,
            px,
            LabelRole::Value,
            text,
            ink,
        );
    }

    pub(super) fn label(&mut self, x: f32, y: f32, px: f32, role: LabelRole, text: &str, ink: [f32; 4]) -> f32 {
        let bold = role.bold_metrics();
        if self.modern_menu
            && !self.text_outline
            && let Some(mf) = self.text_font(true, text)
        {
            let size = self.font_size(px);
            let ink = self.foreground(ink);
            let clip = self.clip_y;
            let list = self.current_list_mut(ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY));
            let start = list.quad_count();
            let width = mf.draw_label(list, x, y + px * 0.5, size, bold, text, ink, Some(role));
            if let Some((lo, hi)) = clip {
                clip_quads_y(list, start, lo, hi);
            }
            width
        } else {
            self.text(x, y, px, bold, self.modern_menu, text, ink, false)
        }
    }

    /// Use the same advances for both runs. Emphasis can change without
    /// displacing the label, its reset target, or the right-hand control.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn matched_label(
        &mut self,
        x: f32,
        y: f32,
        px: f32,
        role: LabelRole,
        text: &str,
        ink: [f32; 4],
        query: &str,
        highlight: [f32; 4],
        match_role: LabelRole,
    ) -> f32 {
        debug_assert!(role.bold_metrics() && match_role.bold_metrics());
        let query = query.trim();
        let mut rest = text;
        let mut offset = 0.;
        while let Some(range) = match_span(rest, query) {
            if range.start != 0 {
                offset += self.label(x + offset, y, px, role, &rest[..range.start], ink);
            }
            offset += self.label(x + offset, y, px, match_role, &rest[range.clone()], highlight);
            rest = &rest[range.end..];
        }
        if !rest.is_empty() {
            offset += self.label(x + offset, y, px, role, rest, ink);
        }
        offset
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn text(
        &mut self,
        x: f32,
        y: f32,
        px: f32,
        bold: bool,
        modern: bool,
        text: &str,
        color: [f32; 4],
        shadow: bool,
    ) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        if self.text_outline {
            self.text_outline=false;
            let offset=(px/15.).round().max(1.);
            let stroke=if color[0]+color[1]+color[2]<0.9 {[1.,1.,1.,color[3]*0.72]}else{[0.,0.,0.,color[3]*0.85]};
            for (dx,dy) in [(-offset,0.),(offset,0.),(0.,-offset),(0.,offset)] {
                self.text(x+dx,y+dy,px,bold,modern,text,stroke,false);
            }
            self.text_outline=true;
        }
        let color=self.foreground(color);
        let shadow=shadow&&!self.light;
        let clip = self.clip_y;
        if let Some((ymin, ymax)) = clip {
            if y + px * 1.4 < ymin || y > ymax {
                return self.measure(px, bold, modern, text);
            }
        }
        if let Some(mf) = self.text_font(modern, text) {
            let size = self.font_size(px);
            let menu = self.modern_menu;
            let list = self.current_list_mut(ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY));
            let start_quad = list.quad_count();
            let w = if menu {
                mf.push_label(list, x, y + px * 0.5, size, bold, text, color)
            } else {
                mf.push_text(list, x.round(), (y - px * 0.095).round(), size, bold, text, color, shadow)
            };
            if let Some((ymin, ymax)) = clip {
                clip_quads_y(list, start_quad, ymin, ymax);
            }
            w
        } else {
            let scale = (px / 8.0).max(0.5);
            let fixed = self.fixed_pixel;
            let texture = if fixed { ScreenTexture::DynamicUiIcon(crate::quad::PIXEL_FONT_KEY) } else { ScreenTexture::FontAscii };
            let list = self.current_list_mut(texture);
            let start_quad = list.quad_count();
            // Slight vertical alignment adjustment so 8px Minecraft glyphs center nicely in modern rows
            let y_adj = y + (px - 8.0 * scale) * 0.5;
            let w = if fixed {
                list.push_pixel_text(x, y_adj, scale, text, color, shadow)
            } else {
                list.push_text(x, y_adj, scale, text, color, shadow)
            };
            if let Some((ymin, ymax)) = clip {
                clip_quads_y(list, start_quad, ymin, ymax);
            }
            w
        }
    }

    pub(super) fn text_centered_in(
        &mut self,
        rect_x: f32,
        rect_y: f32,
        rect_w: f32,
        rect_h: f32,
        px: f32,
        bold: bool,
        modern: bool,
        text: &str,
        color: [f32; 4],
        shadow: bool,
    ) {
        let tw = self.measure(px, bold, modern, text);
        if self.modern_menu
            && let Some(mf) = self.text_font(modern, text)
        {
            // Center the union of the rendered masks, including descenders, before
            // scrolling clips them. Move by whole pixels to keep native masks crisp.
            let size = self.font_size(px);
            let ink = self.foreground(color);
            let clip = self.clip_y;
            let list = self.current_list_mut(ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY));
            let start = list.quad_count();
            let cx = rect_x + rect_w * 0.5;
            let cy = rect_y + rect_h * 0.5;
            mf.push_label(list, cx - tw * 0.5, cy, size, bold, text, ink);
            let letters = &mut list.vertices[start * 4..];
            if letters.is_empty() {
                return;
            }
            let [mut left, mut top] = letters[0].pos;
            let (mut right, mut bottom) = (left, top);
            for v in letters.iter() {
                left = left.min(v.pos[0]);
                right = right.max(v.pos[0]);
                top = top.min(v.pos[1]);
                bottom = bottom.max(v.pos[1]);
            }
            let dx = (cx - (left + right) * 0.5).round();
            let dy = (cy - (top + bottom) * 0.5).round();
            for v in letters {
                v.pos[0] += dx;
                v.pos[1] += dy;
            }
            if let Some((lo, hi)) = clip {
                clip_quads_y(list, start, lo, hi);
            }
            return;
        }
        let lh = self.text_font(modern, text).map_or(px, |mf| mf.line_height_px(px));
        let tx = rect_x + (rect_w - tw) * 0.5;
        let ty = rect_y + (rect_h - lh) * 0.5;
        self.text(tx, ty, px, bold, modern, text, color, shadow);
    }

    pub(super) fn finish(self) -> ScreenDrawBatches {
        self.batches
    }
}

/// Clips newly appended axis-aligned quads from `start_quad..` strictly within `[y_min, y_max]`,
/// interpolating UVs and colors proportionally so scrollable menus never bleed past clip bounds.
pub(crate) fn clip_quads_y(list: &mut UiDrawList, start_quad: usize, y_min: f32, y_max: f32) {
    let total_quads = list.quad_count();
    for q in start_quad..total_quads {
        let base = q * 4;
        let v0 = list.vertices[base];
        let v1 = list.vertices[base + 1];
        let v2 = list.vertices[base + 2];
        let v3 = list.vertices[base + 3];
        let top = v0.pos[1].min(v1.pos[1]).min(v2.pos[1]).min(v3.pos[1]);
        let bot = v0.pos[1].max(v1.pos[1]).max(v2.pos[1]).max(v3.pos[1]);
        if bot <= y_min || top >= y_max {
            // Degenerate off-screen quad (zero area -> zero GPU rasterization)
            for i in 0..4 {
                list.vertices[base + i].pos = [0.0, 0.0];
                list.vertices[base + i].color[3] = 0.0;
            }
            continue;
        }
        if top >= y_min && bot <= y_max {
            continue;
        }
        // Standard top-left -> top-right -> bottom-right -> bottom-left axis-aligned quad
        let is_axis_aligned =
            (v0.pos[1] - v1.pos[1]).abs() < 0.01 && (v2.pos[1] - v3.pos[1]).abs() < 0.01 && v2.pos[1] > v0.pos[1];
        if is_axis_aligned {
            let h = (v2.pos[1] - v0.pos[1]).max(1e-4);
            let new_top = v0.pos[1].max(y_min);
            let new_bot = v2.pos[1].min(y_max);
            let t0 = ((new_top - v0.pos[1]) / h).clamp(0.0, 1.0);
            let t1 = ((new_bot - v0.pos[1]) / h).clamp(0.0, 1.0);
            let is_textured_or_sdf = v0.uv[0] >= 0.0 || v0.uv[0] <= -5.0;
            let uv_v_top = if is_textured_or_sdf { v0.uv[1] + (v3.uv[1] - v0.uv[1]) * t0 } else { v0.uv[1] };
            let uv_v_bot = if is_textured_or_sdf { v0.uv[1] + (v3.uv[1] - v0.uv[1]) * t1 } else { v3.uv[1] };
            list.vertices[base].pos[1] = new_top;
            list.vertices[base + 1].pos[1] = new_top;
            list.vertices[base + 2].pos[1] = new_bot;
            list.vertices[base + 3].pos[1] = new_bot;
            list.vertices[base].uv[1] = uv_v_top;
            list.vertices[base + 1].uv[1] = uv_v_top;
            list.vertices[base + 2].uv[1] = uv_v_bot;
            list.vertices[base + 3].uv[1] = uv_v_bot;
        } else {
            for i in 0..4 {
                list.vertices[base + i].pos[1] = list.vertices[base + i].pos[1].clamp(y_min, y_max);
            }
        }
    }
}

#[cfg(test)]
mod typography_tests {
    use super::*;
    #[test]
    fn matched_text_stays_on_character_boundaries() {
        assert_eq!(match_span("Zoom settings", "ZOOM"), Some(0..4));
        assert_eq!(match_span("Zoom settings", ""), None);
        assert_eq!(match_span("Opacity", "transparency"), None);
        assert_eq!(match_span("Игра · Яркость", "ярко"), Some(12..20));
        assert_eq!(match_span("É · Scale", "scale"), Some(6..11));
    }

    #[test]
    fn highlighting_only_changes_the_matched_letters() {
        let font = ModernFontAtlas::try_load_bundled().unwrap();
        for pixel in [false, true] {
            let draw = |query: &str| {
                let mut c = Canvas::new(Some(&font));
                c.modern_menu = true;
                c.minecraft_text = pixel;
                let width = c.matched_label(
                    24.,
                    20.,
                    16.,
                    LabelRole::Label,
                    "ABabXYZ",
                    [1.; 4],
                    query,
                    [0.65, 0.51, 1., 1.],
                    LabelRole::Section,
                );
                let out = c.finish();
                let glyphs: Vec<_> = out
                    .batches
                    .iter()
                    .flat_map(|(_, b)| b.vertices.chunks_exact(4))
                    .map(|q| (q[0].pos, q[0].color))
                    .collect();
                (width, glyphs)
            };
            let (before, a) = draw("");
            let (after, b) = draw("ab");
            assert!((before - after).abs() < 0.001);
            assert_eq!(a.len(), 7);
            assert_eq!(&a[4..], &b[4..]);
            assert!(b[..4].iter().all(|v| v.1[0] < 0.8));
        }
    }
}
