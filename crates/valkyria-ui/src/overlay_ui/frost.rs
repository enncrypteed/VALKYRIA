//! Lighting shared by the client menus. All color stops are evaluated on the
//! original rounded quads, so clipping, transitions and click bounds still match.
use super::motion::{alpha, mix};
use crate::quad::UiDrawList;

type Ink = [f32; 4];
const PEARL: Ink = [0.94, 0.965, 1., 1.];
const SHADE: Ink = [0.022, 0.027, 0.052, 1.];

pub(crate) fn wash(
    d: &mut UiDrawList, first: usize, [x, y, w, h]: [f32; 4], upper: Ink, lower: Ink, slant: f32,
) {
    for v in &mut d.vertices[first..] {
        let u = (v.pos[0] - x) / w.max(1.);
        let t = (v.pos[1] - y) / h.max(1.);
        v.color = mix(upper, lower, (t + slant * (u - t)).clamp(0., 1.));
    }
}

/// A bright upper lip and a dark lower edge pick up ambient light independently
/// from the translucent fill. The strongest reflection sits on the upper left.
pub fn pane(
    d: &mut UiDrawList, rect: [f32; 4], radius: f32, base: Ink, _accent: Ink, light: bool, emphasis: f32,
) {
    let [x, y, w, h] = rect;
    let a = base[3];
    let e = emphasis.clamp(0., 1.);
    // Keep the glass independent of the selected accent and the control rim.
    let hi = mix(base, PEARL, if light { 0.06 } else { 0.023 + e * 0.018 });
    let lo = mix(base, SHADE, if light { 0.012 } else { 0.06 });
    let start = d.vertices.len();
    d.push_rounded_rect(x, y, w, h, radius, base);
    wash(d, start, rect, alpha(hi, a), alpha(lo, a), 0.24);
    let first = d.vertices.len();
    d.push_rounded_border(x, y, w, h, radius, false, base);
    let rim = if light { SHADE } else { PEARL };
    wash(d, first, rect, alpha(rim, a * (0.125 + 0.052 * e)), alpha(rim, a * 0.054), 0.24);
}

/// Translucent optical layer over the live world pass. Keep the two edge
/// highlights local to the rounded mask, with no tint behind the letters.
pub(super) fn control_glass(c:&mut super::canvas::Canvas<'_>, rect:[f32;4], dp:f32,
    pointer:Option<[f32;2]>,focus:f32,accent:Ink, recessed:bool) {
    let [x,y,w,h]=rect;
    let light=c.light;
    let radius=c.metrics.radius(11.)*dp;
    let rim=if light {SHADE}else{PEARL};
    let (near,at)=if let Some([mx,my])=pointer {
        let px=mx.clamp(x,x+w);
        let py=my.clamp(y,y+h);
        ((1.-(mx-px).hypot(my-py)/(72.*dp)).max(0.),[px,py])
    } else {(0.,[x,y])};
    let base=if recessed {alpha(SHADE,if light {0.09}else{0.20})}
             else {alpha(PEARL,if light {0.35}else{0.075})};
    c.push_solid(|d| {
        d.push_rounded_rect(x,y,w,h,radius,base);
        let start=d.vertices.len();
        d.push_rounded_rect(x,y,w,h,radius,PEARL);
        wash(d,start,rect,alpha(PEARL,if recessed {0.032}else{0.078}),alpha(PEARL,0.002),0.14);
        if near>0.001 {
            let reach=(w*0.5).min(76.*dp);
            let cx=at[0].clamp(x+reach,x+w-reach);
            d.push_radial_fade(cx-reach,y,2.*reach,h,alpha(PEARL,0.095*near));
        }
        let start=d.vertices.len();
        d.push_rounded_border(x,y,w,h,radius,false,rim);
        wash(d,start,rect,mix(alpha(rim,if light {0.17}else{0.19}),accent,focus),
            mix(alpha(rim,0.085),accent,focus),0.28);
        let span=(w-2.*radius).max(0.);
        glint(d,x+radius,y,span*0.68,dp.max(1.),alpha(PEARL,0.11+0.07*near));
        glint(d,x+radius+span*0.52,y+h-dp.max(1.),span*0.48,dp.max(1.),alpha(PEARL,0.13));
    });
}

/// A one-pixel bevel shares the fill's outline and never covers the label.
pub fn button(
    d: &mut UiDrawList, rect: [f32; 4], radius: f32, top: Ink, bottom: Ink, light: bool, hover: f32,
) {
    let [x, y, w, h] = rect;
    let first = d.vertices.len();
    d.push_rounded_rect(x, y, w, h, radius, top);
    wash(d, first, rect, top, bottom, 0.);
    let first = d.vertices.len();
    d.push_rounded_border(x, y, w, h, radius, false, PEARL);
    let rim = if light { alpha(SHADE, 0.12) } else { alpha(PEARL, 0.25 + 0.19 * hover) };
    wash(d, first, rect, rim, alpha(SHADE, 0.16), 0.16);
}

/// Draw a short, tapered reflection. A single uniform line would look like a divider.
pub(crate) fn glint(d: &mut UiDrawList, x: f32, y: f32, w: f32, height: f32, color: Ink) {
    if w <= 0. || color[3] <= 0. { return; }
    let rect = [x, y, w * 0.5, height];
    let start = d.vertices.len();
    d.push_rect(x, y, rect[2], height, color);
    wash(d, start, rect, alpha(color, 0.), color, 1.);
    let x = x + rect[2];
    let start = d.vertices.len();
    d.push_rect(x, y, rect[2], height, color);
    wash(d, start, [x, y, rect[2], height], color, alpha(color, 0.), 1.);
}

pub(super) fn check(d: &mut UiDrawList, cx: f32, cy: f32, r: f32, color: Ink) {
    progress_check(d, cx, cy, r, color, 1.);
}

pub(super) fn progress_check(d: &mut UiDrawList, cx: f32, cy: f32, r: f32, color: Ink, progress: f32) {
    let x = cx - r * 0.13;
    let y = cy + r * 0.33;
    let stroke = (0.21 * r).max(1.);
    let first = (progress / 0.36).clamp(0., 1.);
    let second = ((progress - 0.36) / 0.64).clamp(0., 1.);
    let (a, b) = (cx - r * 0.47, cy - r * 0.02);
    d.push_solid_line(a, b, a + first * (x-a), b + first * (y-b), stroke, stroke * 0.3, color);
    if second > 0. {
        d.push_solid_line(x, y, x + second * r * 0.61, y - second * r * 0.67, stroke, stroke * 0.3, color);
    }
}

#[cfg(test)]
mod material_tests {
    use super::*;

    #[test]
    fn neutral_glass_does_not_pick_up_the_accent() {
        for light in [false, true] {
            let draw = |accent| {
                let mut list = UiDrawList::new();
                pane(&mut list, [0., 0., 360., 90.], 12., [0.14, 0.14, 0.14, 0.78], accent, light, 0.1);
                list.vertices.iter().map(|v| v.color).collect::<Vec<_>>()
            };
            let colors = draw([1., 0., 0., 1.]);
            assert_eq!(colors, draw([0., 1., 1., 1.]));
            let mut fill = colors.iter().filter(|c| c[3] > 0.7).map(|c| c[0]);
            let first = fill.next().unwrap();
            assert!(fill.all(|r| (r - first).abs() < 0.065));
        }
    }
}

/// Fade both ends of a dotted divider. Only use the free span between controls.
pub(super) fn dotted_rule(d:&mut UiDrawList, left:f32, right:f32, cy:f32, dp:f32, ink:Ink) {
    let width=right-left;
    if width<54.*dp {return;}
    let count=(width/(8.*dp).clamp(5.,12.)).floor().clamp(5.,84.) as usize;
    for i in 0..count {
        let t=(i as f32+0.5)/count as f32;
        let light=4.*t*(1.-t);
        d.push_circle((left+t*width).round()+0.5,cy.floor()+0.5,
            (dp*(0.62+0.4*light)).max(0.65),alpha(ink,0.34*light));
    }
}
