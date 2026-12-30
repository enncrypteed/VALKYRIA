//! Encoding shared by the client, Vulkan, wgpu and fxaa.wgsl.
//! firstInstance holds two motion offsets or a GUI blur radius in the low
//! 17 bits and the color grade above it. firstVertex carries the tone controls.

use crate::FrameExtras;

/// Phosphor levels specify retention at 144 Hz. Sampling stays at the game's
/// actual frame rate, but fade steps must be large enough for an 8-bit target.
#[derive(Default)]
pub struct PhosphorClock {
    pending_seconds: f32,
}

impl PhosphorClock {
    pub fn reset(&mut self) {
        self.pending_seconds = 0.;
    }

    pub fn advance(&mut self, retention: f32, delta_secs: f32) -> f32 {
        const REFERENCE_HZ: f32 = 144.;
        const MIN_STEP: f32 = 0.5 / REFERENCE_HZ;
        if !(0.0..0.15).contains(&delta_secs) {
            self.reset();
            return 0.;
        }
        self.pending_seconds += delta_secs;
        if self.pending_seconds < MIN_STEP {
            // Still capture passing highlights without losing a shade on each
            // of the thousands of intermediate frames on an uncapped client.
            return 1.;
        }
        let elapsed = std::mem::take(&mut self.pending_seconds);
        retention.powf(elapsed * REFERENCE_HZ)
    }
}

/// Both backends pass the same normalized coefficient via firstInstance.
pub(crate) fn pack_phosphor(weight: f32) -> u32 {
    (weight.clamp(0., 1.) * 65535.).round() as u32
}

const GUI: u32 = 1 << 16;
const GRADE_SHIFT: u32 = 17;
const FILTER_MASK: u32 = (1 << GRADE_SHIFT) - 1;

#[inline]
pub fn color_grade(saturation: i16, contrast: i16, warmth: i16) -> u32 {
    if [saturation, contrast, warmth] == [0; 3] {
        return 0;
    }
    let sat = (saturation.clamp(-10, 10) + 10) as u32;
    let contrast = (contrast.clamp(-15, 15) + 15) as u32;
    let warmth = (warmth.clamp(-15, 15) + 15) as u32;
    (sat | contrast << 5 | warmth << 10) << GRADE_SHIFT
}

#[inline]
pub fn tone_controls(gamma: i16, vibrance: i16, exposure: i16, highlights: i16, shadows: i16) -> u32 {
    let values = [gamma, vibrance, exposure, highlights, shadows];
    if values == [0; 5] {
        return 0;
    }
    values
        .into_iter()
        .enumerate()
        .fold(0, |bits, (i, v)| bits | ((v + 10) as u32) << (i * 5))
}

#[inline]
pub(crate) fn first_vertex(menu_focus: bool, tone: u32) -> u32 {
    if menu_focus { 0 } else { tone << 2 }
}

#[inline]
pub fn motion_blur(dx: f32, dy: f32) -> u32 {
    let offset = |d: f32| (d.round().clamp(-64., 64.) + 128.) as u32;
    let (x, y) = (offset(dx), offset(dy));
    if x == 128 && y == 128 { 0 } else { x | (y << 8) }
}

#[inline]
pub const fn grade_only(packed: u32) -> u32 {
    packed & !FILTER_MASK
}

/// Radius zero requests a copy with color correction and no FXAA.
#[inline]
pub const fn gui_blur(packed: u32, radius: u32) -> u32 {
    grade_only(packed) | GUI | radius
}

/// Encode the glass geometry in the GUI filter payload. The upper grade
/// bits and the ordinary 8-bit GUI blur path remain independent.
pub fn menu_filter(prefs: &valkyria_ui::overlay_state::OverlayPrefs, w:u32, h:u32) -> u32 {
    let radius=prefs.menu_style.backdrop_radius(h);
    if !prefs.catalog_layout() || !prefs.glass_menu {
        return gui_blur(0,radius);
    }
    let fraction=valkyria_ui::overlay_ui::glass_height(w,h,prefs.interface_scale);
    let extent=(fraction*511.).round().clamp(1.,511.) as u32;
    let shape=(prefs.menu_corners.clamp(-1,1)+1) as u32;
    GUI | (1<<15) | (shape<<13) | (extent<<4) | ((radius+2).clamp(9,24)-9)
}

#[test]
fn glass_filter_keeps_geometry_separate_from_color_grade() {
    let mut prefs=valkyria_ui::overlay_state::OverlayPrefs::default();
    prefs.native_menu=false;
    prefs.tabbed_menu=false;
    prefs.glass_menu=true;
    prefs.dim_backdrop=true;
    prefs.menu_style=valkyria_ui::overlay_state::MenuStyle::Modern;
    for (w,h) in [(854,480),(1920,1080),(3440,1440),(3840,2160)] {
        let filter=menu_filter(&prefs,w,h);
        assert_eq!(grade_only(filter),0);
        assert_ne!(filter & (1<<15),0);
        let height=((filter>>4)&511) as f32/511.;
        assert!((height-valkyria_ui::overlay_ui::glass_height(w,h,prefs.interface_scale)).abs()<0.001);
    }
    let glass = menu_filter(&prefs,1920,1080);
    prefs.dim_backdrop=false;
    assert_eq!(menu_filter(&prefs,1920,1080),glass);
    prefs.glass_menu=false;
    assert_eq!(menu_filter(&prefs,1920,1080),gui_blur(0,prefs.menu_style.backdrop_radius(1080)));
}

#[inline]
pub(crate) fn has_gui_blur(packed: u32) -> bool {
    packed & FILTER_MASK > GUI
}

/// Integer texel loads are exact only for an unfiltered 1:1 background.
/// A zero filter requests FXAA. Only GUI with zero radius requests a copy.
#[inline]
pub(crate) fn can_copy_world(scaled: bool, menu_focus: bool, filter: u32, tone: u32) -> bool {
    !scaled && !menu_focus && filter == gui_blur(0, 0) && tone == 0
}

/// Convert packed `(saturation, contrast, warmth)` color-grade bits into an exact 3×4 affine
/// color transform `clamp(M * rgb + b, 0, 1)` matching `fxaa.wgsl::grade` (when `tone == 0`).
#[inline]
pub(crate) fn affine_color_grade(packed: u32) -> ([f32; 4], [f32; 4], [f32; 4]) {
    let settings = packed >> GRADE_SHIFT;
    if settings == 0 {
        return ([1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]);
    }
    let sat = (settings & 31) as f32 * 0.1;
    let contrast = 1.0 + (((settings >> 5) & 31) as f32 - 15.0) * 0.05;
    let warmth = (((settings >> 10) & 31) as f32 - 15.0) * 0.012;
    let inv_sat = 1.0 - sat;
    let sr = contrast * (1.0 + warmth);
    let sg = contrast;
    let sb = contrast * (1.0 - warmth);
    let base_bias = 0.5 * (1.0 - contrast);
    let br = base_bias * (1.0 + warmth);
    let bg = base_bias;
    let bb = base_bias * (1.0 - warmth);
    let lr = inv_sat * 0.299;
    let lg = inv_sat * 0.587;
    let lb = inv_sat * 0.114;
    (
        [sr * (sat + lr), sr * lg, sr * lb, br],
        [sg * lr, sg * (sat + lg), sg * lb, bg],
        [sb * lr, sb * lg, sb * (sat + lb), bb],
    )
}

#[inline]
pub(crate) fn apply_affine_grade_rgb(
    rgb: [f32; 3],
    r: [f32; 4],
    g: [f32; 4],
    b: [f32; 4],
) -> [f32; 3] {
    let dot4 = |row: [f32; 4]| {
        (row[0] * rgb[0] + row[1] * rgb[1] + row[2] * rgb[2] + row[3]).clamp(0.0, 1.0)
    };
    [dot4(r), dot4(g), dot4(b)]
}

/// One packing path for gameplay and the overlay's before/after comparison.
pub fn grade_settings(c: &valkyria_ui::overlay_state::ModConfig) -> (u32, u32) {
    use valkyria_ui::details::Field as F;
    let t = &c.custom;
    (color_grade(t.saturation, t.contrast, t.temperature), tone_controls(
        c.val(F::Gamma), c.val(F::Vibrance), c.val(F::Exposure),
        c.val(F::Highlights), c.val(F::Shadows),
    ))
}

/// Apply the tone curve in fxaa.wgsl followed by the world color matrix.
/// Called only when the user changes a setting or the selected still.
pub fn grade_still(pixels: &mut [u8], grade: u32, tone: u32) {
    if grade == 0 && tone == 0 { return; }
    let (r, g, b) = affine_color_grade(grade);
    let read = |shift: u32| ((tone >> shift) & 31) as f32 - 10.;
    let gamma = (-0.07 * read(0)).exp2();
    let vibrance = 0.08 * read(5);
    let exposure = (0.1 * read(10)).exp2();
    let highlights = 0.025 * read(15);
    let shadows = 0.025 * read(20);
    let mut curve = [0_f32; 4097];
    if tone != 0 && gamma != 1. {
        for (i, value) in curve.iter_mut().enumerate() {
            *value = (i as f32 / 4096.).powf(gamma);
        }
    }
    for pixel in pixels.chunks_exact_mut(4) {
        let mut rgb = [pixel[0], pixel[1], pixel[2]].map(|x| x as f32 / 255.);
        if tone != 0 {
            let [x, y, z] = rgb;
            let l = 0.299*x + 0.587*y + 0.114*z;
            let chroma = x.max(y).max(z) - x.min(y).min(z);
            let saturation = 1. + vibrance * (1. - chroma);
            let lift = highlights*l*l + shadows*(1.-l)*(1.-l);
            for channel in &mut rgb {
                let v = ((l + (*channel - l)*saturation)*exposure + lift).clamp(0.,1.);
                *channel = if gamma == 1. { v } else { curve[(v*4096.).round() as usize] };
            }
        }
        let out = apply_affine_grade_rgb(rgb, r, g, b);
        pixel[..3].copy_from_slice(&out.map(|x| (x*255.).round() as u8));
    }
}

/// Decisions shared by Vulkan and the wgpu fallback before allocating world targets.
#[derive(Clone, Copy)]
pub(crate) struct WorldPostProcess {
    pub(crate) inline_grade: bool,
    pub(crate) menu_focus: bool,
    pub(crate) filter_pass: bool,
}

impl FrameExtras {
    #[inline]
    pub(crate) fn world_post_process(&self, weak_gpu: bool) -> WorldPostProcess {
        if weak_gpu {
            // Draw the world directly to the output, including any affine color grade.
            // HUD and menu geometry still render in their normal order above the world.
            WorldPostProcess {
                inline_grade: grade_only(self.world_blur) != 0,
                menu_focus: false,
                filter_pass: false,
            }
        } else {
            WorldPostProcess {
                inline_grade: self.can_inline_grade(),
                menu_focus: self.menu_focus,
                filter_pass: self.needs_world_aa_pass(),
            }
        }
    }

    #[inline]
    fn has_filters(&self) -> bool {
        self.motion_retention.is_some() || self.world_blur != 0 || self.grade_extra != 0 || !self.hud_blurs.is_empty()
    }

    /// Finalize once after all screen and world effects have been collected.
    pub fn set_world_fxaa(&mut self, enabled: bool) {
        self.anti_aliasing = enabled;
        if !enabled && self.has_filters() && self.world_blur & FILTER_MASK == 0 {
            self.world_blur = gui_blur(self.world_blur, 0);
        }
    }

    #[inline]
    pub(crate) fn needs_world_filter(&self) -> bool {
        self.anti_aliasing || self.has_filters()
    }

    /// True when the only active world post-effect is the exact affine `(saturation, contrast,
    /// warmth)` color grade — allowing single-pass in-register grading directly into the
    /// swapchain with zero `world_aa` offscreen target or full-screen resolve pass.
    #[inline]
    pub(crate) fn can_inline_grade(&self) -> bool {
        !self.anti_aliasing
            && self.motion_retention.is_none()
            && !self.menu_focus
            && self.grade_extra == 0
            && self.hud_blurs.is_empty()
            && (self.world_blur & FILTER_MASK) == GUI
            && grade_only(self.world_blur) != 0
    }

    /// True when the offscreen `world_aa` framebuffer + fullscreen resolve pass is genuinely required.
    #[inline]
    pub(crate) fn needs_world_aa_pass(&self) -> bool {
        self.needs_world_filter() && !self.can_inline_grade()
    }
}

/// Clip a panel to the render target. Keep the world grade when replacing
/// the full-screen filter on this panel. Empty scissors are invalid on wgpu.
#[inline]
pub(crate) fn hud_regions(
    panels: &[[u32; 5]],
    [width, height]: [u32; 2],
    filter: u32,
) -> impl Iterator<Item = [u32; 5]> + '_ {
    panels.iter().filter_map(move |&[x, y, w, h, radius]| {
        let w = w.min(width.saturating_sub(x));
        let h = h.min(height.saturating_sub(y));
        (w > 0 && h > 0).then_some([x, y, w, h, gui_blur(filter, radius)])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn still_grade_preserves_alpha_and_matches_shader_controls() {
        let source = [51, 102, 153, 71, 0, 0, 0, 19];
        let mut image = source;
        grade_still(&mut image, 0, 0);
        assert_eq!(image, source);
        grade_still(&mut image, color_grade(-10, 0, 0), 0);
        assert_eq!(image, [93, 93, 93, 71, 0, 0, 0, 19]);
        for sign in [-1, 1] {
            let mut image = source;
            let controls = tone_controls(5*sign, 4*sign, 3*sign, 2*sign, sign);
            grade_still(&mut image, 0, controls);
            let f = sign as f32;
            let l: f32 = 0.299*0.2+0.587*0.4+0.114*0.6;
            for (i,c) in [0.2,0.4,0.6].into_iter().enumerate() {
                let v = l + (c-l)*(1.+0.32*f*0.6);
                let t = v*(0.3*f).exp2()+0.05*f*l*l+0.025*f*(1.-l)*(1.-l);
                let expected = 255.*t.clamp(0.,1.).powf((-0.35*f).exp2());
                assert!((image[i] as f32 - expected).abs()<1.);
            }
            assert_eq!((image[3],image[7]),(71,19));
        }
    }

    #[test]
    fn hud_panels_leave_only_an_unfiltered_native_background_copyable() {
        let mut frame = FrameExtras::default();
        frame.hud_blurs.push([24, 16, 320, 48, 7]);
        frame.set_world_fxaa(false);
        let copy = frame.world_blur;
        assert!(frame.needs_world_aa_pass());
        assert!(can_copy_world(false, false, copy, 0));
        assert!(!can_copy_world(true, false, copy, 0));
        assert!(!can_copy_world(false, true, copy, 0));
        assert!(!can_copy_world(false, false, copy, tone_controls(0, 1, 0, 0, 0)));
        for filter in [0, gui_blur(0, 2), gui_blur(color_grade(1, 0, 0), 0), motion_blur(3., 1.)] {
            assert!(!can_copy_world(false, false, filter, 0));
        }
    }

    #[test]
    fn shader_inputs_keep_grade_tone_and_filter_independent() {
        let grade = color_grade(2, 1, -3);
        assert_eq!(grade, (12 | 16 << 5 | 12 << 10) << 17);
        let tone = tone_controls(-10, -5, 0, 5, 10);
        assert_eq!(first_vertex(false, tone) >> 2, 5 << 5 | 10 << 10 | 15 << 15 | 20 << 20);
        assert_eq!(first_vertex(true, tone), 0);
        assert_eq!(motion_blur(0.1, -0.3), 0);
        let motion = motion_blur(-100., 12.);
        assert_eq!(motion, 64 | 140 << 8);
        let mut frame = FrameExtras::default();
        frame.set_world_fxaa(false);
        assert!(!frame.needs_world_filter());
        frame.world_blur = grade | motion;
        frame.set_world_fxaa(false);
        assert_eq!(frame.world_blur, grade | motion);
        frame.world_blur = grade;
        frame.set_world_fxaa(false);
        assert_eq!(frame.world_blur, grade | 65536);
        assert!(frame.needs_world_filter());
    }

    #[test]
    fn weak_gpu_skips_fullscreen_filters_and_keeps_affine_grading() {
        let mut frame = FrameExtras::default();
        frame.menu_focus = true;
        frame.grade_extra = tone_controls(0, 3, 0, 0, 0);
        frame.hud_blurs.push([0, 0, 100, 100, 4]);
        frame.set_world_fxaa(true);
        let grade = color_grade(2, 1, -3);
        for filter in [motion_blur(-4., 1.), gui_blur(0, 5), 0] {
            frame.world_blur = filter;
            let weak = frame.world_post_process(true);
            assert!(!weak.filter_pass && !weak.menu_focus && !weak.inline_grade);

            frame.world_blur |= grade;
            let graded = frame.world_post_process(true);
            assert!(!graded.filter_pass && !graded.menu_focus && graded.inline_grade);
            assert_eq!(affine_color_grade(frame.world_blur), affine_color_grade(grade));

            let normal = frame.world_post_process(false);
            assert!(normal.filter_pass && normal.menu_focus && !normal.inline_grade);
        }
    }

    #[test]
    fn panels_clip_without_changing_order_or_color_grade() {
        let panels = [[12, 14, 8, 20, 6], [20, 0, 10, 10, 4], [1, 2, 3, 4, 5]];
        let grade = color_grade(0, 2, 0);
        let out: Vec<_> = hud_regions(&panels, [16, 16], grade | 10).collect();
        assert_eq!(out, [[12, 14, 4, 2, grade | 65542], [1, 2, 3, 4, grade | 65541]]);
    }

    #[test]
    fn affine_color_grade_matches_fxaa_formula_and_inline_gating() {
        for &(s, c, w) in &[(0, 0, 0), (8, 3, 4), (-10, 15, -15), (5, -8, 12)] {
            let packed = color_grade(s, c, w);
            let (gr, gg, gb) = affine_color_grade(packed);
            let sat = if packed == 0 { 1.0 } else { (s + 10) as f32 * 0.1 };
            let contrast = if packed == 0 { 1.0 } else { 1.0 + c as f32 * 0.05 };
            let warmth = if packed == 0 { 0.0 } else { w as f32 * 0.012 };
            for rgb in [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [0.23, 0.67, 0.41], [0.91, 0.12, 0.85]] {
                let y = 0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2];
                let col = [
                    y + (rgb[0] - y) * sat,
                    y + (rgb[1] - y) * sat,
                    y + (rgb[2] - y) * sat,
                ];
                let ref_rgb = [
                    (((col[0] - 0.5) * contrast + 0.5) * (1.0 + warmth)).clamp(0.0, 1.0),
                    ((col[1] - 0.5) * contrast + 0.5).clamp(0.0, 1.0),
                    (((col[2] - 0.5) * contrast + 0.5) * (1.0 - warmth)).clamp(0.0, 1.0),
                ];
                let got = apply_affine_grade_rgb(rgb, gr, gg, gb);
                for ch in 0..3 {
                    assert!(
                        (got[ch] - ref_rgb[ch]).abs() < 1e-5,
                        "mismatch for ({s},{c},{w}) rgb={rgb:?} ch={ch}: got={} ref={}",
                        got[ch],
                        ref_rgb[ch]
                    );
                }
            }
        }

        // Live color-correction-only path bypasses world_aa completely.
        let make_cc = || {
            let mut f = FrameExtras::default();
            f.world_blur = color_grade(8, 3, 4);
            f.set_world_fxaa(false);
            f
        };
        let f = make_cc();
        assert!(f.can_inline_grade());
        assert!(!f.needs_world_aa_pass());

        // Any extra tone control, FXAA, GUI blur, motion blur, HUD blur, or menu_focus uses world_aa.
        let mut with_tone = make_cc();
        with_tone.grade_extra = tone_controls(0, 2, 0, 0, 0);
        assert!(!with_tone.can_inline_grade());
        assert!(with_tone.needs_world_aa_pass());

        let mut with_fxaa = FrameExtras::default();
        with_fxaa.world_blur = color_grade(8, 3, 4);
        with_fxaa.set_world_fxaa(true);
        assert!(!with_fxaa.can_inline_grade());
        assert!(with_fxaa.needs_world_aa_pass());

        let mut with_gui_blur = FrameExtras::default();
        with_gui_blur.world_blur = gui_blur(color_grade(8, 3, 4), 5);
        with_gui_blur.set_world_fxaa(false);
        assert!(!with_gui_blur.can_inline_grade());
        assert!(with_gui_blur.needs_world_aa_pass());

        let mut with_hud_blur = make_cc();
        with_hud_blur.hud_blurs.push([0, 0, 100, 100, 4]);
        assert!(!with_hud_blur.can_inline_grade());
        assert!(with_hud_blur.needs_world_aa_pass());

        let mut with_menu_focus = make_cc();
        with_menu_focus.menu_focus = true;
        assert!(!with_menu_focus.can_inline_grade());
        assert!(with_menu_focus.needs_world_aa_pass());
    }
}
