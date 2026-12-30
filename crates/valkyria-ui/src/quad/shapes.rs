//! Geometry emitted in painter order. SDF coordinates use negative UV bands
//! and textured item glint uses a negative alpha sentinel.
use super::{ITEM_GLINT_MASKED_COLOR, SOLID_UV, UiDrawList, UiVertex};

impl UiDrawList {
    /// Appends a solid-colored 2D axis-aligned rectangle (`uv = SOLID_UV`).
    pub fn push_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        self.push_gradient_rect(x, y, w, h, color, color);
    }

    /// Appends a vertically interpolated solid 2D rectangle (`uv = SOLID_UV`),
    /// matching vanilla `Gui.drawGradientRect`.
    pub fn push_gradient_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        top_color: [f32; 4],
        bottom_color: [f32; 4],
    ) {
        if !(x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite()) || w <= 0.0 || h <= 0.0 {
            return;
        }
        let top = Self::sanitize_color(top_color);
        let bottom = Self::sanitize_color(bottom_color);
        self.append_solid_rect([x, y, w, h], [top, top, bottom, bottom]);
    }

    /// Appends a solid-colored rotated 2D line segment from `(x0, y0)` to `(x1, y1)` with
    /// perpendicular `thickness` and optional endpoint `cap_extend` (`uv = SOLID_UV`).
    #[allow(clippy::too_many_arguments)]
    pub fn push_solid_line(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        thickness: f32,
        cap_extend: f32,
        color: [f32; 4],
    ) {
        if !(x0.is_finite()
            && y0.is_finite()
            && x1.is_finite()
            && y1.is_finite()
            && thickness.is_finite()
            && cap_extend.is_finite())
            || thickness <= 0.0
        {
            return;
        }
        let c = Self::sanitize_color(color);
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = dx.hypot(dy);
        let half_w = thickness * 0.5;
        if len < 1e-3 {
            let dot_half = half_w + cap_extend.max(0.0);
            self.push_rect(x0 - dot_half, y0 - dot_half, dot_half * 2.0, dot_half * 2.0, c);
            return;
        }
        let ux = dx / len;
        let uy = dy / len;
        let ex0 = x0 - ux * cap_extend;
        let ey0 = y0 - uy * cap_extend;
        let ex1 = x1 + ux * cap_extend;
        let ey1 = y1 + uy * cap_extend;
        // Screen-space (+x right, +y down) left normal for clockwise winding.
        let nx = uy * half_w;
        let ny = -ux * half_w;
        self.append_quad([
            UiVertex { pos: [ex0 + nx, ey0 + ny], uv: SOLID_UV, color: c },
            UiVertex { pos: [ex1 + nx, ey1 + ny], uv: SOLID_UV, color: c },
            UiVertex { pos: [ex1 - nx, ey1 - ny], uv: SOLID_UV, color: c },
            UiVertex { pos: [ex0 - nx, ey0 - ny], uv: SOLID_UV, color: c },
        ]);
    }

    /// Appends a quad using an explicit SDF coordinate band centered at `(band_center, band_center)`.
    ///
    /// - `-10.0`: anti-aliased filled circle / rounded corner
    /// - `-20.0`: 1.25px anti-aliased circle ring / rounded border corner
    /// - `-30.0`: 2.0px anti-aliased circle ring / selection border corner
    /// - `-40.0`: cubic radial soft drop-shadow corner
    #[allow(clippy::too_many_arguments)]
    fn push_sdf_quad(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        u0: f32,
        v0: f32,
        u1: f32,
        v1: f32,
        band_center: f32,
        color: [f32; 4],
    ) {
        let color = Self::sanitize_color(color);
        if color[3] > 0. {
            let uv = [u0, v0, u1, v1].map(|value| band_center + value);
            self.push_atlas_rect([x, y, w, h], uv, color);
        }
    }

    /// Appends a solid quad with independent per-corner RGBA colors `(tl, tr, br, bl)`.
    #[allow(clippy::too_many_arguments)]
    pub fn push_quad_colors(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        tl: [f32; 4],
        tr: [f32; 4],
        br: [f32; 4],
        bl: [f32; 4],
    ) {
        if !(x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite())
            || w <= 0.0
            || h <= 0.0
        {
            return;
        }
        self.append_solid_rect([x, y, w, h], [tl, tr, br, bl].map(Self::sanitize_color));
    }

    #[inline]
    fn append_solid_rect(&mut self, [x, y, w, h]: [f32; 4], [tl, tr, br, bl]: [[f32; 4]; 4]) {
        self.append_quad([
            UiVertex { pos: [x, y], uv: SOLID_UV, color: tl },
            UiVertex { pos: [x + w, y], uv: SOLID_UV, color: tr },
            UiVertex { pos: [x + w, y + h], uv: SOLID_UV, color: br },
            UiVertex { pos: [x, y + h], uv: SOLID_UV, color: bl },
        ]);
    }

    /// Appends an anti-aliased filled circle centered at `(cx, cy)` with pixel radius `r`.
    pub fn push_circle(&mut self, cx: f32, cy: f32, r: f32, color: [f32; 4]) {
        if !r.is_finite() || r <= 0.0 {
            return;
        }
        self.push_sdf_quad(
            cx - r,
            cy - r,
            r * 2.0,
            r * 2.0,
            -1.0,
            -1.0,
            1.0,
            1.0,
            -10.0,
            color,
        );
    }

    /// Appends an anti-aliased hollow circle ring (`thick = false` -> 1.25px, `thick = true` -> 2.0px).
    pub fn push_circle_ring(&mut self, cx: f32, cy: f32, r: f32, thick: bool, color: [f32; 4]) {
        if !r.is_finite() || r <= 0.0 {
            return;
        }
        let band = if thick { -30.0 } else { -20.0 };
        self.push_sdf_quad(
            cx - r,
            cy - r,
            r * 2.0,
            r * 2.0,
            -1.0,
            -1.0,
            1.0,
            1.0,
            band,
            color,
        );
    }

    /// Appends a seamless anti-aliased rounded rectangle with independent corner flags
    /// `(round_tl, round_tr, round_br, round_bl)` and zero internal alpha double-blending.
    #[allow(clippy::too_many_arguments)]
    pub fn push_rounded_rect_corners(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        round_tl: bool,
        round_tr: bool,
        round_br: bool,
        round_bl: bool,
        color: [f32; 4],
    ) {
        if !(x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite() && radius.is_finite())
            || w <= 0.0
            || h <= 0.0
        {
            return;
        }
        let r = radius.max(0.0).min(w * 0.5).min(h * 0.5);
        if r < 0.75 || !(round_tl || round_tr || round_br || round_bl) {
            self.push_rect(x, y, w, h, color);
            return;
        }
        let c = Self::sanitize_color(color);
        if c[3] <= 0.0 {
            return;
        }
        let mid_w = (w - 2.0 * r).max(0.0);
        let mid_h = (h - 2.0 * r).max(0.0);
        if mid_h > 0.0 {
            self.push_rect(x, y + r, w, mid_h, c);
        }
        if mid_w > 0.0 {
            self.push_rect(x + r, y, mid_w, r, c);
            self.push_rect(x + r, y + h - r, mid_w, r, c);
        }
        if round_tl {
            self.push_sdf_quad(x, y, r, r, -1.0, -1.0, 0.0, 0.0, -10.0, c);
        } else {
            self.push_rect(x, y, r, r, c);
        }
        if round_tr {
            self.push_sdf_quad(x + w - r, y, r, r, 0.0, -1.0, 1.0, 0.0, -10.0, c);
        } else {
            self.push_rect(x + w - r, y, r, r, c);
        }
        if round_br {
            self.push_sdf_quad(x + w - r, y + h - r, r, r, 0.0, 0.0, 1.0, 1.0, -10.0, c);
        } else {
            self.push_rect(x + w - r, y + h - r, r, r, c);
        }
        if round_bl {
            self.push_sdf_quad(x, y + h - r, r, r, -1.0, 0.0, 0.0, 1.0, -10.0, c);
        } else {
            self.push_rect(x, y + h - r, r, r, c);
        }
    }

    /// Appends a seamless anti-aliased rounded rectangle with all 4 corners rounded by `radius`.
    #[inline]
    pub fn push_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: [f32; 4]) {
        self.push_rounded_rect_corners(x, y, w, h, radius, true, true, true, true, color);
    }

    /// Appends a crisp anti-aliased rounded border (`thick = false` -> 1.25px, `thick = true` -> 2.0px).
    #[allow(clippy::too_many_arguments)]
    pub fn push_rounded_border(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        thick: bool,
        color: [f32; 4],
    ) {
        if !(x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite() && radius.is_finite())
            || w <= 0.0
            || h <= 0.0
        {
            return;
        }
        let t = if thick { 2.0 } else { 1.25 };
        let r = radius.max(0.0).min(w * 0.5).min(h * 0.5);
        if r < 1.5 {
            self.push_border(x, y, w, h, t, color);
            return;
        }
        let c = Self::sanitize_color(color);
        if c[3] <= 0.0 {
            return;
        }
        let band = if thick { -30.0 } else { -20.0 };
        let mid_w = (w - 2.0 * r).max(0.0);
        let mid_h = (h - 2.0 * r).max(0.0);
        if mid_w > 0.0 {
            self.push_rect(x + r, y, mid_w, t, c);
            self.push_rect(x + r, y + h - t, mid_w, t, c);
        }
        if mid_h > 0.0 {
            self.push_rect(x, y + r, t, mid_h, c);
            self.push_rect(x + w - t, y + r, t, mid_h, c);
        }
        self.push_sdf_quad(x, y, r, r, -1.0, -1.0, 0.0, 0.0, band, c);
        self.push_sdf_quad(x + w - r, y, r, r, 0.0, -1.0, 1.0, 0.0, band, c);
        self.push_sdf_quad(x + w - r, y + h - r, r, r, 0.0, 0.0, 1.0, 1.0, band, c);
        self.push_sdf_quad(x, y + h - r, r, r, -1.0, 0.0, 0.0, 1.0, band, c);
    }

    /// Shade the existing antialiased geometry. The top lip catches more
    /// light than the lower edge, without stacking extra translucent quads.
    pub(crate) fn push_glass(&mut self, [x, y, w, h]: [f32; 4], radius: f32, fill: [f32; 4], edge: [f32; 4]) {
        let start = self.vertices.len();
        self.push_rounded_rect(x, y, w, h, radius, fill);
        let rim = self.vertices.len();
        self.push_rounded_border(x, y, w, h, radius, false, edge);
        // Each fill and border quad is axis-aligned with uniform color.
        // Shade each horizontal pair once, retaining the original quad order.
        for pair in self.vertices[start..rim].chunks_exact_mut(2) {
            let t = ((pair[0].pos[1] - y) / h.max(1.)).clamp(0., 1.);
            for channel in &mut pair[0].color[..3] {
                *channel += (1. - *channel) * (1. - t) * 0.105;
            }
            pair[1].color = pair[0].color;
        }
        for pair in self.vertices[rim..].chunks_exact_mut(2) {
            let t = ((pair[0].pos[1] - y) / h.max(1.)).clamp(0., 1.);
            pair[0].color[3] *= 1. - 0.61 * t;
            pair[1].color[3] = pair[0].color[3];
        }
    }

    /// Shade a rectangle's centre, with coverage falling to zero at the edges.
    pub(crate) fn push_radial_fade(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        self.push_sdf_quad(x, y, w, h, -1., -1., 1., 1., -40., color);
    }

    /// Clip a radial highlight without moving its center. Inset the bounding box
    /// just enough that its four corners are inside the rounded card.
    pub(crate) fn push_clipped_glow(
        &mut self, [cx, cy]: [f32; 2], radius: f32, [x, y, w, h]: [f32; 4],
        corner: f32, color: [f32; 4],
    ) {
        if radius <= 0. { return; }
        let pad = (1. - std::f32::consts::FRAC_1_SQRT_2) * corner + 0.5;
        let left = (cx - radius).max(x + pad);
        let top = (cy - radius).max(y + pad);
        let right = (cx + radius).min(x + w - pad);
        let bottom = (cy + radius).min(y + h - pad);
        self.push_sdf_quad(left, top, right - left, bottom - top,
            (left - cx) / radius, (top - cy) / radius,
            (right - cx) / radius, (bottom - cy) / radius, -40., color);
    }

    /// One cubic-falloff quad using the same distance field as soft shadow corners.
    pub(crate) fn push_glow(&mut self, x: f32, y: f32, radius: f32, color: [f32; 4]) {
        self.push_radial_fade(x - radius, y - radius, radius * 2., radius * 2., color);
    }

    /// Appends a smooth analytical soft drop shadow around rectangle `(x, y, w, h)` with spread `spread`.
    pub fn push_soft_shadow(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        spread: f32,
        color: [f32; 4],
    ) {
        if !spread.is_finite() || spread <= 1.0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let c = Self::sanitize_color(color);
        if c[3] <= 0.0 {
            return;
        }
        let zero = [c[0], c[1], c[2], 0.0];
        let mid = [c[0], c[1], c[2], c[3] * 0.28];
        let s_in = spread * 0.42;
        let s_out = spread - s_in;
        self.push_sdf_quad(x - spread, y - spread, spread, spread, -1.0, -1.0, 0.0, 0.0, -40.0, c);
        self.push_sdf_quad(x + w, y - spread, spread, spread, 0.0, -1.0, 1.0, 0.0, -40.0, c);
        self.push_sdf_quad(x + w, y + h, spread, spread, 0.0, 0.0, 1.0, 1.0, -40.0, c);
        self.push_sdf_quad(x - spread, y + h, spread, spread, -1.0, 0.0, 0.0, 1.0, -40.0, c);
        self.push_quad_colors(x, y - spread, w, s_out, zero, zero, mid, mid);
        self.push_quad_colors(x, y - s_in, w, s_in, mid, mid, c, c);
        self.push_quad_colors(x, y + h, w, s_in, c, c, mid, mid);
        self.push_quad_colors(x, y + h + s_in, w, s_out, mid, mid, zero, zero);
        self.push_quad_colors(x - spread, y, s_out, h, zero, mid, mid, zero);
        self.push_quad_colors(x - s_in, y, s_in, h, mid, c, c, mid);
        self.push_quad_colors(x + w, y, s_in, h, c, mid, mid, c);
        self.push_quad_colors(x + w + s_in, y, s_out, h, mid, zero, zero, mid);
    }

    /// Appends a dashed outline rectangle (used for vanilla HUD ghost bounding boxes in the HUD editor).
    #[allow(clippy::too_many_arguments)]
    pub fn push_dashed_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        dash: f32,
        gap: f32,
        thickness: f32,
        color: [f32; 4],
    ) {
        if w <= 0.0 || h <= 0.0 || dash <= 0.0 || thickness <= 0.0 {
            return;
        }
        let step = (dash + gap.max(0.0)).max(1.0);
        let mut cx = x;
        while cx < x + w {
            let seg = dash.min(x + w - cx);
            self.push_rect(cx, y, seg, thickness, color);
            self.push_rect(cx, y + h - thickness, seg, thickness, color);
            cx += step;
        }
        let mut cy = y + thickness;
        let y_end = y + h - thickness;
        while cy < y_end {
            let seg = dash.min(y_end - cy);
            self.push_rect(x, cy, thickness, seg, color);
            self.push_rect(x + w - thickness, cy, thickness, seg, color);
            cy += step;
        }
    }

    /// Appends a textured 2D quad with UV rectangle `[u0, v0, u1, v1]` and multiplicative `color`.
    pub fn push_textured_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        uv: [f32; 4],
        color: [f32; 4],
    ) {
        if !uv.iter().all(|v| v.is_finite()) {
            return;
        }
        self.push_atlas_rect([x, y, w, h], uv, Self::sanitize_textured_color(color));
    }

    /// Font labels use precomputed atlas UVs and one sanitized color per run.
    #[inline]
    pub(crate) fn push_atlas_rect(&mut self, [x, y, w, h]: [f32; 4], uv: [f32; 4], color: [f32; 4]) {
        if !(x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite()) || w <= 0. || h <= 0. {
            return;
        }
        let x1 = x + w;
        let y1 = y + h;
        let [u0, v0, u1, v1] = uv;

        self.append_quad([
            UiVertex { pos: [x, y], uv: [u0, v0], color },
            UiVertex { pos: [x1, y], uv: [u1, v0], color },
            UiVertex { pos: [x1, y1], uv: [u1, v1], color },
            UiVertex { pos: [x, y1], uv: [u0, v1], color },
        ]);
    }

    /// Appends an alpha-masked enchantment glint quad (`color = ITEM_GLINT_MASKED_COLOR`,
    /// negative alpha `-1.0`) sharing the exact item sprite `uv` in the item's texture atlas batch.
    #[inline]
    pub fn push_glint_rect(&mut self, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4]) {
        self.push_textured_rect(x, y, w, h, uv, ITEM_GLINT_MASKED_COLOR);
    }

    /// Appends a textured 2D quad with top vertices horizontally skewed by `top_skew_x`
    /// (used for vanilla Minecraft `§o` italic glyphs, `+1.5 * scale`).
    #[allow(clippy::too_many_arguments)]
    pub fn push_textured_quad_skewed(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        top_skew_x: f32,
        uv: [f32; 4],
        color: [f32; 4],
    ) {
        if !(x.is_finite()
            && y.is_finite()
            && w.is_finite()
            && h.is_finite()
            && top_skew_x.is_finite()
            && uv[0].is_finite()
            && uv[1].is_finite()
            && uv[2].is_finite()
            && uv[3].is_finite())
            || w <= 0.0
            || h <= 0.0
        {
            return;
        }
        self.append_glyph_quad([x, y, w, h], top_skew_x, uv, Self::sanitize_color(color));
    }

    /// The caller validates the rectangle and UVs and sanitizes the color.
    #[inline]
    pub(super) fn append_glyph_quad(
        &mut self,
        [x, y, w, h]: [f32; 4],
        top_skew_x: f32,
        uv: [f32; 4],
        color: [f32; 4],
    ) {
        let x1 = x + w;
        let y1 = y + h;
        let [u0, v0, u1, v1] = uv;

        // Vanilla 1.8.9 FontRenderer.java:169-175 & 208-214:
        // italic shifts top vertices by +skew and bottom vertices by -skew.
        self.append_quad([
            UiVertex { pos: [x + top_skew_x, y], uv: [u0, v0], color },
            UiVertex { pos: [x1 + top_skew_x, y], uv: [u1, v0], color },
            UiVertex { pos: [x1 - top_skew_x, y1], uv: [u1, v1], color },
            UiVertex { pos: [x - top_skew_x, y1], uv: [u0, v1], color },
        ]);
    }

    /// Appends a crisp 4-edge rectangular border inside `(x, y, w, h)` with edge width `thickness`.
    pub fn push_border(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        thickness: f32,
        color: [f32; 4],
    ) {
        if !(x.is_finite()
            && y.is_finite()
            && w.is_finite()
            && h.is_finite()
            && thickness.is_finite())
            || w <= 0.0
            || h <= 0.0
            || thickness <= 0.0
        {
            return;
        }

        let t = thickness.min(w * 0.5).min(h * 0.5);
        // Top & bottom full-width strips.
        self.push_rect(x, y, w, t, color);
        self.push_rect(x, y + h - t, w, t, color);

        // Left & right interior strips (non-overlapping with top/bottom).
        let inner_h = h - 2.0 * t;
        if inner_h > 0.0 {
            self.push_rect(x, y + t, t, inner_h, color);
            self.push_rect(x + w - t, y + t, t, inner_h, color);
        }
    }
}
