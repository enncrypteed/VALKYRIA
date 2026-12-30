//! Profile avatar. The view and gesture are transient and never stored in profiles.
use super::{
    DARK_INK, HitAction, HitRegion, WHITE,
    canvas::Canvas,
    motion::{alpha, mix},
};
use crate::{
    overlay_state::{ModId, OverlayMode, OverlayRuntime},
    quad::UiDrawList,
    screens::ScreenTexture,
};

type Color = [f32; 4];
type Point = [f32; 2];
const REST: Point = [24., 14.];

#[derive(Default, Clone, Debug)]
pub(super) struct Tracker {
    pointer: Option<Point>,
    target: Option<Point>,
    focus: Option<ModId>,
    keyboard: bool,
    angles: Option<Point>,
    last_time: Option<f64>,
    gesture: Option<(f64, bool)>,
}

// Read the previous frame's *rendered* hit positions, so keyboard navigation
// follows the moving card through scrolling and regrouping.
impl Tracker {
    pub fn observe(&mut self, rt: &OverlayRuntime, hits: &[HitRegion], pointer: Point) {
        if rt.mode != OverlayMode::Menu || rt.store.prefs.reduce_motion {
            *self = Self::default();
            return;
        }
        let pointer = pointer
            .iter()
            .all(|n| n.is_finite() && *n >= 0.)
            .then_some(pointer);
        if self.focus != rt.keyboard_mod {
            self.keyboard = rt.keyboard_mod.is_some();
        } else if pointer.is_some() && self.pointer != pointer {
            self.keyboard = false;
        }
        self.focus = rt.keyboard_mod;
        self.pointer = pointer;
        self.target = if self.keyboard && rt.active_mod_settings.is_none() {
            hits.iter()
                .find_map(|r| match r.action {
                    HitAction::OpenModSettings(id) if Some(id) == self.focus => {
                        Some([r.x + r.w * 0.5, r.y + r.h * 0.5])
                    }
                    _ => None,
                })
                .or(pointer)
        } else {
            pointer
        };
        self.gesture = rt.head_gesture;
    }

    fn direction(center: Point, side: f32, at: Point) -> Point {
        // A virtual focal distance keeps close passes smooth. At long range
        // the azimuth and elevation stay bounded so both eyes remain visible.
        let dx = (at[0] - center[0]) / side.max(1.);
        let dy = (at[1] - center[1]) / side.max(1.);
        let yaw = dx.atan2(4.5 + dy.abs() * 0.32).to_degrees() * 0.46;
        let pitch = dy.atan2(4. + dx.abs() * 0.41).to_degrees() * 0.38;
        [yaw.clamp(-37., 37.), pitch.clamp(-25., 24.)]
    }

    pub fn pose(&mut self, center: Point, side: f32, now: f64) -> Point {
        let target = self
            .target
            .map_or(REST, |at| Self::direction(center, side, at));
        let dt = self.last_time.map_or(1., |last| (now - last) as f32);
        self.last_time = Some(now);
        let angles = self.angles.get_or_insert(target);
        let blend = if !(0.0..0.45).contains(&dt) {
            1.
        } else {
            1. - (-17. * dt).exp()
        };
        for i in 0..2 {
            angles[i] += (target[i] - angles[i]) * blend;
            if (angles[i] - target[i]).abs() < 0.015 {
                angles[i] = target[i];
            }
        }
        let [mut yaw, mut pitch] = *angles;
        if let Some((when, enabled)) = self.gesture {
            let t = ((now - when) / 0.38) as f32;
            if (0.0..1.).contains(&t) {
                let envelope = (std::f32::consts::PI * t).sin();
                if enabled {
                    pitch += 9. * envelope * envelope;
                } else {
                    yaw += 8. * envelope * (std::f32::consts::TAU * t).sin();
                }
            }
        }
        [yaw.clamp(-43., 43.), pitch.clamp(-30., 32.)]
    }
}

struct Cube {
    center: Point,
    x: Point,
    y: Point,
    z: Point,
}
impl Cube {
    fn new(center: Point, side: f32, [yaw, pitch]: Point) -> Self {
        let (sy, cy) = yaw.to_radians().sin_cos();
        let (sp, cp) = pitch.to_radians().sin_cos();
        // Keep the entire outer layer inside the avatar slot at every angle.
        let breadth = cy + sy.abs();
        let extent = breadth.max(cp + sp.abs() * breadth);
        let unit = side * 0.70_f32.min(0.88 / extent);
        Self {
            center,
            x: [unit * cy, -unit * sp * sy],
            y: [0., unit * cp],
            z: [unit * sy, unit * sp * cy],
        }
    }
    fn at(&self, x: f32, y: f32, z: f32) -> Point {
        std::array::from_fn(|i| self.center[i] + self.x[i] * x + self.y[i] * y + self.z[i] * z)
    }
    fn faces(&self, r: f32) -> [[Point; 4]; 3] {
        let back_l = self.at(-r, -r, -r);
        let back_r = self.at(r, -r, -r);
        let front_r = self.at(r, -r, r);
        let front_l = self.at(-r, -r, r);
        let chin_l = self.at(-r, r, r);
        let chin_r = self.at(r, r, r);
        let neck_l = self.at(-r, r, -r);
        let neck_r = self.at(r, r, -r);
        let cap = if self.z[1] >= 0. {
            [back_l, back_r, front_r, front_l]
        } else {
            [chin_l, chin_r, neck_r, neck_l]
        };
        let cheek = if self.z[0] >= 0. {
            [back_l, front_l, chin_l, neck_l]
        } else {
            [front_r, back_r, neck_r, chin_r]
        };
        [cap, cheek, [front_l, front_r, chin_r, chin_l]]
    }
    fn skin(&self, d: &mut UiDrawList) {
        // Skin net in texels [u, v0, v1, shade]. The chin's V axis is inverted.
        let cap = if self.z[1] >= 0. {
            (8., 0.04, 7.96, 1.)
        } else {
            (16., 7.96, 0.04, 0.68)
        };
        let side = if self.z[0] >= 0. { 0. } else { 16. };
        let regions = [cap, (side, 8.04, 15.96, 0.73), (8., 8.04, 15.96, 0.98)];
        for (r, offset) in [(0.5, 0.), (0.5625, 32.)] {
            for (face, (u, v0, v1, shade)) in self.faces(r).into_iter().zip(regions) {
                let uv = [u + offset + 0.04, v0, u + offset + 7.96, v1].map(|p| p / 64.);
                let first = d.vertices.len();
                d.push_textured_rect(0., 0., 1., 1., uv, [shade, shade, shade, 1.]);
                for (vertex, pos) in d.vertices[first..].iter_mut().zip(face) {
                    vertex.pos = pos;
                }
            }
        }
    }
    fn placeholder(&self, d: &mut UiDrawList, accent: Color) {
        let paint = |d: &mut UiDrawList, face: [Point; 4], color: Color| {
            let first = d.vertices.len();
            d.push_rect(0., 0., 1., 1., color);
            for (vertex, pos) in d.vertices[first..].iter_mut().zip(face) {
                vertex.pos = pos;
            }
        };
        let face = mix(accent, WHITE, 0.28);
        for (quad, col) in self.faces(0.54).into_iter().zip([
            if self.z[1] >= 0. {
                mix(face, WHITE, 0.38)
            } else {
                mix(face, DARK_INK, 0.45)
            },
            mix(face, DARK_INK, 0.36),
            face,
        ]) {
            paint(d, quad, col);
        }
        for x in [-0.28_f32, 0.12] {
            let p = |u: f32, v: f32| self.at(x + u, v, 0.54);
            paint(
                d,
                [p(0., -0.09), p(0.16, -0.09), p(0.16, 0.16), p(0., 0.16)],
                DARK_INK,
            );
        }
    }
}

pub(super) fn profile_head(
    c: &mut Canvas<'_>,
    skin: Option<u64>,
    center: Point,
    side: f32,
    accent: Color,
    angles: Point,
) {
    let cube = Cube::new(center, side, angles);
    let shadow = alpha(DARK_INK, if c.light { 0.20 } else { 0.34 });
    c.push_solid(|d| {
        d.push_radial_fade(
            center[0] - side * 0.53,
            center[1] + side * 0.31,
            side * 1.06,
            side * 0.25,
            shadow,
        );
    });
    if let Some(key) = skin {
        cube.skin(c.current_list_mut(ScreenTexture::DynamicUiIcon(key)));
    } else {
        c.push_solid(|d| cube.placeholder(d, accent));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn head_has_six_seamless_faces_and_a_larger_overlay() {
        for amount in [REST, [12., 6.], [37., 25.], [43., 32.], [0.2, 0.1]] {
            let cube = Cube::new([32., 32.], 60., amount);
            let mut list = UiDrawList::new();
            cube.skin(&mut list);
            assert_eq!(list.vertices.len(), 24);
            assert_eq!(list.indices.len(), 36);
            for layer in 0..2 {
                let q = &list.vertices[12 * layer..];
                assert_eq!(q[0].pos, q[4].pos);
                assert_eq!(q[3].pos, q[8].pos);
                assert_eq!(q[6].pos, q[11].pos);
                assert_eq!(q[2].pos, q[9].pos);
                assert!((q[8].uv[0] - (8.04 + 32. * layer as f32) / 64.).abs() < 0.00001);
                for face in q[..12].chunks_exact(4) {
                    let a = face[0].pos;
                    let b = face[1].pos;
                    let c = face[2].pos;
                    assert!((b[0] - a[0]) * (c[1] - a[1]) > (b[1] - a[1]) * (c[0] - a[0]));
                    assert!(
                        face.iter()
                            .all(|v| v.pos.iter().all(|p| (0.0..64.).contains(p)))
                    );
                }
            }
            assert!(list.vertices[12].pos[0] < list.vertices[0].pos[0]);
        }
    }
    #[test]
    fn cursor_turns_towards_all_four_quadrants_and_samples_the_visible_faces() {
        for x in [-750., 750.] {
            for y in [-400., 400.] {
                let pose = Tracker::direction([64., 64.], 96., [64. + x, 64. + y]);
                assert!(x * pose[0] > 0. && y * pose[1] > 0.);
                let mut d = UiDrawList::new();
                Cube::new([64., 64.], 96., pose).skin(&mut d);
                for q in d.vertices.chunks_exact(4) {
                    let a = q[0].pos;
                    let b = q[1].pos;
                    let c = q[2].pos;
                    assert!((b[0] - a[0]) * (c[1] - a[1]) > (b[1] - a[1]) * (c[0] - a[0]));
                    assert!(
                        q.iter()
                            .all(|v| v.pos.iter().all(|p| (16.0..112.).contains(p)))
                    );
                }
                for layer in 0..2 {
                    let faces = &d.vertices[layer * 12..];
                    let cap = (64. * faces[0].uv[0]) as usize;
                    let side = (64. * faces[4].uv[0]) as usize;
                    assert_eq!(cap, layer * 32 + if y > 0. { 8 } else { 16 });
                    assert_eq!(side, layer * 32 + if x > 0. { 0 } else { 16 });
                }
            }
        }
    }

    #[test]
    fn gaze_is_smooth_and_keyboard_focus_yields_to_the_mouse() {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        let hits = [HitRegion::new([480., 100., 240., 160.], HitAction::OpenModSettings(ModId::Clock))];
        let mut g = Tracker::default();
        let center = [100., 660.];
        g.observe(&rt, &hits, [0., 700.]);
        let left = g.pose(center, 44., 1.);
        assert!(left[0] < 0. && left[1] > 0.);
        rt.keyboard_mod = Some(ModId::Clock);
        g.observe(&rt, &hits, [0., 700.]);
        let middle = g.pose(center, 44., 1.02);
        let right = g.pose(center, 44., 1.36);
        assert!(left[0] < middle[0] && middle[0] < right[0] && right[0] > 0. && right[1] < 0.);
        g.observe(&rt, &hits, [12., 500.]);
        assert!(g.pose(center, 44., 1.72)[0] < 0.);
        g.observe(&rt, &hits, [-1., -1.]);
        assert_eq!(g.pose(center, 44., 2.72), REST);
        rt.store.prefs.reduce_motion = true;
        g.observe(&rt, &hits, [1000., 0.]);
        assert_eq!(g.pose(center, 44., 3.), REST);
    }

    #[test]
    fn successful_toggles_trigger_a_brief_gesture_but_blocked_ones_do_not() {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        let mut g = Tracker::default();
        rt.toggle_mod(ModId::Freelook, "mc.hypixel.net", 0.5);
        assert!(rt.head_gesture.is_none());
        rt.store.profile_mut().get_mut(ModId::Clock).enabled = false;
        rt.toggle_mod(ModId::Clock, "", 1.);
        g.observe(&rt, &[], [100., 100.]);
        let center = [100., 100.];
        assert!(g.pose(center, 44., 1.19)[1] > 8.);
        assert_eq!(g.pose(center, 44., 1.5), [0., 0.]);
        rt.toggle_mod(ModId::Clock, "", 2.);
        g.observe(&rt, &[], center);
        assert!(g.pose(center, 44., 2.1)[0] > 2.);
        assert!(g.pose(center, 44., 2.3)[0] < -2.);
        assert_eq!(g.pose(center, 44., 2.5), [0., 0.]);
    }

    #[test]
    fn legacy_flat_head_is_upgraded_on_all_rails() {
        use crate::{
            modern_font::ModernFontAtlas, overlay_state::*, overlay_ui::*,
            vanilla_hud::ScaledResolution,
        };
        let font = ModernFontAtlas::try_load_bundled().unwrap();
        let mut rt = OverlayRuntime::new(
            serde_json::from_str(r#"{"prefs":{"interface_scale":100,"head_3d":false}}"#).unwrap(),
        );
        let mut ui = OverlayUiState::default();
        rt.open_menu();
        rt.page = OverlayPage::Preferences;
        let render = |rt: &mut OverlayRuntime, ui: &mut OverlayUiState| {
            let frame = build_overlay_full_batches(
                rt,
                ui,
                &OverlayTelemetry {
                    elapsed_secs: 3.,
                    profile_skin: Some(773),
                    ..Default::default()
                },
                ScaledResolution::new(1440, 840, 0, false),
                210.,
                130.,
                Some(&font),
            );
            frame
                .batches
                .iter()
                .filter(|(tex, _)| matches!(tex, ScreenTexture::DynamicUiIcon(773)))
                .map(|(_, d)| d.quad_count())
                .sum::<usize>()
        };
        for layout in [
            SidebarLayout::Wide,
            SidebarLayout::Compact,
            SidebarLayout::Icons,
        ] {
            rt.store.prefs.sidebar_layout = layout;
            assert_eq!(render(&mut rt,&mut ui),6);
            let data=serde_json::to_string(&rt.store).unwrap();
            assert!(!data.contains("head_3d"));
        }
    }
}
