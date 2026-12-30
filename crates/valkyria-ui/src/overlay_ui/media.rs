//! Playback presentation shared by the pause screen, the mod browser and the HUD.
use super::{
    HitAction, HitRegion, INK, INK_2, LINE, OverlayUiState, WHITE, canvas::Canvas, icons,
    motion::alpha,
};
use crate::{
    details::Field as F,
    modern_font::{ModernFontAtlas, Symbol},
    overlay_state::{KeybindSlot as K, ModConfig, ModId, OverlayRuntime, rgb_u8},
    screens::{ScreenDrawBatches, ScreenTexture},
    vanilla_hud::ScaledResolution,
};

pub const ART_KEY: u64 = u64::from_be_bytes(*b"VlkMedia");
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Previous,
    Toggle,
    Next,
    Seek(u16),
    CycleSource,
    Mask,
}
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub source: String,
    pub playing: bool,
    pub duration: f64,
    pub position: f64,
    pub art: bool,
    pub accent: [u8; 3],
    pub previous: bool,
    pub toggle: bool,
    pub next: bool,
    pub seek: bool,
    pub session: u64,
}
#[derive(Clone, Default, Debug)]
pub struct MediaState {
    pub track: Option<Track>,
    pub sources: Vec<(String, String)>,
    pub command: Option<(u64, Command)>,
    pub revision: u64,
    pub hidden: bool,
    pub unavailable: bool,
    pub paused_age: f64,
    pub in_menu: bool,
}
impl MediaState {
    pub fn visible(&self, cfg: &ModConfig) -> bool {
        !self.hidden
            && self.track.as_ref().is_some_and(|p| {
                p.playing
                    || cfg.val(F::MediaPaused) == 2
                    || (cfg.val(F::MediaPaused) == 1 && self.paused_age < 5.)
            })
    }
    pub fn queue(&mut self, cmd: Command) {
        if cmd == Command::Mask {
            self.hidden = !self.hidden;
            self.revision = self.revision.wrapping_add(1);
            return;
        }
        if let Some(t) = &self.track {
            let available = match cmd {
                Command::Previous => t.previous,
                Command::Toggle => t.toggle,
                Command::Next => t.next,
                Command::Seek(_) => t.seek && t.duration > 0.,
                _ => false,
            };
            if available {
                self.command = Some((t.session, cmd));
            }
        }
    }
}

pub(super) fn handle(rt: &mut OverlayRuntime, cmd: Command, now: f64) {
    if cmd == Command::CycleSource {
        let list = &rt.media.sources;
        let cfg = rt.store.profile_mut().get_mut(ModId::NowPlaying);
        let next = if cfg.media_pin.is_empty() {
            list.first()
        } else {
            list.iter()
                .position(|(id, _)| id == &cfg.media_pin)
                .and_then(|i| list.get(i + 1))
        };
        cfg.media_pin = next.map(|s| s.0.clone()).unwrap_or_default();
        rt.media.track = None;
        rt.media.command = None;
        rt.mark_changed(now);
    } else {
        rt.media.queue(cmd);
        rt.invalidate()
    }
}
pub(super) fn settings(
    ctx: &mut super::rows::SettingsRowCtx<'_, '_>,
    rt: &OverlayRuntime,
    cfg: &ModConfig,
    mut y: f32,
) -> f32 {
    let s = ctx.dp;
    if cfg.enabled
        && !rt.media.hidden
        && ctx.query.is_empty()
        && let Some(t) = rt.media.track.as_ref()
    {
        let scale = s.min(ctx.w / 322.);
        let bar = cfg.val(F::MediaProgress) != 0 && t.duration > 0.;
        let h = if bar { 79. } else { 57. } * scale;
        let w = 322. * scale;
        let x = ctx.x + (ctx.w - w) * 0.5;
        if y + h > ctx.y_top && y < ctx.y_bottom {
            let start_hit = ctx.ui.hits.len();
            let (start, mut skip) = ctx.canvas.vertex_mark();
            card(
                ctx.canvas,
                rt,
                t,
                [x, y, w, h],
                scale,
                [ctx.mouse_x, ctx.mouse_y],
                true,
                Some(ctx.ui),
            );
            for (_, batch) in &mut ctx.canvas.batches.batches[start..] {
                super::canvas::clip_quads_y(batch, skip / 4, ctx.y_top, ctx.y_bottom);
                skip = 0;
            }
            for hit in &mut ctx.ui.hits[start_hit..] {
                let end = (hit.y + hit.h).min(ctx.y_bottom);
                hit.y = hit.y.max(ctx.y_top);
                hit.h = (end - hit.y).max(0.);
            }
        }
        y += h + 10. * s;
    }
    y = ctx.section(y, "PLAYBACK");
    let pin = if cfg.media_pin.is_empty() {
        "Auto"
    } else {
        rt.media
            .sources
            .iter()
            .find(|p| p.0 == cfg.media_pin)
            .map_or("Offline · clear", |s| s.1.as_str())
    };
    let height = ctx.row_bg_and_label(y, "Source", !cfg.media_pin.is_empty());
    if height > 0. {
        let w = (ctx.w * 0.52).min(244. * s);
        let x = ctx.x + ctx.w - w;
        let top = y + (height - 30. * s) * 0.5;
        let caption = if !cfg.enabled {
            "Enable to detect".to_string()
        } else if rt.media.unavailable {
            "Unavailable".to_string()
        } else if cfg.media_pin.is_empty() && rt.media.sources.is_empty() {
            "No active source".to_string()
        } else {
            if cfg.media_pin.is_empty() && let Some(track)=rt.media.track.as_ref() {
                format!("Auto · {}",track.source)
            } else {
                pin.to_owned()
            }
        };
        let px = 13. * s;
        let font =
            px * ((w - 12. * s) / ctx.canvas.measure(px, true, true, &caption).max(1.)).min(1.);
        ctx.canvas.panel(
            [x, top, w, 30. * s],
            7. * s,
            s,
            alpha(ctx.accent, 0.12),
            LINE,
        );
        ctx.canvas
            .text_centered_in(x, top, w, 30. * s, font, true, true, &caption, INK, false);
        let lo = top.max(ctx.y_top);
        let hi = (top + 30. * s).min(ctx.y_bottom);
        if hi > lo && (cfg.enabled || !cfg.media_pin.is_empty()) {
            ctx.ui.hits.push(HitRegion::new([x, lo, w, hi - lo], HitAction::Media(Command::CycleSource)));
        }
        y += height;
    }
    if cfg.media_pin.is_empty() {
        y = ctx.choice(
            y,
            cfg,
            F::MediaSource,
            "Auto selection",
            &["Music first", "System", "Browser"],
        );
    }
    y = ctx.choice(
        y,
        cfg,
        F::MediaVisibility,
        "Visibility",
        &["Menus only", "HUD + menus"],
    );
    y = ctx.choice(
        y,
        cfg,
        F::MediaPaused,
        "When paused",
        &["Hide", "5 seconds", "Show"],
    );
    y = ctx.section(y, "PLAYER");
    y = ctx.choice(y, cfg, F::MediaLayout, "HUD layout", &["Compact", "Full"]);
    y = ctx.choice(y, cfg, F::MediaCover, "Cover art", &["Off", "On"]);
    y = ctx.choice(y, cfg, F::MediaAccent, "Accent source", &["Theme", "Album"]);
    y = ctx.choice(y, cfg, F::MediaProgress, "Progress bar", &["Off", "On"]);
    y = ctx.choice(
        y,
        cfg,
        F::MediaPrivacy,
        "Mask title and cover",
        &["Off", "On"],
    );
    y = ctx.section(y, "SHORTCUTS");
    if rt.media.hidden {
        let h = ctx.row_bg_and_label(y, "Player hidden", false);
        if h > 0. {
            let x = ctx.x + ctx.w - 120. * s;
            ctx.canvas.text_centered_in(
                x,
                y,
                120. * s,
                h,
                14. * s,
                true,
                true,
                "Show player",
                ctx.accent,
                false,
            );
            let lo = y.max(ctx.y_top);
            let hi = (y + h).min(ctx.y_bottom);
            if hi > lo {
                ctx.ui.hits.push(HitRegion::new([x, lo, 120. * s, hi - lo], HitAction::Media(Command::Mask)))
            }
            y += h;
        }
    }
    for k in [K::MediaPause, K::MediaPrev, K::MediaNext, K::MediaHide] {
        y = super::keybinds::action_row(ctx, rt, y, k);
    }
    y
}
fn accent(cfg: &ModConfig, t: &Track, theme: [f32; 4]) -> [f32; 4] {
    if cfg.val(F::MediaAccent) != 0 && cfg.val(F::MediaPrivacy) == 0 && t.art {
        super::widgets::detail_ink(rgb_u8(t.accent, 1.))
    } else {
        super::widgets::detail_ink(theme)
    }
}
fn label(
    c: &mut Canvas<'_>,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    size: f32,
    bold: bool,
    ink: [f32; 4],
    modern: bool,
) {
    let mut end = text.len();
    let ellipsis = "...";
    let budget = w - c.measure(size, bold, modern, ellipsis);
    if c.measure(size, bold, modern, text) > w {
        while end > 0 && c.measure(size, bold, modern, &text[..end]) > budget {
            end = text[..end].char_indices().next_back().unwrap().0;
        }
    }
    c.text(x, y, size, bold, modern, &text[..end], ink, false);
    if end < text.len() {
        let width = c.measure(size, bold, modern, &text[..end]);
        c.text(x + width, y, size, bold, modern, ellipsis, ink, false);
    }
}
fn cover(
    c: &mut Canvas<'_>,
    [x, y]: [f32; 2],
    side: f32,
    t: &Track,
    cfg: &ModConfig,
    tone: [f32; 4],
) {
    if t.art && cfg.val(F::MediaCover) != 0 && cfg.val(F::MediaPrivacy) == 0 {
        c.current_list_mut(ScreenTexture::DynamicUiIcon(ART_KEY))
            .push_textured_rect(x, y, side, side, [0., 0., 1., 1.], WHITE);
    } else {
        c.push_solid(|d| d.push_rounded_rect(x, y, side, side, side * 0.22, alpha(tone, 0.16)));
        if c.modern_font.is_some() {
            icons::symbol(
                c,
                Symbol::NowPlaying,
                x + side * 0.5,
                y + side * 0.5,
                side * 0.59,
                tone,
            );
        } else {
            c.push_solid(|d| {
                for (i, h) in [0.26, 0.44, 0.61, 0.33].into_iter().enumerate() {
                    d.push_rect(
                        x + (0.22 + 0.16 * i as f32) * side,
                        y + side * (1. - h) * 0.5,
                        side * 0.08,
                        side * h,
                        tone,
                    )
                }
            })
        }
    }
}
fn texts<'a>(cfg: &ModConfig, t: &'a Track) -> (&'a str, &'a str) {
    if cfg.val(F::MediaPrivacy) != 0 {
        return ("Now Playing", if t.playing { "Playing" } else { "Paused" });
    }
    (
        &t.title,
        if t.artist.is_empty() {
            &t.source
        } else {
            &t.artist
        },
    )
}
fn progress(c: &mut Canvas<'_>, x: f32, y: f32, w: f32, s: f32, t: &Track, accent: [f32; 4]) {
    if t.duration <= 0. {
        return;
    }
    let amount = (t.position / t.duration).clamp(0., 1.) as f32;
    let edge=if c.light{super::DARK_INK}else{WHITE};
    c.push_solid(|d| {
        d.push_rounded_rect(x, y, w, 3. * s, 1.5 * s, alpha(edge, 0.21));
        if amount * w >= s {
            d.push_rounded_rect(x, y, w * amount, 3. * s, 1.5 * s, accent)
        }
    })
}
pub(super) fn hud(
    c: &mut Canvas<'_>,
    rect: [f32; 4],
    t: &Track,
    cfg: &ModConfig,
    theme: [f32; 4],
    text: [f32; 4],
    modern: bool,
) {
    let [x, y, w, h] = rect;
    let s = h / if cfg.val(F::MediaLayout) == 0 {
        46.
    } else {
        72.
    };
    let tone = accent(cfg, t, theme);
    let full = cfg.val(F::MediaLayout) != 0;
    let side = if full { 44. } else { 30. } * s;
    cover(c, [x + 8. * s, y + 8. * s], side, t, cfg, tone);
    let tx = x + side + 16. * s;
    let (title, artist) = texts(cfg, t);
    let available = w - (tx - x) - 9. * s;
    label(
        c,
        title,
        tx,
        y + if full { 9. } else { 5. } * s,
        available,
        14. * s,
        true,
        text,
        modern,
    );
    label(
        c,
        artist,
        tx,
        y + if full { 29. } else { 22. } * s,
        available,
        11.5 * s,
        false,
        alpha(text, 0.78),
        modern,
    );
    if cfg.val(F::MediaProgress) != 0 {
        progress(c, tx, y + h - 6. * s, available, s, t, tone)
    }
}

fn transport(
    c: &mut Canvas<'_>,
    cmd: Command,
    playing: bool,
    [x, y]: [f32; 2],
    s: f32,
    ink: [f32; 4],
) {
    if c.modern_font.is_some() {
        use crate::modern_font::{PlaybackMark, PINNED_MODERN_FONT_ATLAS_KEY};
        let mark = match cmd {
            Command::Toggle if playing => PlaybackMark::Pause,
            Command::Toggle => PlaybackMark::Play,
            _ => PlaybackMark::Skip,
        };
        let (size, uv) = mark.uv(18. * s, cmd == Command::Previous);
        c.current_list_mut(ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY))
            .push_textured_rect((x-size*0.5).round(), (y-size*0.5).round(), size, size, uv, ink);
        return;
    }
    c.push_solid(|d| {
        if cmd == Command::Toggle && playing {
            for dir in [-1., 1.] {
                d.push_rounded_rect(
                    x + dir * 3.4 * s - 1.6 * s,
                    y - 6. * s,
                    3.2 * s,
                    12. * s,
                    0.7 * s,
                    ink,
                )
            }
            return;
        }
        let sign = if cmd == Command::Previous { -1. } else { 1. };
        let r = if cmd == Command::Toggle { 6.5 } else { 5. };
        for j in 0..10 {
            let h = r * s * (1. - j as f32 * 0.1);
            d.push_rect(x + (j as f32 - 5.) * s * sign, y - h, 1.16 * s, h * 2., ink);
        }
        if cmd != Command::Toggle {
            d.push_rect(x + sign * 6. * s - s, y - 5.8 * s, 2. * s, 11.6 * s, ink)
        }
    })
}
fn buttons([x, y, w, h]: [f32; 4], s: f32, t: &Track) -> [(Command, bool, f32, f32); 3] {
    let cx = x + w - 55. * s;
    let cy = y + h * 0.5;
    [
        (Command::Previous, t.previous, cx - 34. * s, cy),
        (Command::Toggle, t.toggle, cx, cy),
        (Command::Next, t.next, cx + 34. * s, cy),
    ]
}
fn clock(n: f64) -> String {
    let n = n.max(0.) as u32;
    format!("{}:{:02}", n / 60, n % 60)
}
fn card(
    c: &mut Canvas<'_>,
    rt: &OverlayRuntime,
    t: &Track,
    [x, y, w, h]: [f32; 4],
    s: f32,
    mouse: [f32; 2],
    full: bool,
    mut ui: Option<&mut OverlayUiState>,
) {
    let cfg = rt.store.profile().get(ModId::NowPlaying);
    let a = accent(cfg, t, super::catalog::accent(rt));
    let saved = c.light;
    c.light=rt.store.prefs.light_menu();
    let theme=super::native::Theme::new(rt);
    let edge=if c.light{super::DARK_INK}else{WHITE};
    let text_ink=c.foreground(WHITE);
    if !full && c.glass {
        let pointer = (!rt.store.prefs.reduce_motion).then_some(mouse);
        super::frost::control_glass(c, [x,y,w,h], s, pointer, 0., a, false);
    } else {
        c.panel([x,y,w,h], 11.*s, s, alpha(theme.card,0.96), alpha(edge,0.14));
    }
    let top = if full { y + 9. * s } else { y + 5. * s };
    let side = if full { 40. } else { 30. } * s;
    if !full && t.playing && !rt.store.prefs.reduce_motion &&
        !(t.art && cfg.val(F::MediaCover) != 0 && cfg.val(F::MediaPrivacy) == 0) {
        // Playback indicator only. No audio capture or spectrum analysis.
        let phase = ui.as_mut().map_or(0., |ui| {
            let time = ui.motion.clock();
            // Idle gallery frames can still be reused between indicator updates.
            ui.playback_refresh = Some(time + 1. / 24.);
            time as f32
        });
        let tone = super::catalog::accent_ink(a,c.light);
        c.push_solid(|d| {
            d.push_rounded_rect(x+7.*s,top,side,side,8.*s,alpha(a,0.13));
            for (i, peak) in [7.,13.,17.,12.,8.].into_iter().enumerate() {
                let wave = (phase*(5.2+i as f32*0.55)+i as f32*1.7).sin();
                let height = (4.+peak*(0.56+0.38*wave))*s;
                d.push_rounded_rect(x+(13.+4.*i as f32)*s, top+(side-height)*0.5,
                    2.*s, height, s, tone);
            }
        });
    } else {
        cover(c, [x + 7. * s, top], side, t, cfg, a);
    }
    let (title, artist) = texts(cfg, t);
    let left = x + 15. * s + side;
    let width = w - (left - x) - 108. * s;
    let modern = c.modern_font.is_some();
    label(
        c,
        title,
        left,
        top + 0.5 * s,
        width,
        13.5 * s,
        true,
        INK,
        modern,
    );
    label(
        c,
        artist,
        left,
        top + 16.5 * s,
        width,
        11.5 * s,
        false,
        INK_2,
        modern,
    );
    let bar_h = if full { 57. * s } else { 40. * s };
    for (i, (cmd, enabled, cx, cy)) in buttons([x, y, w, bar_h], s, t).into_iter().enumerate() {
        let mut hit = HitRegion::new([cx - 15. * s, cy - 15. * s, 30. * s, 30. * s], HitAction::Media(cmd));
        let over = enabled && hit.contains(mouse[0], mouse[1]);
        let is_play = cmd == Command::Toggle;
        let hover = ui.as_mut().map_or(over as u8 as f32, |ui| ui.motion.playback_hover(i, over));
        let press = ui.as_ref().map_or(0., |ui| ui.motion.press(&hit.action));
        let ink = if !enabled {
            alpha(text_ink, 0.46)
        } else if is_play {
            super::catalog::on_fill(a)
        } else {
            super::motion::mix(text_ink,super::catalog::accent_ink(a,c.light),hover)
        };
        if is_play || (enabled && hover > 0.001) {
            let fill = if is_play && enabled { a } else {
                alpha(edge, if is_play {0.09} else {0.11*hover})
            };
            let radius = (13.+1.8*hover-1.6*press)*s;
            c.push_solid(|d| d.push_circle(cx,cy,radius,fill));
        }
        transport(c, cmd, t.playing, [cx, cy], s, ink);
        if !enabled {
            hit.action = HitAction::ModalConsume;
        }
        if let Some(ref mut ui) = ui {
            ui.hits.push(hit)
        }
    }
    if full && cfg.val(F::MediaProgress) != 0 && t.duration > 0. {
        let elapsed = clock(t.position);
        let length = clock(t.duration);
        c.text_centered_in(
            x + 4. * s,
            y + 54. * s,
            44. * s,
            16. * s,
            11. * s,
            false,
            modern,
            &elapsed,
            INK_2,
            false,
        );
        c.text_centered_in(
            x + w - 48. * s,
            y + 54. * s,
            44. * s,
            16. * s,
            11. * s,
            false,
            modern,
            &length,
            INK_2,
            false,
        );
        let left = x + 50. * s;
        let width = w - 100. * s;
        progress(c, left, y + 61. * s, width, s, t, a);
        if t.seek {
            if let Some(ui) = ui {
                ui.hits.push(HitRegion::new(
                    [left, y + 54. * s, width, 17. * s],
                    HitAction::MediaSeek(left, width),
                ));
            }
            let k = ((t.position / t.duration) as f32).clamp(0., 1.);
            c.push_solid(|d| d.push_circle(left + k * width, y + 62.5 * s, 4. * s, a));
        }
    }
    c.light = saved;
}

pub(super) fn menu(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    rt: &OverlayRuntime,
    [right, mid, space]: [f32; 3],
    s: f32,
    mouse: [f32; 2],
) {
    if !rt.is_mod_active(ModId::NowPlaying, "") || rt.media.hidden {
        return;
    }
    let Some(t) = rt.media.track.as_ref() else {
        return;
    };
    let w = space.min(322. * s);
    if w < 218. * s {
        return;
    }
    card(
        c,
        rt,
        t,
        [right - w, mid - 20. * s, w, 40. * s],
        s,
        mouse,
        false,
        Some(ui),
    )
}
fn pause_rect(res: ScaledResolution, bar: bool) -> ([f32; 4], f32) {
    let w = res.display_width as f32;
    let h = res.display_height as f32;
    let gui = res.scale_factor as f32;
    let dy = if bar { 79. } else { 57. };
    let scale = (w / 1070.)
        .clamp(0.65, 1.58)
        .min((w - 16.) / 322.)
        .min(((h * 0.5 - 58. * gui) - 12.) / dy)
        .max(0.28);
    let width = 322. * scale;
    let height = dy * scale;
    (
        [
            w - width - 9. * scale,
            h - height - 9. * scale,
            width,
            height,
        ],
        scale,
    )
}
pub fn pause(
    rt: &OverlayRuntime,
    res: ScaledResolution,
    mouse: [f32; 2],
    font: Option<&ModernFontAtlas>,
) -> Option<ScreenDrawBatches> {
    if !rt.is_mod_active(ModId::NowPlaying, "") || rt.media.hidden {
        return None;
    }
    let t = rt.media.track.as_ref()?;
    let (rect, s) = pause_rect(
        res,
        rt.store
            .profile()
            .get(ModId::NowPlaying)
            .val(F::MediaProgress)
            != 0
            && t.duration > 0.,
    );
    let mut c = Canvas::overlay(font, &rt.store.prefs);
    card(&mut c, rt, t, rect, s, mouse, true, None);
    Some(c.finish())
}
pub fn pause_click(rt: &mut OverlayRuntime, res: ScaledResolution, [mx, my]: [f32; 2]) -> bool {
    if !rt.is_mod_active(ModId::NowPlaying, "") || rt.media.hidden {
        return false;
    }
    let Some(t) = rt.media.track.as_ref() else {
        return false;
    };
    let bar = rt
        .store
        .profile()
        .get(ModId::NowPlaying)
        .val(F::MediaProgress)
        != 0
        && t.duration > 0.;
    let ([x, y, w, h], s) = pause_rect(res, bar);
    if !(x..x + w).contains(&mx) || !(y..y + h).contains(&my) {
        return false;
    }
    let mut cmd = None;
    for (act, enabled, cx, cy) in buttons([x, y, w, 57. * s], s, t) {
        if enabled && (mx - cx).abs() < 15. * s && (my - cy).abs() < 15. * s {
            cmd = Some(act)
        }
    }
    if bar && t.seek && (my - y - 62. * s).abs() < 9. * s {
        let f = (mx - x - 50. * s) / (w - 100. * s);
        if (0. ..=1.).contains(&f) {
            cmd = Some(Command::Seek((f * 1000.).round() as u16))
        }
    }
    if let Some(act) = cmd {
        rt.media.queue(act)
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_follow_capabilities_and_screen_scale() {
        let mut rt = OverlayRuntime::default();
        rt.store.profile_mut().get_mut(ModId::NowPlaying).enabled = true;
        rt.media.track = Some(Track {
            session: 7,
            playing: true,
            toggle: true,
            seek: true,
            duration: 150.,
            ..Default::default()
        });
        for (width, height) in [(640, 480), (1280, 720), (1920, 1080), (3440, 1440)] {
            let res = ScaledResolution::new(width, height, 0, false);
            let ([x, y, w, h], s) = pause_rect(res, true);
            assert!(x >= 0. && y >= 0. && x + w <= width as f32 && y + h <= height as f32);
            assert!(pause_click(&mut rt, res, [x + w - 55. * s, y + 28.5 * s]));
            assert_eq!(rt.media.command.take(), Some((7, Command::Toggle)));
            assert!(pause_click(&mut rt, res, [x + w - 21. * s, y + 28.5 * s]));
            assert!(rt.media.command.is_none());
            assert!(pause_click(&mut rt, res, [x + w * 0.5, y + 62. * s]));
            assert_eq!(rt.media.command.take(), Some((7, Command::Seek(500))));
            assert!(!pause_click(&mut rt, res, [x - 1., y]));
        }
    }
    #[test]
    fn paused_visibility_and_privacy() {
        let mut rt = OverlayRuntime::default();
        let cfg = rt.store.profile_mut().get_mut(ModId::NowPlaying);
        rt.media.track = Some(Track {
            title: "Private".into(),
            artist: "Test".into(),
            ..Default::default()
        });
        assert!(rt.media.visible(cfg));
        rt.media.paused_age = 5.;
        assert!(!rt.media.visible(cfg));
        cfg.set(F::MediaPaused, 2);
        cfg.set(F::MediaPrivacy, 1);
        assert!(rt.media.visible(cfg));
        assert_eq!(
            texts(cfg, rt.media.track.as_ref().unwrap()),
            ("Now Playing", "Paused")
        );
        rt.media.queue(Command::Mask);
        assert!(!rt.media.visible(cfg));
    }
}
