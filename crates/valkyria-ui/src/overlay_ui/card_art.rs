//! Every mod card animates its own symbol in place, at the size of its view.
use super::{
    canvas::Canvas,
    icons,
    motion::{alpha, mix},
};
use crate::{
    modern_font::PINNED_MODERN_FONT_ATLAS_KEY,
    overlay_state::ModId,
    screens::ScreenTexture,
};

type Color = [f32; 4];

pub(super) struct Art {
    pub id: ModId,
    pub ink: Color,
    pub accent: Color,
    pub amount: f32,
    pub time: f32,
}

impl Art {
    pub fn draw(&self, c: &mut Canvas<'_>, center: [f32; 2], side: f32) {
        if self.amount > 0.001 {
            let side=crate::modern_font::symbol_size(side);
            self.icon(c, center, side, side / 48.);
        } else if c.modern_font.is_some() {
            icons::symbol(c, icons::mod_symbol(self.id), center[0], center[1], side, self.ink);
        } else {
            icons::draw_icon(c, icons::mod_icon(self.id), center[0], center[1], side, self.ink);
        }
    }

    fn icon(&self, c: &mut Canvas<'_>, [x, y]: [f32; 2], side: f32, unit: f32) {
        use ModId::*;
        let id = self.id;
        let a = self.amount;
        let t = self.time;
        let mut size = side * (1. + a * 0.095);
        let mut cx = x;
        let mut cy = y - unit * a * 1.5;
        let mut rotate = 0.;
        let mut stretch = 1.;
        let wave = (t * 3.8).sin() * a;
        let pulse = (t * 2.8).sin().powi(2) * a;
        let mut emphasis = 0.58 * a;
        match id {
            ToggleSprint | MotionBlur | ConfirmDisconnect => {
                cx += unit * (3. * a + 3. * wave);
            }
            Fullbright | Particles => rotate = a * (t * 1.65).sin() * 0.6,
            Clock | TimeChanger => rotate = 0.12 * wave,
            DamageTint => {
                let beat = (t * 5.).sin().max(0.).powi(6) * a;
                size *= 1. + 0.11 * beat;
                emphasis += beat * 0.35;
            }
            ItemPhysics => {
                let jump = (t * 3.).sin().abs();
                let lift = a * jump;
                cy -= unit * 7. * lift;
                rotate = wave * 0.21;
                let half = size * (0.32 - 0.12 * lift);
                c.push_solid(|d| {
                    d.push_rounded_rect(
                        cx - half,
                        y + size * 0.43,
                        2. * half,
                        2.5 * unit,
                        unit,
                        alpha(self.ink, a * (0.27 - 0.14 * lift)),
                    )
                });
            }
            Crosshair => {
                size = side * (1. + 0.2 * a - 0.11 * pulse);
                cy = y;
            }
            Zoom => size *= 1. + pulse * 0.12,
            Cps => size *= 1. - a * (t * 9.).sin().max(0.).powi(6) * 0.13,
            LowFire => stretch += wave * 0.08,
            FovChanger | Exclusive => stretch -= pulse * 0.10,
            PotionEffects | OldAnimations | Viewmodel | ColorCorrection => rotate = 0.16 * wave,
            HurtCam => rotate = a * (t * 22.).sin() * (-t * 4.).exp() * 0.30,
            Freelook | CameraTweaks | LookBack => cx += wave * 3. * unit,
            ScrollableTooltips | SkinLayers | ItemCounter | Skybox | PlayerPreview | NowPlaying | Picture | CustomText | TabList
            | Speed | Direction | Biome | WorldClock | SessionTime | HealthHud | Saturation | FrameTime => {
                cy -= 2.3 * wave * unit;
            }
            GlintCustomizer | BlockHighlight | GuiBlur => {
                size *= 1. + 0.05 * pulse;
                emphasis += pulse * 0.40;
            }
            Ping | Fps | ScoreboardTweaks | ReachCombo | Hotbar => {
                stretch += 0.065 * pulse;
                cy -= 1.8 * unit * pulse;
            }
            Coordinates | ChatTweaks | Nametags | WeatherChanger => cy -= 2.5 * unit * wave,
            ArmorStatus | InventoryHud | Keystrokes | KillEffects => size *= 1. + 0.065 * pulse,
            WavyCapes => {} // The hem moves independently in glyph().
        }
        // Keep the detail legible even with black accents on dark cards or
        // very pale accents on light ones.
        let contrast = if (super::catalog::luminance(self.ink) > 0.3)
            == (super::catalog::luminance(self.accent) > 0.3)
        {
            emphasis
        } else {
            emphasis * 0.48
        };
        let color = mix(self.ink, self.accent, contrast);
        self.glyph(c, [cx, cy], side, size, stretch, rotate, color);
    }

    fn glyph(
        &self,
        c: &mut Canvas<'_>,
        [x, y]: [f32; 2],
        source_size: f32,
        size: f32,
        stretch: f32,
        angle: f32,
        color: Color,
    ) {
        let id = self.id;
        if c.modern_font.is_none() {
            icons::draw_icon(c, icons::mod_icon(id), x, y, size, color);
            return;
        }
        let clip = c.clip_y;
        let list = c.current_list_mut(ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY));
        let first = list.quad_count();
        let [u0, v0, u1, v1] = icons::mod_symbol(id).at_size(source_size);
        let (sin, cos) = angle.sin_cos();
        // Keep the cape pinned at the shoulders. Adjacent strips share their
        // endpoints and UVs, so there are no gaps as the hem moves.
        let cape = id == ModId::WavyCapes;
        let slices = if cape { 12 } else { 1 };
        for i in 0..slices {
            let (left, top, right, bottom) =
                (0., i as f32 / slices as f32, 1., (i + 1) as f32 / slices as f32);
            list.push_textured_rect(
                0.,
                0.,
                size,
                size,
                [
                    u0 + left * (u1 - u0),
                    v0 + top * (v1 - v0),
                    u0 + right * (u1 - u0),
                    v0 + bottom * (v1 - v0),
                ],
                color,
            );
            let start = list.vertices.len() - 4;
            for (p, [u, v]) in list.vertices[start..].iter_mut().zip([
                [left, top],
                [right, top],
                [right, bottom],
                [left, bottom],
            ]) {
                let bend = if cape {
                    self.amount * v * v * 0.13 * (self.time * 5. - v * 4.).sin()
                } else {
                    0.
                };
                let dx = size * (u - 0.5 + bend);
                let dy = size * (v - 0.5) * stretch;
                p.pos = [x + cos * dx - sin * dy, y + sin * dx + cos * dy];
                // Preserve the original stroke contrast at the top of the icon.
                p.color = mix(color, self.ink, (1. - v) * 0.82);
            }
        }
        if let Some((lo, hi)) = clip {
            super::clip_quads_y(list, first, lo, hi);
        }
    }
}
