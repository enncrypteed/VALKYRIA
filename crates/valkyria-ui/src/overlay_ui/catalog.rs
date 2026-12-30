//! Native Right Shift browser for the Modern glass theme.
use super::canvas::LabelRole;
use super::canvas::Canvas;
use super::icons::{self, IconKind, draw_icon};
use super::menu::filtered_mods;
use super::motion::{alpha, mix};
use super::card_art::Art;
use super::navigation::draw_star;
use super::{HitAction, HitRegion, INK, INK_2, OverlayUiState, WHITE};
use crate::overlay_state::{
    ModCategory, ModId, OverlayPage, OverlayRuntime, OverlayTelemetry, rgb_u8,
};
use crate::screens::ScreenTexture;

type Color = [f32; 4];

const CARD_RADIUS: f32 = 15.;

pub(super) const DEFAULT_ACCENT: [u8; 3] = [166, 212, 255];

pub(super) fn accent(rt: &OverlayRuntime) -> Color {
    rgb_u8(super::widgets::theme_rgb(rt, super::ColorTarget::Accent), 1.)
}

pub(super) fn luminance(rgb: Color) -> f32 {
    let linear = |x: f32| if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) };
    linear(rgb[0]) * 0.2126 + linear(rgb[1]) * 0.7152 + linear(rgb[2]) * 0.0722
}

// Small marks sit over a tinted selection. Keep the user's color intact on
// the buttons, adjusting only the ink used on the matching tint.
pub(super) fn accent_ink(accent: Color, light: bool) -> Color {
    let l = luminance(accent);
    if light {
        mix(accent, super::DARK_INK, ((l - 0.13) * 2.4).clamp(0., 0.68))
    } else {
        mix(accent, WHITE, ((0.44 - l) * 1.65).clamp(0., 0.70))
    }
}

pub(super) fn card_ink(surface: Color) -> Color {
    if luminance(surface) > 0.25 {
        rgb_u8([49, 53, 70], 1.)
    } else {
        rgb_u8([203, 212, 246], 1.)
    }
}

/// Keep the selected fill intact, choosing readable text instead of bleaching the color.
pub(super) fn on_fill(fill: Color) -> Color {
    let l = luminance(fill);
    // Keep active lettering at full brightness wherever white meets 4.5:1.
    if 1.05 >= 4.5 * (l + 0.05) { return WHITE; }
    let ink = rgb_u8([32, 35, 49], 1.);
    if l + 0.05 >= 4.5 * (luminance(ink) + 0.05) { ink } else { [0., 0., 0., 1.] }
}

fn strip_palette(light: bool, card: Color, accent: Color, level: f32, hover: f32) -> (Color, Color, Color) {
    let ink = if light { super::DARK_INK } else { WHITE };
    let neutral = mix(card, ink, if light { 0.052 } else { 0.058 });
    // Give deep colors room for bright text, even under the hover highlight.
    // Pale custom accents retain dark lettering.
    let deep = ((0.285 - luminance(accent)) / 0.075).clamp(0., 1.);
    let selected = mix(accent, [0., 0., 0., 1.], deep * 0.12);
    let base = mix(neutral, selected, level);
    let shine = |amount| mix(base, WHITE, (amount * level + hover * 0.055) * (1. - 0.78 * deep * level));
    let top = shine(0.12);
    let bottom = shine(0.04);
    let mid = mix(top, bottom, 0.5);

    // Check both ends of the sheen after compositing the caption. At the
    // contrast crossover, sacrifice the sheen before sacrificing readability.
    let strength = super::widgets::label_strength(level, hover);
    let full = on_fill(mid);
    let soft = if strength >= 1. { full } else { mix(mid, full, strength) };
    let hi = luminance(top);
    let lo = luminance(bottom);
    let safe = |fg: f32, bg: f32| (fg.max(bg) + 0.05) >= 4.5 * (fg.min(bg) + 0.05);
    let fg = luminance(soft);
    if safe(fg, hi) && safe(fg, lo) {
        return (top, bottom, soft);
    }
    let fg = luminance(full);
    (if safe(fg, hi) { top } else { mid }, if safe(fg, lo) { bottom } else { mid }, full)
}

/// The animated surface always stays inside the full-size toggle hit area.
/// A keyboard press and the corner badge both illuminate the center.
fn footer_bloom(rt: &OverlayRuntime, id: ModId, now: f64, sw: &HitRegion) -> Option<(f32, [f32; 2])> {
    let (start, action, point) = rt.studio.press.as_ref()?;
    let t = (now - start) as f32 / super::tokens::BLOOM_SECONDS;
    if rt.store.prefs.reduce_motion || *action != HitAction::ToggleMod(id) || !(0. ..1.).contains(&t) {
        return None;
    }
    let origin = point.filter(|&[x, y]| sw.contains(x, y))
        .unwrap_or([sw.x + sw.w * 0.5, sw.y + sw.h * 0.5]);
    Some((t, origin))
}

fn short<'a>(c: &Canvas<'_>, text: &'a str, px: f32, width: f32, bold: bool) -> &'a str {
    let mut s = text;
    while !s.is_empty() && c.measure(px, bold, true, s) > width {
        s = &s[..s.char_indices().next_back().unwrap().0];
    }
    s
}

fn control(x: f32, y: f32, w: f32, h: f32, action: HitAction) -> HitRegion {
    HitRegion { x, y, w, h, action }
}

// Keep category filters with the catalog. The wide rail only switches workspaces.
fn gallery_navigation(
    c: &mut Canvas<'_>, rt: &OverlayRuntime, ui: &mut OverlayUiState, tel: &OverlayTelemetry, page: OverlayPage,
    [x,y,w]: [f32;3], [mx,my]: [f32;2], s: f32,
) {
    use OverlayPage::*;
    let accent = accent(rt);
    let mark = accent_ink(accent, c.light);
    let edge = if c.light { super::DARK_INK } else { WHITE };
    let inset = if rt.store.prefs.sidebar_search { 0. } else { -32. };
    let positions = [
        ("Mods", IconKind::Grid, Some(Mods), 128.),
        ("Wardrobe", IconKind::Shield, Some(Wardrobe), 174.),
        ("Radio",IconKind::Signal,Some(Radio),220.),
        ("Profiles", IconKind::User, Some(Profiles), 266.),
        ("Keybinds", IconKind::Keyboard, Some(Keybinds), 312.),
        ("Edit HUD", IconKind::Layout, None, 389.),
        ("Preferences", IconKind::Gear, Some(Preferences), 435.),
    ];
    for (caption, offset) in [("LIBRARY", 100.), ("WORKSPACE", 362.)] {
        let cy = y + (offset + inset) * s;
        let tw = c.label(x + 10.*s, cy, 11.5*s, LabelRole::Label, caption, alpha(WHITE,0.60));
        let start = x + 20.*s + tw;
        c.push_solid(|d| super::frost::dotted_rule(d,start,x+w-8.*s,cy+6.*s,s,edge));
    }
    for (i, (label, kind, link, offset)) in positions.into_iter().enumerate() {
        let top = y + (offset + inset) * s;
        let hit = control(x, top, w, 40.*s, link.map_or(HitAction::EnterEditor, HitAction::NavPage));
        let hot = ui.motion.nav_hover(i, hit.contains(mx, my));
        let selected = link == Some(page);
        let light=c.light;
        if selected {
            let radius = c.metrics.radius(10.) * s;
            c.push_solid(|d| d.push_rounded_rect(x,top,w,hit.h,radius,accent));
            c.light=false;
        }
        let ink=if selected {on_fill(accent)} else {alpha(WHITE,0.80+0.20*hot)};
        let icon=if selected {ink}else{mix(ink,mark,hot*0.55)};
        icons::nav_icon(c, kind, [x + 19.*s, top + 20.*s], 18.*s, icon, ui.motion.icon_motion(hot));
        let size = super::tokens::NAV_LABEL * s;
        c.label(x + 39.*s, top + (hit.h-size)*0.5, size, if selected { LabelRole::Selected } else { LabelRole::Label }, label, ink);
        c.light=light;
        ui.hits.push(hit);
    }
    // A compact activity readout stays with the active profile.
    let top = y + 483.*s;
    let total = rt.library().included_count();
    let count = ModId::ALL.into_iter().filter(|&id| rt.library().includes(id) && rt.is_mod_active(id, &tel.server_host)).count();
    let ratio = count as f32 / total.max(1) as f32;
    c.panel([x, top, w, 55.*s], 10.*s, s, alpha(edge, 0.037), alpha(edge, 0.10));
    c.text(x + 12.*s, top + 10.*s, 14.*s, true, true, "Enabled", INK_2, false);
    let summary = format!("{count} / {total}");
    let tw = c.value_width(14.*s,&summary);
    c.label(x+w-12.*s-tw, top+10.*s, 14.*s, LabelRole::Value, &summary, INK);
    c.push_solid(|d| {
        let bar = w - 24.*s;
        d.push_rounded_rect(x+12.*s, top+35.*s, bar, 5.*s, 2.5*s, alpha(edge, 0.115));
        if ratio > 0. {
            d.push_rounded_rect(x+12.*s, top+35.*s, bar*ratio, 5.*s, 2.5*s, mark);
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sidebar(
    c: &mut Canvas<'_>,
    rt: &OverlayRuntime,
    ui: &mut OverlayUiState,
    tel: &OverlayTelemetry,
    page: OverlayPage,
    [x, y]: [f32; 2],
    [mx, my]: [f32; 2],
    s: f32,
    preview_grid: bool,
) {
    let active = accent(rt);
    let detail = accent_ink(active, c.light);
    let w = 190. * s;
    let nav_radius = c.metrics.radius(super::tokens::CONTROL) * s;
    let badge_radius = c.metrics.radius(6.) * s;
    let x = x - 2.5 * s;
    // The top wordmark is centered on the *whole rail*, not just its buttons.
    let inset=(super::MENU_PAD*s).round();
    let rail_center=x+106.*s-inset*0.5;
    let header_center=y+25.5*s;
    if rt.store.prefs.private_mode {
        c.push_solid(|d| crate::modern_font::private_mark(d,[rail_center,header_center],22.*s,detail));
    } else if c.modern_font.is_some() {
        use crate::modern_font::{PINNED_MODERN_FONT_ATLAS_KEY,logo_at_height,wing_uv};
        let mark = mix(c.foreground(WHITE),active,0.12);
        let (uv,h)=logo_at_height(25.*s);
        let width=h*5.;
        let left=(rail_center-width*0.5+h*0.73).round();
        let top=(header_center-h*0.5).round();
        let d=c.current_list_mut(ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY));
        let side=(1.34*h).round();
        d.push_textured_rect((left-h*1.46).round(), (header_center-side*0.5).round(),side,side,wing_uv(),WHITE);
        d.push_textured_rect(left,top,width,h,uv,mark);
    } else {
        c.text_centered_in(rail_center-w*0.5,y,w,51.*s,20.*s,true,true,"VALKYRIA",active,false);
    }
    let nav_top = y;
    let y = nav_top + 556. * s;
    let profile = control(x, y, w, 54. * s, HitAction::NavPage(OverlayPage::Profiles));
    let name = if tel.username.is_empty() && rt.store.prefs.private_mode { "Player" } else if tel.username.is_empty() {
        "Valk"
    } else {
        &tel.username
    };
    let over = profile.contains(mx, my);
    let profile_hover = ui.motion.nav_hover(13, over);
    if profile_hover > 0.001 {
        let radius = c.metrics.radius(11.) * s;
        c.push_solid(|d| d.push_rounded_rect(x,y,w,profile.h,radius,alpha(active,0.085*profile_hover)));
    }
    let center=[x+23.*s,y+27.*s];
    let angles=ui.head.pose(center,46.*s,tel.elapsed_secs);
    super::profile_head::profile_head(c,tel.profile_skin,center,46.*s,active,angles);
    for (text, top, px, bold, ink) in [
        (name, 7., 17., true, WHITE),
        (
            rt.store.active_profile.as_str(),
            32.,
            13.,
            false,
            mix(INK_2,detail,profile_hover),
        ),
    ] {
        let text = short(c, text, px * s, w - 60. * s, bold);
        c.label(x+59.*s,y+top*s,px*s,if bold {LabelRole::Selected} else {LabelRole::Description},text,ink);
    }
    ui.hits.push(profile);
    let y = nav_top;
    if rt.store.prefs.sidebar_search {
        let top = y + 47. * s;
        let hit = control(x, top, w, 35. * s, HitAction::QuickSearch);
        let hover = ui.motion.nav_hover(12, hit.contains(mx, my));
        let ink = mix(INK_2, WHITE, hover);
        if hover > 0.005 {
            c.push_solid(|d| d.push_rounded_rect(x,top,w,35.*s,nav_radius,alpha(detail,0.10*hover)));
        }
        icons::nav_icon(c, IconKind::Search, [x + 18.*s, top + 17.5*s], 17.*s, mix(ink, detail, hover), ui.motion.icon_motion(hover));
        c.label(x+38.*s,top+10.*s,14.5*s,LabelRole::Label,"Quick find",ink);

        ui.hits.push(hit);
    }
    if !rt.store.prefs.categories_in_sidebar() {
        gallery_navigation(c, rt, ui, tel, page, [x, y, w], [mx, my], s);
        return;
    }
    let upper=nav_top+if rt.store.prefs.sidebar_search{85.*s}else{52.*s};
    let lower=nav_top+506.*s;
    let overflow=if rt.store.prefs.sidebar_search{76.}else{38.};
    let offset=rt.sidebar_scroll.min(overflow);
    ui.sidebar_area=Some(([x-9.*s,upper,w+18.*s,lower-upper],overflow));
    let y=nav_top-(offset+if rt.store.prefs.sidebar_search{0.}else{16.})*s;
    let mark=c.vertex_mark();
    let first=ui.hits.len();
    let pointer_y=my;
    let my=if (upper..lower).contains(&my){my}else{f32::NEG_INFINITY};
    for (label, dy) in [("LIBRARY", 69.), ("CATEGORIES", 208.)].into_iter().skip(usize::from(rt.store.prefs.sidebar_search)) {
        c.label(x + 9.*s, y + dy*s, 11.5*s, LabelRole::Label, label, alpha(WHITE,0.60));
    }
    let query = if preview_grid {
        String::new()
    } else {
        rt.search_query.trim().to_lowercase()
    };
    use ModCategory::*;
    for (cat, kind, dy) in [
        (All, IconKind::Grid, 87.),
        (Enabled, IconKind::Eye, 125.),
        (Favorites, IconKind::Plus, 163.),
        (Hud, IconKind::Layout, 230.),
        (Pvp, IconKind::Sword, 268.),
        (Visuals, IconKind::Sun, 306.),
        (Qol, IconKind::Magnet, 344.),
    ] {
        let selected =
            page == OverlayPage::Mods && cat == if preview_grid { All } else { rt.category };
        let top = y + dy * s;
        let hit = control(x, top, w, 35. * s, HitAction::SelectCategory(cat));
        let hot = hit.contains(mx, my);
        let t = ui.motion.category(cat, selected);
        let hover = ui.motion.nav_hover(cat as usize, hot);
        let light=c.light;
        if selected || hover>0.005 || t>0.005 {
            c.push_solid(|d|d.push_rounded_rect(x,top,w,hit.h,nav_radius,
                if selected {alpha(active,0.86+0.14*t)}else{alpha(active,0.10*hover+0.15*t)}));
        }
        if selected { c.light=false; }
        let selected_ink=on_fill(active);
        let ink=if selected {selected_ink}else{alpha(WHITE,0.80+0.20*hover)};
        let mark=ink;
        if cat == Favorites {
            if selected && c.modern_font.is_some() {
                icons::symbol(c,crate::modern_font::Symbol::Star,x+18.*s,top+17.5*s,18.*s,ink);
            } else {
                draw_star(c,x+18.*s,top+17.5*s,s,false,1.,0.);
            }
        } else {
            icons::nav_icon(c, kind, [x + 18.*s, top + 17.5*s], 18.*s, mark, ui.motion.icon_motion(hover));
        }
        let label = if cat == Qol { "QoL" } else { cat.label() };
        c.label(x+38.*s, top+8.5*s, super::tokens::NAV_LABEL*s,
            if selected { LabelRole::Selected } else { LabelRole::Label }, label, ink);
        if cat == All {
            c.light = light;
            ui.hits.push(hit);
            continue;
        }
        let count = filtered_mods(rt, cat, &query, &tel.server_host).count();
        let count = ui.motion.counter(cat, count).to_string();
        let on_chip = if selected {selected_ink}else{alpha(WHITE,0.68+0.27*hover)};
        let badge = alpha(on_chip, 0.13*t + hover*0.045);
        c.push_solid(|d| d.push_rounded_rect(x + w - 34. * s, top + 7. * s, 30. * s,
            21. * s, badge_radius, badge));
        c.value([x+w-35.*s, top, 32.*s, 35.*s],12.5*s,&count,on_chip);
        c.light=light;
        ui.hits.push(hit);
    }
    let rule = alpha(c.foreground(INK), 0.17);
    c.push_solid(|d| super::frost::glint(d,x+6.*s,(y+383.*s).round(),w-12.*s,1.,rule));
    for (i, (label, kind, link)) in [
        ("Wardrobe", IconKind::Shield, Some(OverlayPage::Wardrobe)),
        ("Radio",IconKind::Signal,Some(OverlayPage::Radio)),
        ("Edit HUD", IconKind::Layout, None),
        ("Profiles", IconKind::User, Some(OverlayPage::Profiles)),
        ("Keybinds", IconKind::Keyboard, Some(OverlayPage::Keybinds)),
    ]
    .into_iter()
    .enumerate()
    {
        let top = y + (if rt.store.prefs.sidebar_search{392.}else{388.} + i as f32 * if rt.store.prefs.sidebar_search{38.}else{34.}) * s;
        if top+28.*s>lower || top<upper {continue;}
        let hit = control(
            x,
            top,
            w,
            34. * s,
            link.map_or(HitAction::EnterEditor, HitAction::NavPage),
        );
        let hot = hit.contains(mx, my);
        let on = link == Some(page);
        let hover = ui.motion.nav_hover(7 + i, hot);
        let light=c.light;
        if on || hover>0.005 {
            c.push_solid(|d|d.push_rounded_rect(x,top,w,hit.h,nav_radius,if on {active}else{alpha(active,0.10*hover)}));
        }
        if on {c.light=false;}
        let ink = if on {on_fill(active)} else {alpha(WHITE,0.80+0.20*hover)};
        icons::nav_icon(c, kind, [x + 18.*s, top + 17.*s], 18.*s, ink, ui.motion.icon_motion(hover));
        c.label(x+38.*s, top+8.5*s, super::tokens::NAV_LABEL*s,
            if on { LabelRole::Selected } else { LabelRole::Label }, label, ink);
        c.light=light;
        ui.hits.push(hit);
    }
    let (batch,mut skip)=mark;
    for (_,list) in &mut c.batches.batches[batch..]{
        super::canvas::clip_quads_y(list,skip/4,upper,lower);
        skip=0;
    }
    for hit in &mut ui.hits[first..]{
        let bottom=(hit.y+hit.h).min(lower);
        hit.y=hit.y.max(upper);
        hit.h=(bottom-hit.y).max(0.);
    }
    ui.hits.retain(|hit|hit.h>0.);
    let prefs=control(x,lower+5.*s,w,34.*s,HitAction::NavPage(OverlayPage::Preferences));
    let hot=prefs.contains(mx,pointer_y);
    let selected=page==OverlayPage::Preferences;
    let hover = ui.motion.nav_hover(14, hot);
    let ink=if selected{on_fill(active)}else{alpha(WHITE,0.80+0.20*hover)};
    let light=c.light;
    if hot||selected{c.push_solid(|d|d.push_rounded_rect(x,prefs.y,w,prefs.h,nav_radius,if selected{active}else{alpha(active,0.10)}));}
    if selected {c.light=false;}
    icons::nav_icon(c,IconKind::Gear,[x+18.*s,prefs.y+17.*s],18.*s,ink,ui.motion.icon_motion(0.));
    c.label(x+38.*s,prefs.y+8.5*s,super::tokens::NAV_LABEL*s,if selected {LabelRole::Selected} else {LabelRole::Label},"Preferences",ink);
    c.light=light;
    ui.hits.push(prefs);
    c.push_solid(|d|{
        super::frost::glint(d,x+6.*s,lower.round(),w-12.*s,1.,rule);
        let len=(lower-upper)*0.40;
        let pos=upper+(lower-upper-len)*offset/overflow;
        let near = (1.-(mx-x-w).abs()/(26.*s)).clamp(0.,1.);
        d.push_rounded_rect(x+w+5.*s,pos,1.6*s,len,0.8*s,alpha(active,0.23+0.28*near));
    });

}

fn search_width(idle:f32, space:f32, width:f32, focus:f32)->f32 {
    let full=(width*0.29).clamp(248.,308.);
    (idle+(full-idle)*focus).min(space.max(165.))
}

#[test]
fn search_grows_without_covering_neighbors() {
    for space in [181.,220.,340.,540.] {
        let idle=search_width(216.,space,1000.,0.);
        let open=search_width(216.,space,1000.,1.);
        assert!(idle<=open && open<=space);
        assert!((idle..=open).contains(&search_width(216.,space,1000.,0.5)));
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn header(
    c: &mut Canvas<'_>,
    rt: &OverlayRuntime,
    ui: &mut OverlayUiState,
    tel: &OverlayTelemetry,
    [x, y, w]: [f32; 3],
    [mx, my]: [f32; 2],
    s: f32,
    preview_grid: bool,
) {
    let accent = accent(rt);
    let center = y + 25.5 * s;
    let query = if preview_grid {
        ""
    } else {
        rt.search_query.as_str()
    };
    let tx = c.label(x,center-0.5*super::tokens::TITLE*s,super::tokens::TITLE*s,LabelRole::Title,"Mods",WHITE);
    let title_end = x + tx;
    let left = x + w;
    let focused = rt.search_focused && !preview_grid;
    let t = if rt.store.prefs.reduce_motion { focused as u8 as f32 } else { ui.motion.focus.clamp(0.,1.) };
    let media = !preview_grid && !ui.previewing_defaults && !rt.media.hidden &&
        rt.media.track.is_some() && rt.is_mod_active(ModId::NowPlaying,"");
    let reserve = if media {218.} else if ui.previewing_defaults {168.} else {0.};
    let available = (left-title_end)/s-40.-reserve;
    let idle = 154.;
    let sw = search_width(idle, available, w/s, t)*s;
    let sx = left-sw;
    // Anchor the dots to the title. As Search grows, only the right edge fades.
    let occupied = if media { (sx-title_end-32.*s).clamp(0.,322.*s)+12.*s }
        else if ui.previewing_defaults { 260.*s } else { 0. };
    let start = title_end + 14.*s;
    let end = sx - occupied - 12.*s;
    let pitch = (8.*s).round().clamp(5.,14.);
    if end-start >= pitch*3. {
        let color = mix(if c.light { super::DARK_INK } else { INK },accent_ink(accent,c.light),0.38);
        let radius = (pitch*0.095).clamp(0.65,1.15);
        c.push_solid(|d| {
            let count = ((end-start)/pitch).floor() as usize;
            for i in 0..count {
                let px = start+(i as f32+0.5)*pitch;
                let fade = ((px-start).min(end-px)/(6.*pitch)).clamp(0.,1.);
                for row in -2i32..=2 {
                    let opacity = [0.105,0.076,0.039][row.unsigned_abs() as usize];
                    d.push_circle(px.floor()+0.5,(center+row as f32*pitch).floor()+0.5,
                        radius,alpha(color,opacity*fade));
                }
            }
        });
    }
    if ui.previewing_defaults {
        super::preferences::preview_button(c, ui, rt, [sx - 12. * s, center], [mx, my], s);
    } else if media {
        super::media::menu(c,ui,rt,[sx-12.*s,center,sx-title_end-32.*s],s,[mx,my]);
    }
    let hit = control(sx, center - 20. * s, sw, 40. * s, HitAction::FocusSearch);

    let hot = hit.contains(mx, my);
    let hover = ui.motion.toolbar_hover(5, hot);
    let edge = if c.light { super::DARK_INK } else { INK };
    if c.glass {
        let mark = super::widgets::focus_ink(accent,c.light);
        let light=c.light;
        let radius=c.metrics.radius(11.)*s;
        c.push_solid(|d|{
            let strength=0.048 + 0.04*hover + 0.035*t;
            d.push_rounded_rect(sx,hit.y,sw,hit.h,radius,alpha(edge,strength));
            if t>0.001 {
                d.push_radial_fade(sx-8.*s,center-25.*s,sw*0.78,50.*s,alpha(accent,if light {0.11}else{0.20}*t));
            }
            super::frost::glint(d,sx+radius,hit.y,sw-2.*radius,s.max(1.),alpha(edge,0.13+0.07*hover));
            super::frost::glint(d,sx+radius,hit.y+hit.h-s.max(1.),sw-2.*radius,(1.5*s).max(1.),alpha(mark,0.90*t.max(0.42*hover)));
        });
    } else {
    c.panel(
        [sx, hit.y, sw, hit.h],
        11. * s,
        s,
        if c.light { alpha(WHITE, 0.78) } else { [0.018, 0.023, 0.048, 0.44 + 0.20 * t] },
        alpha(mix(edge, super::widgets::focus_ink(accent, c.light), t), 0.10 + 0.68 * t + 0.12 * hover),
    );
    }
    ui.hits.push(hit);
    draw_icon(
        c,
        IconKind::Search,
        (sx + 20. * s).round(),
        center.round(),
        16. * s,
        mix(INK_2,accent_ink(accent,c.light),if focused {1.}else{hover}),
    );
    let px = 14. * s;
    let text_x = sx + 38. * s;
    if query.is_empty() {
        if focused && tel.elapsed_secs.fract()<0.58 {
            c.push_solid(|d|d.push_rect(text_x-3.*s,center-8.*s,s.max(1.),16.*s,accent));
        }
    } else {
        let mut tail = query;
        while !tail.is_empty() && c.measure(px, false, true, tail) > sw - 80. * s {
            tail = &tail[tail.chars().next().unwrap().len_utf8()..];
        }
        let right = text_x
            + c.text(
                text_x,
                center - px * 0.5,
                px,
                false,
                true,
                tail,
                WHITE,
                false,
            );
        if focused && tel.elapsed_secs.fract() < 0.56 {
            c.push_solid(|d| {
                d.push_rect(right + 2. * s, center - 9. * s, s.max(1.), 18. * s, accent)
            });
        }
        if !query.is_empty() {
            let clear = control(
                sx + sw - 36. * s,
                center - 20. * s,
                36. * s,
                40. * s,
                HitAction::ClearSearch,
            );
            draw_icon(
                c,
                IconKind::Close,
                sx + sw - 18. * s,
                center,
                15. * s,
                if clear.contains(mx, my) { WHITE } else { INK_2 },
            );
            ui.hits.push(clear);
        }
    }
}

// Short descriptions keep every card the same height in either font.
// Russian search terms supplement the existing English registry.
pub(super) fn labels(id: ModId) -> (&'static str, &'static str) {
    use ModId::*;
    match id {
        Keystrokes => ("Keyboard and mouse", "клавиши нажатия мышь"),
        Cps => ("Clicks per second", "клики кпс"),
        Fps => ("Frame rate", "кадры фпс"),
        Coordinates => ("Position and direction", "координаты позиция"),
        Ping => ("Network latency", "пинг задержка сеть"),
        Speed => ("Movement speed", "speed movement velocity blocks per second bps kph mph smooth vertical parkour"),
        Direction => ("Compass heading", "direction compass heading bearing facing north south east west axis degrees"),
        Biome => ("Biome and dimension", "biome location region overworld nether dimension biome id"),
        WorldClock => ("World time", "world clock ingame time game ticks day moon phase server time"),
        SessionTime => ("Time connected", "session timer playtime play time duration elapsed hours minutes seconds"),
        HealthHud => ("Health and absorption", "health hp hearts max absorption warning pvp"),
        Saturation => ("Food and saturation", "saturation hunger food exhaustion nutrition low warning pvp"),
        FrameTime => ("Frame timing", "frame time frametime performance fps milliseconds lag spike worst slow"),
        Clock => ("Local time", "часы время"),
        ToggleSprint => ("Sprint without holding", "автобег спринт бег"),
        Crosshair => ("Custom reticle", "прицел"),
        Zoom => ("Magnify your view", "приближение зум"),
        Fullbright => ("World brightness", "яркость свет освещение"),
        Freelook => ("Look around freely", "обзор поворот"),
        ArmorStatus => ("Armor durability", "броня прочность"),
        PotionEffects => ("Effects and timers", "зелья эффекты таймеры"),
        ScoreboardTweaks => ("Sidebar layout", "табло счёт"),
        ReachCombo => ("Hit distance and streaks", "дистанция комбо удар"),
        ItemPhysics => ("Dropped items", "предметы физика"),
        OldAnimations => ("Classic combat motion", "анимации"),
        BlockHighlight => ("Selected block outline", "подсветка рамка блок"),
        DamageTint => ("Hit flash color", "урон цвет"),
        HurtCam => ("Camera shake on hit", "тряска урон камера"),
        GlintCustomizer => ("Enchantment shine", "зачарование блеск"),
        LowFire => ("Fire overlay height", "огонь высота"),
        FovChanger => ("Field of view", "угол поле зрения"),
        Particles => ("Particle scale and tint", "частицы"),
        TimeChanger => ("Time of day", "время день ночь"),
        WeatherChanger => ("Rain and snow", "погода дождь снег"),
        ChatTweaks => ("Chat and timestamps", "чат сообщения"),
        ConfirmDisconnect => ("Ask before leaving", "выход подтверждение"),
        ScrollableTooltips => ("Scroll long tooltips", "подсказки прокрутка"),
        Exclusive => ("Display mode", "экран полноэкранный режим"),
        SkinLayers => ("Raised skin details", "скин объём слои"),
        WavyCapes => ("Animated cloth", "плащ ветер анимация"),
        InventoryHud => ("Inventory preview", "инвентарь"),
        PlayerPreview => ("Player model", "игрок модель"),
        GuiBlur => ("Menu background", "фон размытие меню"),
        MotionBlur => ("Blur while moving", "движение размытие"),
        Skybox => ("Sky and atmosphere", "небо скайбокс"),
        Viewmodel => ("Hand and item position", "рука предмет положение"),
        ColorCorrection => ("World color and tone", "цвет коррекция фильтр"),
        Hotbar => ("Quick access slots", "слоты хотбар"),
        CameraTweaks => ("Perspective controls", "камера перспектива"),
        Nametags => ("Player labels", "ники имена"),
        LookBack => ("Quick perspective change", "камера назад вид от третьего лица"),
        TabList => ("Player list and latency", "таб игроки"),
        Picture => ("Custom HUD image", "изображение"),
        CustomText => ("Live HUD labels", "текст"),
        NowPlaying => ("System media controls", "музыка трек плеер"),
        KillEffects => ("Player elimination effects", "убийства эффекты дрон шар молния"),
        ItemCounter => ("Track item counts", "счётчик счетчик предметы"),
    }
}
/// Layout is shared by animation targets, the scroll extent, and arrow keys.
#[derive(Clone, Debug)]
pub(super) struct CardDrag {
    id: ModId,
    start: [f32;2],
    grab: [f32;2],
    cursor: [f32;2],
    last: f64,
    moving: bool,
    target: ModId,
}

impl CardDrag {
    pub(super) fn preview(&self, list: &mut Vec<ModId>) {
        if self.target == self.id { return; }
        if let (Some(a),Some(b)) = (list.iter().position(|&id| id==self.id),
            list.iter().position(|&id| id==self.target)) {
            let item = list.remove(a);
            list.insert(b,item);
        }
    }
}

pub(super) fn drag_input(rt: &mut OverlayRuntime, ui: &OverlayUiState, inp: &super::OverlayInput<'_>,
    host: &str, out: &mut super::OverlayActionOutput) -> bool {
    if !active(rt) || rt.color_picker.is_some() || !rt.search_query.trim().is_empty() {
        rt.studio.card_drag = None;
        return false;
    }
    let cursor = [inp.mouse_x,inp.mouse_y];
    let Some([x,top,w,h]) = ui.scroll_area else { rt.studio.card_drag = None; return false; };
    let inside = (x..x+w).contains(&cursor[0]) && (top..top+h).contains(&cursor[1]);
    if let Some(mut drag) = rt.studio.card_drag.take() {
        rt.invalidate();
        if inp.escape_pressed || inp.right_pressed || (!inp.left_down && !inp.left_released) { return true; }
        drag.cursor = cursor;
        let dt = (inp.now_secs-drag.last).clamp(0.,0.05) as f32;
        drag.last = inp.now_secs;
        drag.moving |= (cursor[0]-drag.start[0]).hypot(cursor[1]-drag.start[1]) >= 6.;
        if drag.moving {
            let edge = (h*0.095).min(52.);
            if inside && inp.left_down {
                let speed = ((cursor[1]-top-h+edge).max(0.)-(top+edge-cursor[1]).max(0.))/edge;
                rt.scroll_y = (rt.scroll_y+speed*dt*h*1.6-inp.scroll_delta as f32*ui.catalog_pitch*0.5).clamp(0.,ui.max_scroll_y);
            }
            // Target the stationary slots, never an animated neighbor's current bounds.
            let mods = super::menu::ordered_mods(rt,rt.category,"",host);
            let pitch = ui.catalog_pitch.max(1.);
            let cols = ui.catalog_columns.max(1);
            let gap = pitch-ui.catalog_height;
            let col_step = (w+gap)/cols as f32;
            let sections = Sections::new(&mods,cols,ui.catalog_divider/pitch);
            let favorites = &rt.store.prefs.favorites;
            let mut best = f32::INFINITY;
            for (i,&id) in mods.iter().enumerate() {
                if id.meta().is_hud!=drag.id.meta().is_hud || favorites.contains(&id)!=favorites.contains(&drag.id) {continue;}
                let [col,row]=sections.position(i);
                let dx = (cursor[0]-x+gap*0.5)/col_step-col-0.5;
                let dy = (cursor[1]-top+ui.motion.grid_scroll+gap*0.5)/pitch-row-0.5;
                let distance = dx*dx+dy*dy;
                if distance < best { best=distance; drag.target=id; }
            }
        }
        if inp.left_released {
            if inside && !drag.moving {
                super::actions::apply(HitAction::OpenModSettings(drag.id),rt,inp,host,out);
            } else if inside && drag.target != drag.id {
                // Canonicalize old preferences and retain hidden mods on filtered pages.
                let mut order = ModId::ALL.to_vec();
                let saved = &rt.store.prefs.card_order;
                order.sort_by_key(|id| saved.iter().position(|v|v==id).unwrap_or(usize::MAX));
                drag.preview(&mut order);
                rt.store.prefs.card_order = order;
                rt.mark_changed(inp.now_secs);
            }
        } else { rt.studio.card_drag=Some(drag); }
        return true;
    }
    if inside && inp.left_pressed && inp.left_down && !inp.left_released
        && let Some(hit) = ui.hits.iter().rev().find(|r|r.contains(cursor[0],cursor[1]))
        && let HitAction::OpenModSettings(id) = hit.action {
        rt.studio.card_drag=Some(CardDrag {id,start:cursor,cursor,grab:[cursor[0]-hit.x,cursor[1]-hit.y],
            last:inp.now_secs,moving:false,target:id});
        rt.keyboard_mod=None;
        rt.invalidate();
        return true;
    }
    false
}

/// The second section always starts in column zero, even after a partial row.
#[derive(Clone,Copy)]
pub(super) struct Sections {
    split:usize,
    cols:usize,
    extra:f32,
}
impl Sections {
    fn new(mods:&[ModId],cols:usize,extra:f32)->Self {
        let split=mods.first().and_then(|first|mods.iter().position(|m|m.meta().is_hud!=first.meta().is_hud)).unwrap_or(mods.len());
        Self{split,cols,extra}
    }
    pub(super) fn position(self,i:usize)->[f32;2] {
        let (local,base)=if i<self.split {(i,0.)}else{(i-self.split,self.split.div_ceil(self.cols) as f32+self.extra)};
        [(local%self.cols) as f32,base+(local/self.cols) as f32]
    }
    fn next(self,i:usize,delta:isize,len:usize)->usize {
        if i<self.split && delta==self.cols as isize && (i/self.cols+1)*self.cols>=self.split && self.split<len {
            return (self.split+i%self.cols).min(len-1);
        }
        if i>=self.split && delta==-(self.cols as isize) && i-self.split<self.cols {
            let last=self.split-1;
            return (last/self.cols*self.cols+i-self.split).min(last);
        }
        if i<self.split && delta==self.cols as isize {
            return (i+self.cols).min(self.split-1);
        }
        i.saturating_add_signed(delta).min(len-1)
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn cards(
    c: &mut Canvas<'_>,
    rt: &OverlayRuntime,
    ui: &mut OverlayUiState,
    tel: &OverlayTelemetry,
    mods: &[ModId],
    [x, top, w, h]: [f32; 4],
    [mx, my]: [f32; 2],
    s: f32,
    preview_grid: bool,
) -> f32 {
    let prefs=&rt.store.prefs;
    let density = prefs.menu_density.clamp(-1,1);
    // Each card has its own aspect ratio. Never inflate it to fill the viewport.
    let cols = if density < 0 && w >= 1040.*s && w >= 950. { 5 }
        else if w >= 894.*s && w >= 740. { 4 } else { 3 };
    ui.catalog_columns=cols;
    let (width,height,gap) = {
        let gap = ((15. + 2.*density as f32) * s).round();
        let width = (w+gap)/cols as f32-gap;
        // Fit three complete rows in spacious mode. At narrow widths keep
        // the icon, toggle and label separated without stretching the card.
        let ratio = 1.86 - 0.09*density as f32;
        let row_limit=(h-2.*gap)/3.;
        let target=(width/ratio).clamp(110.*s, (143.+density as f32*11.)*s);
        let height=target.min(row_limit.max(110.*s)).floor();
        (width,height,gap)
    };
    let pitch=height+gap;
    ui.catalog_pitch=pitch;
    ui.catalog_height=height;
    let bottom = top + h;
    let divider=(32.*s).round();
    ui.catalog_divider=divider;
    let sections=Sections::new(mods,cols,divider/pitch);
    let total=if mods.is_empty(){0.}else{sections.position(mods.len()-1)[1]*pitch+height};
    let scroll = if preview_grid {
        0.
    } else {
        ui.motion.grid_scroll.clamp(0., (total - h).max(0.))
    };
    let accent = accent(rt);
    let card = super::native::Theme::new(rt).card;
    let dt=if preview_grid || ui.pages.changed {0.}else{ui.motion.layout_dt()};
    ui.motion.grid.begin(mods,[cols as f32,(h/pitch).ceil(),width,height],dt,scroll/pitch,sections);
    if sections.split<mods.len() {
        let mid=(top+sections.split.div_ceil(cols) as f32*pitch-(gap*0.5)+divider*0.5-scroll).round();
        if mid+11.*s>=top && mid-11.*s<=bottom {
            let hud=mods[sections.split].meta().is_hud;
            let name=if hud {"HUD widgets"}else{"Mods"};
            let size=17.*s;
            let ink=accent_ink(accent,c.light);
            let start=(x+26.*s).round();
            let tw=c.measure(size,true,true,name);
            // Three progressively shorter vanes echo the wing in the wordmark.
            c.push_solid(|d| {
                let edge=(3.*s).round().max(1.);
                let pitch=edge+(1.5*s).round().max(1.);
                for i in 0..3 {
                    let k=i as f32;
                    let origin=if rt.store.prefs.private_mode {x+4.*s} else {(x+(5.-2.*k)*s).round()};
                    let line_y=mid+(k-1.)*pitch;
                    d.push_rounded_rect(origin,line_y-edge*0.5,(if rt.store.prefs.private_mode {12.} else {15.-3.5*k})*s,edge,edge*0.4,
                        alpha(ink,1.-0.18*k));
                }
                super::frost::dotted_rule(d,start+tw+12.*s,x+w,mid,s,ink);
            });
            c.text(start,mid-size*0.5,size,true,true,name,INK,false);
        }
    }
    // Departing cards are drawn behind the new order, never included in hit testing.
    let mut visible = [false; ModId::ALL.len()];
    let mut sample=super::hud_edit::telemetry(&OverlayTelemetry::default(),1);
    sample.local_hour=14;
    sample.local_min=35;
    sample.local_sec=27;
    sample.fps_stats=[Some(211),Some(154)];
    sample.username="Player".into();
    sample.avatar=tel.avatar;
    sample.profile_skin=tel.profile_skin;
    let tracked=&rt.store.profile().get(ModId::ItemCounter).hud.counter_items;
    let slot=|id:i16|tel.gallery_items.get(&id).cloned().unwrap_or_default();
    sample.gallery_items.clone_from(&tel.gallery_items);
    for (i,key) in [310,311,312,313].into_iter().enumerate(){
        sample.armor_icons[i]=tel.gallery_items.get(&key).filter(|s|s.uv.is_some()).cloned();
    }
    sample.held_icon=tel.gallery_items.get(&276).filter(|s|s.uv.is_some()).cloned();
    sample.counter_ids.clone_from(tracked);
    sample.counter_icons=tracked.iter().copied().map(slot).collect();
    sample.prepare_item_sample(ModId::InventoryHud,&[],slot);
    sample.inventory=std::mem::take(&mut sample.preview_slots);
    sample.preview_for=None;
    let leaving=ui.motion.grid.leaving;
    let previous=ModId::ALL.into_iter().filter(|id|leaving[*id as usize]).map(|id|(0,id));
    let drag = rt.studio.card_drag.as_ref().filter(|d| d.moving);
    let held = drag.map(|d|d.id);
    let drag_radius = c.metrics.radius(CARD_RADIUS) * s;
    let entries = mods.iter().copied().enumerate();
    for (index,id) in previous.chain(entries.clone().filter(|&(_,id)| Some(id)!=held))
        .chain(entries.filter(|&(_,id)| Some(id)==held)) {
        let ghost=leaving[id as usize];
        let (mx,my)=if ghost {(-1.,-1.)}else{(mx,my)};
        let before_hits=ui.hits.len();
        let was_live=ui.live_preview;
        let row = index / cols;
        let [column,slot,appear]=ui.motion.grid.position(id);
        let mut left=x+column*(width+gap);
        let mut y=top+slot*pitch-scroll;
        if let Some(drag) = drag.filter(|d|d.id==id) {
            let [col,row] = sections.position(index);
            let dest = [x+col*(width+gap),top+row*pitch-scroll];
            c.push_solid(|d| {
                d.push_rounded_rect(dest[0],dest[1],width,height,drag_radius,alpha(accent,0.10));
                d.push_rounded_border(dest[0],dest[1],width,height,drag_radius,false,alpha(accent,0.68));
            });
            left=(drag.cursor[0]-drag.grab[0]).clamp(x,x+(w-width).max(0.));
            y=(drag.cursor[1]-drag.grab[1]).clamp(top,top+(h-height).max(0.));
            ui.motion.grid.carry(id,(left-x)/(width+gap),(y-top+scroll)/pitch);
            c.push_solid(|d|d.push_rounded_rect(left,y,width,height,drag_radius,alpha(card,0.96)));
        }
        if y >= bottom - 0.01 || y + height <= top + 0.01 {
            continue;
        }
        // The middle rows fit entirely within the scrolling viewport. Keep
        // clipping turned on for boundary cards and their hover effects.
        visible[id as usize] = true;
        let clip = c.clip_y;
        if clip.is_some_and(|(lo, hi)| y > lo + 8. * s && y + height < hi - 8. * s) {
            c.clip_y = None;
        }
        let mark=c.vertex_mark();
        sample.elapsed_secs=if rt.store.prefs.reduce_motion {1.}else{tel.elapsed_secs};
        gallery_card(c,rt,ui,tel,&sample,id,[left,y,width,height],[mx,my],my>=top && my<bottom,s,accent,card);
        if held == Some(id) {
            c.push_solid(|d|d.push_rounded_border(left,y,width,height,drag_radius,true,accent));
        }
        let enter = super::motion::ease((ui.motion.age - row.min(3) as f32 * 0.016) / 0.18);
        let fade = appear * enter;
        if fade < 1. {
            c.modulate_since(mark, |_| fade);
        }
        if ghost {
            ui.hits.truncate(before_hits);
            ui.live_preview=was_live;
        }
        c.clip_y = clip;
    }
    ui.motion.finish_cards(&visible);
    total
}

/// Only non-HUD stills are retained. The catalog key already protects
/// preferences, font, profile, query and server changes.
#[derive(Clone, Debug)]
pub(super) struct CardMesh {
    key: CardKey,
    image: crate::screens::ScreenDrawBatches,
}

#[derive(Clone, Debug, PartialEq)]
struct CardKey {
    bounds: [f32; 4],
    clip: Option<(f32, f32)>,
    scale: f32,
    radius: f32,
    accent: Color,
    card: Color,
    level: f32,
    light: bool,
    label: Option<&'static str>,
}

#[allow(clippy::too_many_arguments)]
fn gallery_card(
    c: &mut Canvas<'_>,
    rt: &OverlayRuntime,
    ui: &mut OverlayUiState,
    tel: &OverlayTelemetry,
    sample: &OverlayTelemetry,
    id: ModId,
    [left, y, width, height]: [f32; 4],
    [mx, my]: [f32; 2],
    inside: bool,
    s: f32,
    accent: Color,
    card: Color,
) {
    let blocked = rt.blocked_reason(id, &tel.server_host);
    let on = rt.store.profile().get(id).enabled && blocked.is_none();
    let inset=(5.*s).round().max(3.);
    let strip = (height * 0.26).clamp(32. * s, 37. * s).round();
    let body = control(left, y, width, height, HitAction::OpenModSettings(id));
    let sw = control((left+inset).round(), (y + height - strip-inset).round(),
        (left+width-inset).round()-(left+inset).round(), strip, HitAction::ToggleMod(id));
    let badge = control(left + width - 47. * s, y + 2. * s, 44. * s, 32. * s, HitAction::ToggleMod(id));
    let star = control(left + 4. * s, y + 4. * s, 38. * s, 38. * s, HitAction::ToggleFavorite(id));
    let radius = c.metrics.radius(CARD_RADIUS);
    let over_star = inside && star.contains(mx, my);
    let over_sw = inside && (sw.contains(mx, my) || badge.contains(mx, my));
    let hot = inside && body.contains(mx, my);
    let focused = rt.keyboard_mod == Some(id);
    let show = blocked.is_none() && !rt.store.prefs.reduce_motion;
    let (hover, reveal, time) = ui.motion.card_hover(id, hot || focused,
        show && (hot || focused) && !over_sw && !over_star);
    let level = ui.motion.mod_switch(id, on);
    let glass = c.glass;
    let light = c.light;
    let pointer = hot.then_some([(mx - left) / width, (my - y) / height]);
    let [u, v] = ui.motion.card_light(id, pointer, hover);
    let starred = rt.store.prefs.favorites.contains(&id);
    let [star_hover, switch_hover, pulse] = ui.motion.card_actions(id, starred, over_star, over_sw);
    let found = ui.grouped_settings.then(|| super::menu::visible_match(rt, id)).flatten();
    let bloom = if blocked.is_none() { footer_bloom(rt, id, tel.elapsed_secs, &sw) } else { None };

    // Evaluate every motion channel and rebuild all hit regions, even when
    // the currently visible card art has settled.
    // Bitmap font metrics may change when a resource pack reloads. Reduced
    // motion bypasses the page snapshot, so do not allocate another one.
    let still = ui.defer_catalog_blur
        && !rt.store.prefs.reduce_motion
        && c.modern_font.is_some() && !c.minecraft_text
        && !ui.pages.active && ui.motion.open == 1.
        && ui.motion.grid_scroll == rt.scroll_y && !ui.motion.grid.moving
        && !id.meta().is_hud && !hot && !focused && blocked.is_none() && bloom.is_none()
        && hover == 0. && reveal == 0. && star_hover == 0. && switch_hover == 0. && pulse == 0.
        && (level == 0. || level == 1.);
    let build_card = if still {
        let key = CardKey {
            bounds: [left, y, width, height], clip: c.clip_y, scale: s,
            radius, accent, card, level, light, label: found,
        };
        ui.catalog_cards.resize_with(ModId::ALL.len(), || None);
        if let Some(old) = &ui.catalog_cards[id as usize] && old.key == key {
            c.batches.batches.extend(old.image.batches.iter().cloned());
            ui.hits.extend([body, star, sw, badge]);
            return;
        }
        Some((key, std::mem::take(&mut c.batches)))
    } else {
        None
    };
    let opacity = if glass { 0.57 + hover * 0.10 } else { 1. };
    // Keep colored feedback on the control. Neutral glass behind the
    // illustration keeps the silhouette readable across custom accents.

    let tint = mix(card,accent,0.015*level+0.038*hover);
    let area = [left, y, width, height];
    c.push_solid(|d| {
        if glass {
            super::frost::pane(d, area, radius * s, alpha(tint, opacity), accent, light, hover * 0.55);
        } else {
            d.push_rounded_rect(left, y, width, height, radius * s, tint);
        }
    });
    if glass && !rt.store.prefs.reduce_motion && hover > 0.01 {
        let glow = alpha(accent, if light { 0.055 } else { 0.14 } * hover);
        c.push_solid(|d| {
            d.push_clipped_glow([left + u * width, y + v * height], 86. * s, area, radius * s, glow)
        });
    }
    let star_x = star.x + star.w * 0.5;
    let star_y = star.y + star.h * 0.5;
    let cx = left + width * 0.5;
    let limit = (sw.w - 18. * s).max(1.);
    let btm = sw.y;
    let center_y = (y + btm) * 0.5;
    let surface = mix(rgb_u8(rt.store.prefs.menu_background, 1.), tint, opacity);
    let pale = mix(card_ink(surface), on_fill(surface), 0.70);
    let (upper, lower, label_ink) = strip_palette(light, tint, accent, level, hover.max(switch_hover));
    let [bx,by,bw,bh]=[sw.x,sw.y,sw.w,sw.h];
    let button = [bx, by, bw, bh];
    let corner = (radius*s-inset).max(3.);
    let dot_x = left + width - 16.*s;
    let dot_y = y + 16.*s;
    c.push_solid(|d| {
        if level > 0.001 {
            // Let the switch cast a little light onto the artwork above it.
            // Draw behind the opaque strip so the caption contrast is unchanged.
            let reach = bh * 0.88;
            let glow = alpha(accent, level * if light { 0.14 } else { 0.26 });
            d.push_radial_fade(bx, by - reach, bw, 2. * reach, glow);
        }
        super::frost::button(d, button, corner, upper, lower, light, switch_hover);
        if let Some((t, origin)) = bloom {
            // Lighten behind dark lettering and deepen behind pale lettering.
            let flash = if luminance(label_ink) > 0.5 { super::DARK_INK } else { WHITE };
            d.push_clipped_glow(origin, bw * (0.12 + 0.85 * super::motion::ease(t)),
                button, corner, alpha(flash, 0.23 * (1. - t).powi(2)));
        }
        if focused || !glass || hover > 0.01 {
            let border = if focused { accent } else { alpha(mix(pale, accent, level), 0.065 + hover * 0.25) };
            d.push_rounded_border(left, y, width, height, radius * s, focused, border);
        }
    });
    let side = crate::modern_font::symbol_size(((btm-y)*0.49).min(48.*s).min(64.));
    if blocked.is_none() {
        let r=(3.0+if rt.store.prefs.reduce_motion {0.}else{switch_hover*1.1})*s;
        let signal=accent_ink(accent,light);
        c.push_solid(|d|{
            if level>0.001 {
                d.push_glow(dot_x,dot_y,r*4.1,alpha(accent,0.46*level));
                d.push_circle(dot_x,dot_y,r,alpha(signal,level));
            }
            if level<0.999 {
                d.push_circle_ring(dot_x,dot_y,r+0.7*s,false,alpha(pale,(1.-level)*(0.4+0.4*switch_hover)));
            }
        });
    }
    // Scale dot spacing with the icon, leaving clear lanes for the switch,
    // star and label. A radial envelope avoids a hard rectangular cutoff.
    let hud=id.meta().is_hud && blocked.is_none() && (id!=ModId::Picture || !rt.picture.loaded.is_empty());
    if !hud {
    let pattern = mix(pale, accent_ink(accent, light), level);
    let lamp = accent_ink(accent, light);
    let gain = (0.32 - 0.16*luminance(accent)) * if light {0.68}else{1.};
    let motion = !rt.store.prefs.reduce_motion;
    let dx = if motion { (u-0.5)*width*hover } else {0.};
    let dy = if motion { (v-0.5)*height*hover } else {0.};
    c.push_solid(|d| {
        let step = (side * 0.185).round().clamp(5.,11.);
        let reach = (width*0.46).min(step*13.);
        let cols = (reach/step).floor() as i32;
        let half_h=(btm-y)*0.47;
        let rows=(half_h/step).floor().min(5.) as i32;
        let strength=0.022+gain*(0.21*level+0.46*hover);

        d.push_radial_fade(cx-side*1.36+dx*0.12, y+1.,side*2.72,btm-y-2.,alpha(lamp,strength));
        for row in -rows..=rows {
            let py=row as f32*step;
            for col in -cols..=cols {
                let px=(col as f32+0.5*(row & 1) as f32)*step;
                if py < 0. && px.abs()>width*0.5-46.*s && center_y+py<y+34.*s { continue; }
                let radial=(px*px+py*py)/(side*side);
                let inner=((radial-0.24)*3.6).clamp(0.,1.);
                let edge=(1.-(px/reach).powi(2)-(py/half_h).powi(2)).max(0.);
                let fade=inner*inner*(3.-2.*inner)*edge*(2.-edge);
                if fade<0.035 {continue;}
                let near=(1.-((px-dx).powi(2)+(py-dy).powi(2))/(side*side)).max(0.)*hover;
                let r=(step*(0.075+0.068*fade+0.035*near)).max(0.65);
                d.push_circle((cx+px).floor()+0.5,(center_y+py).floor()+0.5,r,
                    alpha(pattern,fade*(0.12+0.05*level+0.23*near)));
            }
        }
        if level>0.01 || hover>0.01 {
            d.push_radial_fade(left+width*0.06,btm-side*0.64,width*0.88,side*0.64,
                alpha(accent,gain*(0.21*level+0.24*hover)));

        }
    });
    }
    if hud {
        // Keep the sample clear and restrict the texture to the outer margins.
        let tone=mix(pale,accent_ink(accent,light),0.38+0.32*level);
        let step=(6.*s).round().max(4.);
        let rows=(((btm-y)*0.32/step).floor() as i32).clamp(1,5);
        let reach=(width*0.14).min(step*5.);
        c.push_solid(|d| {
            d.push_radial_fade(left+width*0.08,y+1.,width*0.84,btm-y-2.,
                alpha(accent,0.038*level+0.06*hover));
            for sign in [-1.,1.] {
                for j in -rows..=rows {
                    let dy=j as f32*step;
                    let fade=1.-(j as f32/(rows+1) as f32).powi(2);
                    for i in 0..4 {
                        let depth=step*(i as f32+1.5);
                        if depth>reach || center_y+dy<y+32.*s {continue;}
                        let amount=fade*(1.-depth/reach);
                        let px=cx+sign*(width*0.5-depth);
                        d.push_circle(px.floor()+0.5,(center_y+dy).floor()+0.5,
                            (step*0.14).max(0.65),alpha(tone,amount*(0.25+hover*0.28)));
                    }
                }
            }
        });
    }
    let before=c.vertex_mark();
    if hud {
        let w=width-24.*s;
        let h=(btm-y-18.*s).max(1.);
        if id==ModId::PlayerPreview {
            if sample.avatar.available {
                let edge=h.min(w);
                c.current_list_mut(ScreenTexture::DynamicUiIcon(super::AVATAR_PREVIEW_KEY))
                    .push_textured_rect(cx-edge*0.5,center_y-edge*0.5,edge,edge,[0.,0.,1.,1.],WHITE);
            }
        } else {
            let cfg=rt.store.profile().get(id);
            super::studio::hud_sample(c,ui,rt,sample,id,cfg,[cx,center_y,w,h],1.45*s*(1.+0.045*reveal));
        }
        if let Some((lo,hi))=c.clip_y {
            let (start,mut skip)=before;
            for (_,batch) in &mut c.batches.batches[start..] {
                super::canvas::clip_quads_y(batch,skip/4,lo,hi);
                skip=0;
            }
        }
        ui.live_preview |= reveal>0.001;
    }
    if blocked.is_some() {
        draw_icon(c, IconKind::Lock, cx, center_y, side, pale);
    } else if c.vertex_mark()==before {
        let amount = if show { reveal } else { 0. };
        ui.live_preview |= amount > 0.001;
        let color = mix(pale, on_fill(surface), 0.38 + level * 0.48 + hover * 0.14);
        let ink = alpha(color, 0.82 + 0.18 * level.max(hover));
        let art = Art {id, ink, accent, amount, time};
        art.draw(c, [cx, center_y], side);
    }
    let custom;
    let text = if let Some(host) = blocked {
        custom = format!("Blocked on {host}");
        custom.as_str()
    } else if let Some(field) = found {
        custom = format!("{}  /  {field}", id.meta().name);
        custom.as_str()
    } else {
        id.meta().name
    };
    let mut px = (16.5 * s).min(0.49 * strip);
    let mut advance = c.measure(px, true, true, text);
    if limit < advance.max(1.) {
        px *= limit / advance.max(1.);
        advance = c.measure(px, true, true, text);
    }
    // The strip has already selected a foreground for its own fill.
    let light_menu = c.light;
    c.light = false;
    let term = if found.is_some() {
        super::menu::option_term(&rt.search_query,id.meta().name)
    } else { rt.search_query.trim() };
    let match_ink = if term.is_empty() || blocked.is_some() { label_ink } else {
        // A selected custom swatch can be very pale. Compare both edges
        // before tinting the matching letters.
        let candidate = super::widgets::search_ink(accent,light_menu);
        let fg = luminance(candidate);
        if [upper,lower].into_iter().all(|bg| {
            let l=luminance(bg);
            fg.max(l)+0.05 >= 4.5*(fg.min(l)+0.05)
        }) {candidate} else {on_fill(mix(upper,lower,0.5))}
    };
    c.matched_label((bx+(bw-advance)*0.5).round(),(by+bh*0.5).round()-px*0.5,px,
        if on {LabelRole::Selected} else {LabelRole::Label}, text,label_ink,
        if blocked.is_some() {""} else {term},match_ink,LabelRole::Section);
    c.light = light_menu;
    let opacity = if starred || focused { 1. } else { hover };
    if opacity > 0.001 {
        c.fade(opacity, |c| {
            draw_star(c, star_x, star_y, s * (1. + 0.17 * pulse + 0.08 * star_hover), starred, star_hover, hover)
        });
    }
    if let Some((key, mut prefix)) = build_card {
        for (_, list) in &mut c.batches.batches {
            list.freeze();
        }
        prefix.batches.extend(c.batches.batches.iter().cloned());
        let image = std::mem::replace(&mut c.batches, prefix);
        ui.catalog_cards[id as usize] = Some(CardMesh { key, image });
    }
    ui.hits.extend([body, star, sw, badge]);
}

pub(super) fn active(rt: &OverlayRuntime) -> bool {
    rt.mode == crate::overlay_state::OverlayMode::Menu
        && rt.page == OverlayPage::Mods
        && rt.active_mod_settings.is_none()
        && rt.store.prefs.catalog_layout()
}
pub(super) fn set_opacity(rt: &mut OverlayRuntime, ui: &OverlayUiState, x: f32, now: f64) {
    if let Some(hit) = ui
        .hits
        .iter()
        .find(|h| matches!(h.action, HitAction::GlassOpacity))
    {
        let t = ((x - hit.x) / hit.w.max(1.)).clamp(0., 1.);
        let opacity = 34 + (58. * t).round() as u8;
        if opacity != rt.store.prefs.glass_opacity {
            rt.store.prefs.glass_opacity = opacity;
            rt.mark_changed(now);
        }
    }
}

pub(super) fn keyboard(
    rt: &mut OverlayRuntime,
    ui: &OverlayUiState,
    input: &super::OverlayInput<'_>,
    host: &str,
) -> bool {
    if input.ctrl_down {
        return false;
    }
    let cols = ui.catalog_columns.max(1);
    let delta = match input.last_pressed_key.unwrap_or("") {
        "ArrowUp" => -(cols as isize),
        "ArrowDown" => cols as isize,
        "ArrowLeft" if !rt.search_focused => -1,
        "ArrowRight" if !rt.search_focused => 1,
        "Space" | "KeyF" if !rt.search_focused => 0,
        _ if input.enter_pressed && !rt.search_focused => 0,
        _ => return false,
    };
    let q = rt.search_query.trim().to_lowercase();
    let mods = super::menu::ordered_mods(rt, rt.category, &q, host);
    if mods.is_empty() {
        return false;
    }
    let current = mods.iter().position(|id| Some(*id) == rt.keyboard_mod);
    if delta == 0 {
        let Some(i) = current else { return false };
        let id = mods[i];
        if input.last_pressed_key == Some("KeyF") {
            let favorites = &mut rt.store.prefs.favorites;
            if !favorites.remove(&id) {
                favorites.insert(id);
            }
            rt.mark_changed(input.now_secs);
        } else if input.enter_pressed {
            rt.grid_return_y = rt.scroll_y;
            rt.active_mod_settings = Some(id);
            rt.scroll_y = 0.;
            rt.invalidate();
        } else {
            if !rt.store.prefs.reduce_motion && rt.blocked_reason(id, host).is_none() {
                rt.studio.press = Some((input.now_secs, HitAction::ToggleMod(id), None));
            }
            rt.toggle_mod(id, host, input.now_secs);
            if !rt.category.matches(id, rt, host) {
                rt.keyboard_mod = mods.get(i + 1).or_else(|| i.checked_sub(1).map(|k| &mods[k])).copied();
            }
        }
        return true;
    }
    let step = ui.catalog_pitch.max(1.);
    let sections=Sections::new(&mods,cols,ui.catalog_divider/step);
    let i=current.map_or(0,|i|sections.next(i,delta,mods.len()));
    rt.search_focused = false;
    rt.keyboard_mod = Some(mods[i]);
    if let Some([_, _, _, height]) = ui.scroll_area {
        let y=sections.position(i)[1]*step;
        rt.scroll_y = rt.scroll_y.clamp((y + ui.catalog_height - height).clamp(0., y), y);
    }
    rt.invalidate();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ScaledResolution,
        overlay_state::OverlayStore,
        overlay_ui::{OverlayInput, build_overlay_full_batches, handle_overlay_input},
    };

    #[test]
    fn section_rows_and_keys_cross_partial_rows() {
        let ids=[ModId::Zoom,ModId::Freelook,ModId::Fullbright,ModId::Cps,ModId::Fps,ModId::Ping,ModId::Clock];
        let layout=Sections::new(&ids,4,0.25);
        assert_eq!(layout.position(2),[2.,0.]);
        assert_eq!(layout.position(3),[0.,1.25]);
        assert_eq!(layout.next(1,4,7),4);
        assert_eq!(layout.next(6,-4,7),2);
        let all=Sections::new(&ids[3..],4,0.25);
        assert_eq!(all.position(3),[3.,0.]);
    }

    #[test]
    fn nav_marks_separate_from_dark_blue_and_light_pastel_selections() {
        let blue = rgb_u8([43, 75, 255], 1.);
        let lilac = rgb_u8([193, 175, 255], 1.);
        for (color, surface, light) in [(blue, super::super::DARK_INK, false), (lilac, WHITE, true)] {
            let ink = luminance(accent_ink(color, light));
            let bg = luminance(mix(surface, color, 0.34));
            assert!((ink.max(bg) + 0.05) / (ink.min(bg) + 0.05) >= 4.5);
        }
    }

    #[test]
    fn footer_light_uses_the_press_location_and_respects_reduced_motion() {
        let mut rt = OverlayRuntime::default();
        let id = ModId::Crosshair;
        let action = HitAction::ToggleMod(id);
        let hit = control(10., 50., 200., 36., action.clone());
        rt.studio.press = Some((1., action.clone(), Some([35., 70.])));
        assert_eq!(footer_bloom(&rt, id, 1.1, &hit).unwrap().1, [35., 70.]);
        assert!(footer_bloom(&rt, id, 1.53, &hit).is_none());
        assert!(footer_bloom(&rt, ModId::Clock, 1.1, &hit).is_none());
        for point in [None, Some([205., 12.])] {
            rt.studio.press = Some((1., action.clone(), point));
            assert_eq!(footer_bloom(&rt, id, 1.1, &hit).unwrap().1, [110., 68.]);
        }
        rt.store.prefs.reduce_motion = true;
        assert!(footer_bloom(&rt, id, 1.1, &hit).is_none());
    }

    #[test]
    fn cursor_light_follows_both_axes_and_stays_in_its_card() {
        let mut rt = OverlayRuntime::default();
        rt.store.prefs.glass_menu = true;
        rt.open_menu();
        let mut ui = OverlayUiState::default();
        draw(&mut rt, &mut ui);
        let card = ui.hits.iter().find(|r| matches!(r.action,
            HitAction::OpenModSettings(ModId::Crosshair))).unwrap().clone();
        for (i, (u, v)) in [(0.23, 0.18), (0.65, 0.83), (0.995, 0.99)].into_iter().enumerate() {
            let x = card.x + u * card.w;
            let y = card.y + v * card.h;
            let tel = OverlayTelemetry { elapsed_secs: i as f64 + 1., ..Default::default() };
            let batches = build_overlay_full_batches(&mut rt, &mut ui, &tel,
                ScaledResolution::new(1280,720,2,false), x,y,None);
            let light = batches.batches.iter().flat_map(|(_,b)| b.vertices.chunks_exact(4))
                .find(|q| q[0].uv[0] < -38. && q.iter().all(|p| p.pos[0] >= card.x &&
                    p.pos[0] <= card.x + card.w && p.pos[1] >= card.y && p.pos[1] <= card.y + card.h))
                .expect("highlight within Crosshair");
            // Reconstruct the center from the cropped radial texture coordinates.
            for axis in 0..2 {
                let radius = (light[2].pos[axis] - light[0].pos[axis]) /
                    (light[2].uv[axis] - light[0].uv[axis]);
                let center = light[0].pos[axis] - (light[0].uv[axis] + 40.) * radius;
                assert!((center - [x,y][axis]).abs() < 1.);
            }
        }
        rt.store.prefs.reduce_motion = true;
        let f = build_overlay_full_batches(&mut rt, &mut ui, &Default::default(),
            ScaledResolution::new(1280,720,2,false), card.x + 5., card.y + 5., None);
        // Static icon glows remain visible. Moving the pointer within a
        // card with Reduce Motion must not move any highlight.
        let other=build_overlay_full_batches(&mut rt,&mut ui,&OverlayTelemetry::default(),
            ScaledResolution::new(1280,720,2,false),card.x+card.w-5.,card.y+5.,None);
        let glows=|frame:&crate::screens::ScreenDrawBatches| frame.batches.iter().flat_map(|(_,b)|b.vertices.chunks_exact(4))
            .filter(|q|q[0].uv[0]< -38. && card.contains(q[0].pos[0],q[0].pos[1])).map(|q|q[0].pos).collect::<Vec<_>>();
        assert_eq!(glows(&f),glows(&other));
    }

    fn draw(rt: &mut OverlayRuntime, ui: &mut OverlayUiState) {
        build_overlay_full_batches(
            rt,
            ui,
            &OverlayTelemetry::default(),
            ScaledResolution::new(1280, 720, 2, false),
            0.,
            0.,
            None,
        );
    }
    #[test]
    fn gallery_drag_moves_neighbours_without_toggling_and_esc_cancels() {
        let mut rt=OverlayRuntime::default();
        rt.open_menu();
        rt.store.prefs.favorites.clear();
        let mut ui=OverlayUiState::default();
        draw(&mut rt,&mut ui);
        let list=super::super::menu::ordered_mods(&rt,ModCategory::All,"","");
        let center=|id| {
            let r=ui.hits.iter().find(|r|r.action==HitAction::OpenModSettings(id)).unwrap();
            [r.x+r.w*0.5,r.y+r.h*0.5]
        };
        let start=center(list[0]);
        let end=center(list[2]);
        let original=rt.store.clone();
        let drag=|rt:&mut OverlayRuntime,p:[f32;2],press,release,cancel| {
            handle_overlay_input(rt,&ui,&OverlayInput {mouse_x:p[0],mouse_y:p[1],
                left_pressed:press,left_down:!release,left_released:release,escape_pressed:cancel,..Default::default()},"");
        };
        drag(&mut rt,start,true,false,false);
        drag(&mut rt,end,false,false,false);
        assert!(rt.studio.card_drag.as_ref().unwrap().moving);
        assert_eq!(rt.store,original);
        drag(&mut rt,end,false,false,true);
        assert!(rt.studio.card_drag.is_none());
        assert_eq!(rt.store,original);
        drag(&mut rt,start,true,false,false);
        drag(&mut rt,end,false,false,false);
        drag(&mut rt,end,false,true,false);
        let after=super::super::menu::ordered_mods(&rt,ModCategory::All,"","");
        assert_eq!(after[..3],[list[1],list[2],list[0]]);
        assert_eq!(rt.active_mod_settings,None);
        assert_eq!(rt.store.profile(),original.profile());
        let saved: OverlayStore=serde_json::from_slice(&serde_json::to_vec(&rt.store).unwrap()).unwrap();
        assert_eq!(saved.prefs.card_order,rt.store.prefs.card_order);
        drag(&mut rt,start,true,false,false);
        drag(&mut rt,start,false,true,false);
        assert_eq!(rt.active_mod_settings,Some(list[0]));
    }

    #[test]
    fn gallery_click_targets_are_stable_in_both_fonts() {
        let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
        let tel = OverlayTelemetry {
            elapsed_secs: 2.,
            ..Default::default()
        };
        for (w, h) in [(640, 480), (1280, 720), (2560, 1385), (3440, 1440)] {
            for categories in [false,true] {
                let res = ScaledResolution::new(w, h, 0, false);
                let mut reference = None;
                for pixel in [false, true] {
                    let mut rt = OverlayRuntime::default();
                    rt.open_menu();
                    rt.store.prefs.overlay_pixel_text = pixel;
                    rt.store.prefs.sidebar_categories=Some(categories);
                    let mut ui = OverlayUiState::default();
                    build_overlay_full_batches(&mut rt, &mut ui, &tel, res, 0., 0., Some(&font));
                    let [left, top, _, height] = ui.scroll_area.unwrap();
                    let filters: Vec<_> = ui
                        .hits
                        .iter()
                        .filter(|r| matches!(r.action, HitAction::SelectCategory(_)))
                        .collect();
                    assert_eq!(filters.len(), ModCategory::ALL.len());
                    assert!(filters.iter().all(|r| if categories {r.x+r.w<left} else {r.y+r.h<=top}));
                    assert!(
                        ui.hits
                            .iter()
                            .any(|r| matches!(r.action, HitAction::EnterEditor))
                    );
                    let search = ui
                        .hits
                        .iter()
                        .find(|r| matches!(r.action, HitAction::FocusSearch))
                        .unwrap();
                    assert!(search.w >= 3.5 * search.h && search.y + search.h < top);
                    let mut cards = Vec::new();
                    for r in &ui.hits {
                        if let HitAction::OpenModSettings(id) = r.action {
                            assert!(ui.hits.iter().any(|a|matches!(a.action,HitAction::ToggleMod(k) if k==id) && a.x >= r.x && a.x+a.w<=r.x+r.w+0.01));
                            assert!(r.y >= top - 0.01 && r.y + r.h <= top + height + 0.01);
                            cards.push([r.x, r.y, r.w, r.h]);
                        }
                    }
                    assert!(cards.len()>=ui.catalog_columns*2);
                    if let Some(bounds) = reference {
                        assert_eq!(cards, bounds);
                    }
                    reference = Some(cards);
                    rt.scroll_y = ui.max_scroll_y;
                    build_overlay_full_batches(&mut rt, &mut ui, &tel, res, 0., 0., Some(&font));
                    assert!(
                        ui.hits
                            .iter()
                            .any(|r| matches!(r.action, HitAction::ToggleMod(ModId::ItemCounter)))
                    );
                }
            }
        }
    }
    #[test]
    fn keyboard_and_russian_search_respect_server_restrictions() {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        let mut ui = OverlayUiState::default();
        draw(&mut rt, &mut ui);
        let key = |rt: &mut OverlayRuntime, ui: &OverlayUiState, key| {
            handle_overlay_input(
                rt,
                ui,
                &OverlayInput {
                    last_pressed_key: Some(key),
                    enter_pressed: key == "Enter",
                    ..Default::default()
                },
                "mc.hypixel.net",
            );
        };
        for _ in 0..5 {
            key(&mut rt, &ui, "ArrowDown");
        }
        assert!(rt.scroll_y > 0.);
        key(&mut rt, &ui, "Enter");
        assert_eq!(rt.active_mod_settings, Some(super::super::menu::ordered_mods(&rt,ModCategory::All,"","mc.hypixel.net")[4*ui.catalog_columns]));
        handle_overlay_input(
            &mut rt,
            &ui,
            &OverlayInput {
                escape_pressed: true,
                ..Default::default()
            },
            "",
        );
        assert!(rt.scroll_y > 0.);
        handle_overlay_input(
            &mut rt,
            &ui,
            &OverlayInput {
                ctrl_down: true,
                last_pressed_key: Some("KeyK"),
                ..Default::default()
            },
            "",
        );
        let typed = "ЯРКОСТЬ".chars().collect::<Vec<_>>();
        handle_overlay_input(
            &mut rt,
            &ui,
            &OverlayInput {
                typed_chars: &typed,
                ..Default::default()
            },
            "",
        );
        draw(&mut rt, &mut ui);
        assert!(
            ui.hits
                .iter()
                .any(|r| matches!(r.action, HitAction::ToggleMod(ModId::Fullbright)))
        );
        key(&mut rt, &ui, "ArrowDown");
        let before = rt.store.profile().get(ModId::Fullbright).enabled;
        key(&mut rt, &ui, "Space");
        assert_ne!(before, rt.store.profile().get(ModId::Fullbright).enabled);
        rt.keyboard_mod = Some(ModId::Freelook);
        rt.search_query.clear();
        let before = rt.store.profile().get(ModId::Freelook).enabled;
        key(&mut rt, &ui, "Space");
        assert_eq!(before, rt.store.profile().get(ModId::Freelook).enabled);
        assert!(rt.toast.is_some());
    }
    #[test]
    fn glass_opacity_survives_save_load() {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        let mut ui = OverlayUiState::default();
        draw(&mut rt, &mut ui);
        let click = |rt: &mut OverlayRuntime, ui: &OverlayUiState, r: &HitRegion| {
            handle_overlay_input(
                rt,
                ui,
                &OverlayInput {
                    left_pressed: true,
                    left_down: true,
                    mouse_x: r.x + r.w * 0.5,
                    mouse_y: r.y + r.h * 0.5,
                    ..Default::default()
                },
                "",
            );
        };
        assert!(
            !ui.hits
                .iter()
                .any(|h| matches!(h.action, HitAction::GlassOpacity))
        );
        rt.page = OverlayPage::Preferences;
        draw(&mut rt, &mut ui);
        click(
            &mut rt,
            &ui,
            ui.hits
                .iter()
                .find(|h| matches!(h.action, HitAction::GlassOpacity))
                .unwrap(),
        );
        assert_eq!(rt.store.prefs.glass_opacity, 63);
        handle_overlay_input(
            &mut rt,
            &ui,
            &OverlayInput {
                left_down: true,
                mouse_x: 1500.,
                ..Default::default()
            },
            "",
        );
        rt.close();
        assert!(!rt.dragging_glass);
        assert!(rt.dirty_save);
        let saved: OverlayStore =
            serde_json::from_slice(&serde_json::to_vec(&rt.store).unwrap()).unwrap();
        assert_eq!(saved.prefs.glass_opacity, 92);
    }
    #[test]
    fn violet_captions_brighten_with_the_switch_and_on_hover() {
        let card = rgb_u8([24, 26, 38], 1.);
        let violet = rgb_u8([124, 92, 255], 1.);
        let label = |level, hover| strip_palette(false, card, violet, level, hover).2;
        assert!(luminance(label(0., 0.)) < luminance(label(0., 1.)));
        assert!(luminance(label(0., 1.)) < luminance(label(1., 0.)));
        assert_eq!(label(1., 1.), WHITE);
        let rose = rgb_u8([255, 77, 141], 1.);
        assert!(luminance(strip_palette(false, card, rose, 1., 0.).2) < 0.1);
    }

    #[test]
    fn gallery_contrast_across_themes_and_during_toggles() {
        let mut min=f32::MAX;
        let mut count=0;
        for light in [false,true] {
            let card=if light {WHITE} else {rgb_u8([24,26,38],1.)};
            for r in 0..=8 {
                for g in 0..=8 {
                    for b in 0..=8 {
                        let accent=[r as f32/8.,g as f32/8.,b as f32/8.,1.];
                        for step in 0..=10 {
                            for hover in [0.,1.] {
                                let (hi,lo,ink)=strip_palette(light,card,accent,step as f32/10.,hover);
                                let text=luminance(ink);
                                for bg in [hi,lo] {
                                    let fill=luminance(bg);
                                    let contrast=(text.max(fill)+0.05)/(text.min(fill)+0.05);
                                    assert!(contrast>=4.5,"{contrast} {accent:?} {ink:?} {bg:?}");
                                    count+=1;
                                    min=min.min(contrast);
                                }
                            }
                        }
                    }
                }
            }
        }
        println!("{count} color comparisons, minimum {min:.4}");
    }
}
