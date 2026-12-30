//! Live HUD widgets. The editor uses the same layout when positioning or previewing a widget.

use super::{
    BAD, ColorPicker, DARK_INK, GOOD, HudLibrary, WARN, WHITE, draw_toast_if_active, library,
    overlay_ui_scale, resize, resolve_hud_pos, studio,
};
use super::canvas::Canvas;
use super::motion::{alpha, mix};
use crate::details::Field;
use crate::modern_font::ModernFontAtlas;
use crate::overlay_state::{
    ModConfig, ModId, OverlayMode, OverlayRuntime, OverlayTelemetry, chroma_rgba,
    rgb_u8,
};
use crate::screens::{ScreenDrawBatches, ScreenTexture};
use crate::vanilla_hud::ScaledResolution;

/// Local to one live session. A coordinate or FPS update can rebuild the HUD
/// without measuring the entire keyboard, labels and button backgrounds again.
#[derive(Debug, Default)]
pub struct GameplayHud {
    sidebar: Option<SidebarAnchor>,
    grid: Option<Box<KeyGrid>>,
    font: Option<std::sync::Weak<ModernFontAtlas>>,
}

#[derive(Debug)]
struct SidebarAnchor {
    res: ScaledResolution,
    style: crate::vanilla_hud::SidebarStyle,
    font_revision: u64,
    bounds: Option<[f32; 4]>,
}

fn sidebar_anchor(
    cache: Option<&mut GameplayHud>,
    res: ScaledResolution,
    cfg: &ModConfig,
) -> Option<[f32; 4]> {
    let style = crate::game_hud::sidebar(cfg);
    let font_revision = crate::quad::font_revision();
    if let Some(old) = cache.as_ref().and_then(|hud| hud.sidebar.as_ref())
        && old.res == res && old.style == style && old.font_revision == font_revision
    {
        return old.bounds;
    }
    let sample = super::layers::sample_sidebar(style);
    let bounds = crate::vanilla_hud::sidebar_bounds(res, &sample, style);
    if let Some(hud) = cache {
        hud.sidebar = Some(SidebarAnchor { res, style, font_revision, bounds });
    }
    bounds
}

#[derive(Debug, PartialEq)]
struct GridState {
    size: [f32; 2],
    pressed: [bool; 13],
    motion: [f32; 13],
    clicks: [usize; 2],
    unicode: bool,
    fixed: bool,
    modern: bool,
    revision: u64,
}

#[derive(Debug)]
struct KeyGrid {
    cfg: ModConfig,
    state: GridState,
    batches: ScreenDrawBatches,
    rect: (ModId, f32, f32, f32, f32),
}

impl GameplayHud {
    pub fn build(
        &mut self,
        runtime: &mut OverlayRuntime,
        tel: &OverlayTelemetry,
        res: ScaledResolution,
        font: Option<&std::sync::Arc<ModernFontAtlas>>,
    ) -> ScreenDrawBatches {
        if self.font.as_ref().map(std::sync::Weak::as_ptr) != font.map(std::sync::Arc::as_ptr) {
            self.grid = None;
            self.font = font.map(std::sync::Arc::downgrade);
        }
        draw_hud(runtime, tel, res, font.map(std::sync::Arc::as_ref), Some(self))
    }
}

fn widget_text_color(cfg: &ModConfig, elapsed_secs: f64) -> [f32; 4] {
    if cfg.style.chroma { chroma_rgba(elapsed_secs, 1.0) } else { rgb_u8(cfg.style.text_color, 1.0) }
}

/// Builds the live in-game PvP HUD widgets and custom crosshair.
///
/// Updates `runtime.hud_rects` with exact screen-pixel bounding boxes for HUD Editor dragging/snapping.
pub fn build_overlay_hud_batches(
    runtime: &mut OverlayRuntime,
    tel: &OverlayTelemetry,
    res: ScaledResolution,
    modern_font: Option<&ModernFontAtlas>,
) -> ScreenDrawBatches {
    draw_hud(runtime, tel, res, modern_font, None)
}

fn draw_hud(
    runtime: &mut OverlayRuntime,
    tel: &OverlayTelemetry,
    res: ScaledResolution,
    modern_font: Option<&ModernFontAtlas>,
    mut cache: Option<&mut GameplayHud>,
) -> ScreenDrawBatches {
    let mut grid = cache.as_deref_mut().map(|hud| &mut hud.grid);
    let screen_width_px = res.display_width.max(1) as f32;
    let screen_height_px = res.display_height.max(1) as f32;
    let dp = overlay_ui_scale(res.display_width, res.display_height);
    let editing = runtime.mode == OverlayMode::HudEditor;
    let (l_cps, r_cps) = runtime.prune_clicks(tel.elapsed_secs);
    let sample=if editing {runtime.hud_edit.scenario} else {0};
    let mock=(sample!=0).then(||super::hud_edit::telemetry(tel,sample));
    let tel=mock.as_ref().unwrap_or(tel);
    let tick=(tel.elapsed_secs*4.) as usize;
    let (l_cps,r_cps)=match sample {1=>(12+tick%5,3),2=>(1,7+tick%4),3=>(3,0),_=>(l_cps,r_cps)};
    let mut spans:super::hud_panels::Spans=[None;ModId::ALL.len()];

    let mut canvas = Canvas::new(modern_font);
    runtime.hud_rects.clear();

    // Custom Crosshair (hidden during menu/editor/F3 debug axis crosshair)
    if !runtime.is_open() && !tel.f3_debug_crosshair_active {
        let ch = runtime.store.profile().get(ModId::Crosshair);
        if ch.enabled {
            let col = if ch.style.chroma { chroma_rgba(tel.elapsed_secs, 1.0) } else { rgb_u8(ch.reticle.color, 1.0) };
            studio::reticle(&mut canvas, screen_width_px * 0.5, screen_height_px * 0.5, ch, dp, col);
        }
    }

    // All enabled HUD widgets
    let mut profile_snapshot = std::borrow::Cow::Borrowed(runtime.store.profile());
    if editing && let Some(p) = &runtime.color_picker {
        p.preview(profile_snapshot.to_mut(),runtime);
    }
    if let Some((id, x, y)) = runtime.hud_library.as_ref().and_then(HudLibrary::placement) {
        let cfg = profile_snapshot.to_mut().get_mut(id);
        cfg.enabled = true;
        if id == ModId::ToggleSprint {
            cfg.hud.show_status_text = true;
        }
        cfg.x = x;
        cfg.y = y;
        cfg.pin=runtime.hud_library.as_ref().and_then(HudLibrary::stack);
    }
    // Record the exact vertex boundaries so even a parent drawn later in
    // the frame can reposition its children without rebuilding any meshes.
    let mut ranges = Vec::new();
    // Put the large chat viewport behind small widgets so it cannot steal their clicks.
    for id in std::iter::once(ModId::ChatTweaks).chain(ModId::ALL.into_iter().filter(|&id|id!=ModId::ChatTweaks)) {
        if editing && runtime.active_mod_settings.is_some_and(|only|only!=id){continue;}
        let meta = id.meta();
        if !profile_snapshot.library.includes(id) || !meta.is_hud {
            continue;
        }
        let cfg = profile_snapshot.get(id);
        // Measure hidden widgets with the same text, stretch and fitting as the live HUD.
        let measuring = !library::visible(id, cfg);
        if (measuring && runtime.hud_library.is_none()) || runtime.blocked_reason(id, &tel.server_host).is_some() {
            continue;
        }
        if !editing && super::instruments::hidden(id,cfg,&tel.readings) {continue;}
        let mut scratch;
        let canvas = if measuring {
            scratch = Canvas::new(modern_font);
            &mut scratch
        } else {
            &mut canvas
        };
        let scale = cfg.scale.clamp(resize::MIN_SCALE, resize::MAX_SCALE) * dp;
        let batch_start = canvas.batches.batches.len().saturating_sub(1);
        let vertex_start = canvas.batches.batches.last().map_or(0, |(_, d)| d.vertices.len());
        let tc = widget_text_color(cfg, tel.elapsed_secs);
        let bg_a = if cfg.style.show_bg { (cfg.style.bg_opacity as f32 / 100.0).clamp(0.0, 0.95) } else { 0.0 };
        let bg_col = rgb_u8(cfg.style.bg_color, bg_a);
        let modern = cfg.style.modern_font && modern_font.is_some();

        // The default key grid emits ~90 quads, then CPS and FPS share its
        // text batch. Keep later, icon-separated font runs small.
        let initial_quads = if id == ModId::Keystrokes { 144 } else { 16 };
        canvas.fixed_pixel = !modern && cfg.style.fixed_pixel && crate::quad::pixel_available();
        canvas.use_hud_font(modern, initial_quads);
        canvas.backdrop_span=None;
        canvas.text_outline=cfg.style.text_outline;
        let theme=super::catalog::accent(runtime);
        let widget = Widget {
            cfg,
            id,
            tel,
            canvas,
            hud_rects: &mut runtime.hud_rects,
            screen_width_px,
            screen_height_px,
            scale,
            tc,
            bg_col,
            modern,
            editing,
        };
        match id {
            ModId::Keystrokes => widget.live_keys(
                &runtime.key_motion,
                runtime.color_picker.as_ref().is_some_and(ColorPicker::preview_key),
                l_cps,
                r_cps,
                grid.take(),
            ),
            ModId::Cps => widget.cps(l_cps, r_cps),
            ModId::Fps => widget.fps(),
            ModId::Coordinates => widget.coordinates(),
            ModId::Ping => widget.ping(),
            ModId::Clock => widget.clock(),
            ModId::ToggleSprint => widget.sprint(runtime.sprint_toggled),
            ModId::ItemCounter => widget.counter(),
            ModId::InventoryHud | ModId::PlayerPreview => widget.inventory(),
            ModId::ArmorStatus => widget.armor(),
            ModId::PotionEffects => widget.effects(),
            ModId::ReachCombo => widget.reach_combo(),
            ModId::Speed | ModId::Direction | ModId::Biome | ModId::WorldClock |
            ModId::SessionTime | ModId::HealthHud | ModId::Saturation | ModId::FrameTime => {
                if let Some(lines)=super::readouts::lines(id,cfg,tel,editing) {
                    widget.pill(&lines.main,lines.detail.as_deref(),if lines.warn {BAD}else{tc});
                }
            }
            ModId::CustomText=>{
                let text=super::layers::format(&cfg.template,tel);
                if !text.trim().is_empty(){widget.pill(&text,None,tc);}
                else if editing {widget.pill("Custom Text",None,tc);}
            }
            ModId::Picture=>{
                if let Some([x,y,w,h])=super::layers::picture(widget.canvas,&runtime.picture,cfg,scale,res,editing){
                    widget.hud_rects.push((id,x,y,w,h));
                }
            }
            ModId::ChatTweaks | ModId::TabList | ModId::ScoreboardTweaks=>{
                if editing && let Some([x,y,w,h])=super::layers::sample(widget.canvas,id,cfg,res,tel,runtime.active_mod_settings==Some(ModId::ChatTweaks) && runtime.studio.chat_open){
                    widget.hud_rects.push((id,x,y,w,h));
                }
            }
            ModId::LookBack=>{},
            ModId::NowPlaying=>{
                let media=&runtime.media;
                if cfg.val(Field::MediaVisibility)==1 && (editing || (!media.in_menu && media.visible(cfg))){
                    let sample;
                    let song=if let Some(song)=media.track.as_ref().filter(|_|!media.hidden){
                        song
                    }else {
                        sample=super::media::Track{title:"Now Playing".into(),artist:"Artist".into(),duration:180.,position:64.,..Default::default()};
                        &sample
                    };
                    let full=cfg.val(Field::MediaLayout)==1;
                    let w=if full{265.}else{209.}*scale;
                    let h=if full{72.}else{46.}*scale;
                    let (mut x,y)=resolve_hud_pos(cfg,w,h,screen_width_px,screen_height_px);
                    if cfg.x==1. { x=(x-8.*dp).max(0.).round(); }
                    widget.hud_rects.push((id,x,y,w,h));
                    studio::backdrop(widget.canvas,cfg,[x,y,w,h],scale,bg_col);
                    super::media::hud(widget.canvas,[x,y,w,h],song,cfg,theme,tc,modern);
                }
            }
            ModId::Crosshair
            | ModId::Zoom
            | ModId::Fullbright
            | ModId::Freelook
            | ModId::ItemPhysics
            | ModId::OldAnimations
            | ModId::BlockHighlight
            | ModId::DamageTint
            | ModId::HurtCam
            | ModId::GlintCustomizer
            | ModId::LowFire
            | ModId::FovChanger
            | ModId::KillEffects
            | ModId::Particles
            | ModId::TimeChanger
            | ModId::WeatherChanger
            | ModId::ConfirmDisconnect
            | ModId::ScrollableTooltips
            | ModId::Exclusive
            | ModId::SkinLayers | ModId::WavyCapes
            | ModId::GuiBlur
            | ModId::MotionBlur
            | ModId::Skybox
            | ModId::Viewmodel
            | ModId::ColorCorrection
            | ModId::Hotbar
            | ModId::CameraTweaks
            | ModId::Nametags => {}
        }
        if let Some(rect) = runtime.hud_rects.last_mut().filter(|r| r.0 == id) {
            resize::fit_widget(canvas, batch_start, vertex_start, rect, cfg, screen_width_px, screen_height_px);
            if !measuring && cfg.pin.is_some() {
                let last = canvas.batches.batches.len().saturating_sub(1);
                let end = canvas.batches.batches.last().map_or(0, |(_, d)|d.vertices.len());
                ranges.push((id,rect.1,rect.2,rect.3,batch_start,vertex_start,last,end));
            }
            if let Some(lib) = runtime.hud_library.as_mut() {
                lib.sizes[id as usize] = [rect.3, rect.4];
            }
            if measuring {
                runtime.hud_rects.pop();
            } else if id!=ModId::Keystrokes && bg_a>0.005 {
                spans[id as usize]=canvas.backdrop_span;
            }
        }
        canvas.text_outline=false;
        canvas.fixed_pixel=false;
    }
    if !ranges.is_empty() {
        // The game renders the live sidebar separately. Use its measured bounds
        // as a parent without adding a duplicate drawable or selectable widget.
        let board = ModId::ScoreboardTweaks;
        let sidebar = if editing {
            None
        } else if let Some(rect) = tel.sidebar_rect {
            Some(rect)
        } else if ranges.iter().any(|&(id, ..)| {
            profile_snapshot.get(id).pin.and_then(|pin| pin.parent) == Some(board)
        }) {
            // Keep the entire saved chain in place in singleplayer, during
            // server changes and when the scoreboard briefly has no rows.
            sidebar_anchor(cache, res, profile_snapshot.get(board))
        } else {
            None
        };
        if let Some([x,y,w,h])=sidebar {
            runtime.hud_rects.push((ModId::ScoreboardTweaks,x,y,w,h));
        }
        super::links::resolve(&mut runtime.hud_rects,&profile_snapshot,[screen_width_px,screen_height_px],dp);
        if sidebar.is_some(){runtime.hud_rects.pop();}
        for (id,x,y,old_width,first,start,last,end) in ranges {
            let Some(&(_,nx,ny,new_width,_))=runtime.hud_rects.iter().find(|r|r.0==id) else{continue};
            if (nx,ny,new_width)==(x,y,old_width) {continue}
            let ratio=if old_width>0.{new_width/old_width}else{1.};
            for batch in first..=last {
                let Some((_,draw))=canvas.batches.batches.get_mut(batch) else{continue};
                let a=if batch==first{start}else{0};
                let b=if batch==last{end}else{draw.vertices.len()};
                for v in &mut draw.vertices[a..b] {
                    v.pos[0]=nx+(v.pos[0]-x)*ratio;
                    v.pos[1]=ny+(v.pos[1]-y)*ratio;
                }
            }
        }
    }
    super::hud_panels::merge(&mut canvas,&runtime.hud_rects,&spans,&profile_snapshot,dp);

    // Toast banner while playing (e.g. "Freelook is blocked on hypixel.net")
    if !runtime.is_open() {
        draw_toast_if_active(None, &mut canvas, runtime, tel.elapsed_secs, screen_width_px, screen_height_px, dp);
    }

    canvas.finish()
}

/// Inputs for one widget. Drawing and library measurement use this same path.
struct Widget<'a, 'font> {
    cfg: &'a ModConfig,
    tel: &'a OverlayTelemetry,
    id: ModId,
    canvas: &'a mut Canvas<'font>,
    hud_rects: &'a mut Vec<(ModId, f32, f32, f32, f32)>,
    screen_width_px: f32,
    screen_height_px: f32,
    scale: f32,
    tc: [f32; 4],
    bg_col: [f32; 4],
    modern: bool,
    editing: bool,
}

impl Widget<'_, '_> {
    /// Standard one- or two-line text widgets share their measurement and styling.
    fn pill(self, line1: &str, line2: Option<&str>, tc: [f32; 4]) {
        let Self { canvas, hud_rects, id, cfg, scale, modern, bg_col, screen_width_px, screen_height_px, .. } = self;
        let px = (if modern { 14.0 } else { 15.0 }) * scale * cfg.text_scale();
        let pad_y = cfg.val(Field::Padding) as f32 * scale;
        let pad_x = 1.5 * pad_y;
        let split = cfg.val(Field::SplitColors) != 0 &&
            (id.is_readout() || matches!(id, ModId::Cps | ModId::Fps | ModId::Ping | ModId::Clock | ModId::Coordinates));
        let parts = |line: &str, second: bool| {
            let pieces = if split && (!second || id == ModId::Cps) {cfg.spans(id,line)}
                else {["",line,""]};
            let widths = pieces.map(|part|if part.is_empty(){0.}else{
                canvas.measure(if second {px*0.9} else {px}, !second, modern, part)
            });
            widths
        };
        let widths = parts(line1,false);
        let second_widths = line2.map_or([0.;3],|s|parts(s,true));
        let w1: f32 = widths.iter().sum();
        let w2: f32 = second_widths.iter().sum();
        let lh1 = if modern && let Some(mf) = canvas.modern_font { mf.line_height_px(px) } else { px };
        let lh2 = if line2.is_some() { lh1 * 0.92 + 4.0 * scale } else { 0.0 };
        let decoration = super::readouts::Decoration::for_hud(id,cfg);
        let (min_width,extra) = decoration.size(scale);
        let w = pad_x * 2.0 + w1.max(w2).max(min_width);
        let h = pad_y * 2.0 + lh1 + lh2 + extra;
        let (x, y) = resolve_hud_pos(cfg, w, h, screen_width_px, screen_height_px);
        hud_rects.push((id, x, y, w, h));
        studio::backdrop(canvas, cfg, [x, y, w, h], scale, bg_col);
        let align = cfg.val(Field::Align) as f32 * 0.5;
        let colors = [
            cfg.style.prefix_color.map_or(self.tc,|rgb|rgb_u8(rgb,tc[3])),
            tc,
            cfg.style.suffix_color.map_or(self.tc,|rgb|rgb_u8(rgb,tc[3])),
        ];
        let mut draw = |line:&str, second:bool, widths:[f32;3], mut left:f32, top:f32| {
            let pieces = if split && (!second || id == ModId::Cps) {cfg.spans(id,line)}
                else {["",line,""]};
            for ((part, width), mut color) in pieces.into_iter().zip(widths).zip(colors) {
                if part.is_empty() {continue;}
                if second { color[3] *= 0.65; }
                canvas.text(left, top, if second {px*0.9} else {px}, !second, modern,
                    part, color, cfg.style.text_shadow);
                left += width;
            }
        };
        let content=w-2.*pad_x;
        draw(line1,false,widths,x+pad_x+align*(content-w1).max(0.), y+pad_y);
        if let Some(l2) = line2 {
            draw(l2,true,second_widths,x+pad_x+align*(content-w2).max(0.), y+pad_y+lh1+4.*scale);
        }
        if extra>0. {
            decoration.paint(canvas,[x+pad_x,y+h-pad_y-extra,content,extra],self.tel,self.editing,tc,scale,modern);
        }
    }

    fn live_keys(
        self, motion: &[f32; 13], preview: bool, l: usize, r: usize,
        cache: Option<&mut Option<Box<KeyGrid>>>,
    ) {
        let Some(cache) = cache.filter(|_| !self.editing && !preview && !self.cfg.style.chroma
            && motion.iter().all(|&v| v == 0. || v == 1.)
            && self.cfg.keystrokes.caps.iter().all(|cap| !cap.label.contains('§'))
            && self.cfg.keystrokes.keys.iter().all(|key| !key.contains('§'))) else {
            return self.keystrokes(motion, preview, l, r);
        };
        let tel = self.tel;
        let mut pressed = [false; 13];
        pressed[..7].copy_from_slice(&[tel.key_w, tel.key_a, tel.key_s, tel.key_d,
            tel.key_lmb, tel.key_rmb, tel.key_space]);
        pressed[7..].copy_from_slice(&tel.extra_keys);
        let state = GridState {
            size: [self.screen_width_px, self.screen_height_px],
            pressed, motion: *motion, clicks: [l, r],
            unicode: crate::quad::force_unicode_font(), fixed: self.canvas.fixed_pixel,
            modern: self.modern, revision: crate::quad::font_revision(),
        };
        if cache.as_ref().is_none_or(|old| old.state != state || old.cfg != *self.cfg) {
            let mut canvas = Canvas::new(self.canvas.modern_font);
            canvas.fixed_pixel = self.canvas.fixed_pixel;
            canvas.text_outline = self.canvas.text_outline;
            canvas.use_hud_font(self.modern, 144);
            let mut rects = Vec::with_capacity(1);
            Widget { canvas: &mut canvas, hud_rects: &mut rects, ..self }
                .keystrokes(motion, false, l, r);
            *cache = Some(Box::new(KeyGrid {
                cfg: self.cfg.clone(), state, batches: canvas.finish(), rect: rects[0],
            }));
        }
        // Replay before fitting. The regular layout still controls widget
        // bounds, panel merging, texture changes and exact painter order.
        let key = cache.as_ref().unwrap();
        self.hud_rects.push(key.rect);
        for (tex, batch) in &key.batches.batches {
            let dst = self.canvas.current_list_mut(*tex);
            let base = dst.vertices.len() as u32;
            dst.vertices.extend_from_slice(&batch.vertices);
            dst.indices.extend(batch.indices.iter().map(|&i| i + base));
        }
    }

    fn keystrokes(self, key_motion: &[f32; 13], preview_key: bool, l_cps: usize, r_cps: usize) {
        let Self {
            canvas,
            hud_rects,
            id,
            cfg,
            tel,
            scale,
            modern,
            tc,
            bg_col,
            screen_width_px,
            screen_height_px,
            editing,
            ..
        } = self;
        let cell = cfg.val(Field::KeySize) as f32 * scale;
        let gap = cfg.val(Field::Gap) as f32 * scale;
        let extra = cfg.keystrokes.keys.len().min(6);
        let columns = cfg.val(Field::KeyColumns) as usize + 1;
        let total_w = cell * 3.0 + gap * 2.0;
        let mouse_h = if cfg.keystrokes.show_mouse { 34.0 * scale } else { 0.0 };
        let space_h = if cfg.keystrokes.show_space { 16.0 * scale } else { 0.0 };
        let mut total_h = cell * 2.0 + gap + extra.div_ceil(columns) as f32 * (cell + gap);
        if cfg.keystrokes.show_mouse {
            total_h += gap + mouse_h;
        }
        if cfg.keystrokes.show_space {
            total_h += gap + space_h;
        }
        let (x, y) = resolve_hud_pos(cfg, total_w, total_h, screen_width_px, screen_height_px);
        hud_rects.push((id, x, y, total_w, total_h));
        let press_col = rgb_u8(cfg.keystrokes.press_color, 0.92);
        let font_px = 15.0 * scale * cfg.text_scale();

        let draw_key = |c: &mut Canvas<'_>,
                        kx: f32,
                        ky: f32,
                        kw: f32,
                        kh: f32,
                        label: &str,
                        sub: Option<&str>,
                        down: bool,
                        index: usize| {
            let label = cfg.keystrokes.caption(index, label);
            let t = key_motion[index];
            let press = if down { 0.72 + 0.28 * t } else { 0.44 * t };
            let inset = t * 1.35 * scale;
            let (kx, ky, kw, kh) = (kx + inset, ky + inset, kw - inset * 2.0, kh - inset * 2.0);
            let fill = mix(bg_col, press_col, press);
            let fg = if press > 0.49 && press_col[0] * 0.3 + press_col[1] * 0.6 + press_col[2] * 0.1 > 0.54 {
                DARK_INK
            } else {
                tc
            };
            let draw_shadow = !down && cfg.style.text_shadow;
            studio::backdrop(c, cfg, [kx, ky, kw, kh], scale, fill);
            if let Some(sub_txt) = sub {
                let px = 12.5 * scale * cfg.text_scale();
                let fit = px * ((kw - 4. * scale) / c.measure(px, true, modern, label).max(1.)).min(1.);
                c.text_centered_in(
                    kx,
                    ky + 3.0 * scale,
                    kw,
                    kh * 0.52,
                    fit,
                    true,
                    modern,
                    label,
                    fg,
                    draw_shadow,
                );
                let dim_fg = [fg[0], fg[1], fg[2], fg[3] * 0.78];
                c.text_centered_in(
                    kx,
                    ky + kh * 0.50,
                    kw,
                    kh * 0.44,
                    9.5 * scale,
                    false,
                    modern,
                    sub_txt,
                    dim_fg,
                    draw_shadow,
                );
            } else if !label.is_empty() {
                let fit = font_px.min(kh * 0.78) * ((kw - 4. * scale) / c.measure(font_px, true, modern, label).max(1.)).min(1.);
                c.text_centered_in(kx, ky, kw, kh, fit, true, modern, label, fg, draw_shadow);
            } else {
                // Spacebar indicator bar
                let bar_w = kw * 0.44;
                let bar_h = (2.2 * scale).max(1.5);
                let bar_col = [fg[0], fg[1], fg[2], fg[3] * 0.85];
                c.push_solid(|d| {
                    d.push_rounded_rect(
                        kx + (kw - bar_w) * 0.5,
                        ky + (kh - bar_h) * 0.5,
                        bar_w,
                        bar_h,
                        bar_h * 0.5,
                        bar_col,
                    );
                });
            }
        };

        let preview_key = editing && preview_key;
        let top_w = if cfg.keystrokes.wide(0) {cell*1.6} else {cell};
        draw_key(canvas, x + (total_w-top_w)*0.5, y, top_w, cell, "W", None, tel.key_w || preview_key, 0);
        let row2 = y + cell + gap;
        for (i,(label,down)) in [("A",tel.key_a),("S",tel.key_s),("D",tel.key_d)].into_iter().enumerate() {
            let (left,w) = cfg.keystrokes.key_span(1,3,i+1,total_w,gap);
            draw_key(canvas,x+left,row2,w,cell,label,None,down,i+1);
        }

        let mut cur_y = row2 + cell;
        if cfg.keystrokes.show_mouse {
            cur_y += gap;
            let (_,mw) = cfg.keystrokes.key_span(4,2,4,total_w,gap);
            let (right,rw) = cfg.keystrokes.key_span(4,2,5,total_w,gap);
            let l_sub = cfg.keystrokes.show_cps.then(|| format!("{l_cps} CPS"));
            let r_sub = cfg.keystrokes.show_cps.then(|| format!("{r_cps} CPS"));
            draw_key(canvas, x, cur_y, mw, mouse_h, "LMB", l_sub.as_deref(), tel.key_lmb, 4);
            draw_key(canvas, x + right, cur_y, rw, mouse_h, "RMB", r_sub.as_deref(), tel.key_rmb, 5);
            cur_y += mouse_h;
        }
        if cfg.keystrokes.show_space {
            cur_y += gap;
            draw_key(canvas, x, cur_y, total_w, space_h, "", None, tel.key_space, 6);
        }
        for (i, key) in cfg.keystrokes.keys.iter().take(6).enumerate() {
            let label = crate::overlay_state::pretty_key_name(key);
            let first = i/columns*columns;
            let row_size = (extra-first).min(columns);
            let (left,w) = cfg.keystrokes.key_span(first+7,row_size,i+7,total_w,gap);
            draw_key(
                canvas,
                x + left,
                y + total_h - cell - (extra.div_ceil(columns) - 1 - i / columns) as f32 * (cell + gap),
                w,
                cell,
                &label,
                None,
                tel.extra_keys[i],
                i + 7,
            );
        }
    }

    fn cps(self, l_cps: usize, r_cps: usize) {
        let Self { cfg, tc, .. } = self;
        if !self.editing && cfg.val(Field::IdleHidden)!=0 && l_cps==0 && r_cps==0 {return;}
        let stacked = cfg.hud.cps_both_buttons && cfg.val(Field::Vertical) != 0;
        let values = if stacked {
            format!("L {l_cps}")
        } else if cfg.hud.cps_both_buttons {
            let divider=match cfg.val(Field::ClickDivider){1=>"/",2=>"·",_=>"|"};
            format!("{l_cps} {divider} {r_cps}")
        } else if cfg.val(Field::RightOnly)!=0 {
            r_cps.to_string()
        } else {
            l_cps.to_string()
        };
        let text = cfg.hud.format_value(ModId::Cps, &values);
        let second = stacked.then(|| cfg.hud.format_value(ModId::Cps, &format!("R {r_cps}")));
        self.pill(&text, second.as_deref(), tc);
    }

    fn fps(self) {
        let Self { cfg, tel, tc, .. } = self;
        let fps_i = tel.fps.round().max(0.0) as u32;
        let hide = cfg.val(Field::HideFast) as u32;
        if !self.editing && hide>0 && fps_i>hide {return;}
        let tc = if fps_i < cfg.val(Field::LowFps) as u32 { BAD } else { tc };
        let text = cfg.hud.format_value(ModId::Fps, &fps_i.to_string());
        let mode = cfg.val(Field::FpsStats);
        let stat = |i:usize| tel.fps_stats[i].map_or_else(|| "--".to_owned(), |v| v.to_string());
        let line = match mode {
            1 => Some(format!("Avg {}", stat(0))),
            2 => Some(format!("1% low {}", stat(1))),
            3 => Some(format!("Avg {}   1% low {}", stat(0),stat(1))),
            _ => None,
        };
        self.pill(&text, line.as_deref(), tc);
    }

    fn coordinates(self) {
        let Self { cfg, tel, tc, .. } = self;
        let (line1,line2)=super::readouts::coordinates(cfg,tel);
        self.pill(&line1, line2.as_deref(), tc);
    }

    fn ping(self) {
        let Self { cfg, tel, tc, .. } = self;
        let ping = tel.ping_ms;
        if !self.editing && ping<0 && cfg.val(Field::HideUnknown)!=0 {return;}
        let tc = if cfg.val(Field::HighPing) > 0 && ping as i32 > cfg.val(Field::HighPing) as i32 { BAD } else { tc };
        let value = if ping < 0 { "--".to_owned() } else { ping.to_string() };
        let text = cfg.hud.format_value(ModId::Ping, &value);
        self.pill(&text, None, tc);
    }

    fn clock(self) {
        let Self { cfg, tel, tc, .. } = self;
        let hour=(tel.local_hour as i16+cfg.val(Field::ClockOffset)).rem_euclid(24) as u8;
        let (h_str, suffix) = if cfg.hud.clock_24h {
            (format!("{hour:02}"), "")
        } else {
            let suf = if hour >= 12 { " PM" } else { " AM" };
            let h12 = match hour % 12 {
                0 => 12,
                v => v,
            };
            (if cfg.val(Field::ClockPad)!=0{format!("{h12:02}")}else{format!("{h12}")}, suf)
        };
        let text = if cfg.hud.clock_seconds {
            format!("{h_str}:{:02}:{:02}{suffix}", tel.local_min, tel.local_sec)
        } else {
            format!("{h_str}:{:02}{suffix}", tel.local_min)
        };
        let text = cfg.hud.format_value(ModId::Clock, &text);
        self.pill(&text, None, tc);
    }

    fn sprint(self, sprint_toggled: bool) {
        let Self { cfg, tel, tc, editing, .. } = self;
        let live_txt = if sprint_toggled {
            Some("[Sprinting (Toggled)]")
        } else if tel.sprinting_vanilla {
            Some("[Sprinting (Vanilla)]")
        } else {
            None
        };
        if cfg.hud.show_status_text || editing {
            if let Some(txt) = live_txt {
                self.pill(txt, None, tc);
            } else if editing {
                let ghost_tc = [tc[0], tc[1], tc[2], 0.45];
                self.pill("[Sprinting (Toggled)]", None, ghost_tc);
            }
        }
    }

    fn counter(self) {
        let Self {
            canvas,
            hud_rects,
            id,
            cfg,
            tel,
            scale,
            modern,
            tc,
            bg_col,
            screen_width_px,
            screen_height_px,
            editing,
            ..
        } = self;
        let vertical = cfg.mode == 1;
        let filter = |&(_, count): &(usize, &u16)| editing || cfg.val(Field::HideZero) == 0 || *count > 0;
        let items = tel.resource_counts.iter().enumerate().take(cfg.hud.counter_items.len()).filter(filter);
        let n = items.clone().count() as f32;
        if n == 0. {
            return;
        }
        let pad = cfg.val(Field::Padding) as f32 * scale * 0.5;
        let step = 46. + (cfg.text_scale() - 1.).max(0.) * 24.;
        let w = 2. * pad + step * if vertical { 1. } else { n } * scale;
        let h = 2. * pad + 20. * if vertical { n } else { 1. } * scale;
        let (x, y) = resolve_hud_pos(cfg, w, h, screen_width_px, screen_height_px);
        hud_rects.push((id, x, y, w, h));
        studio::backdrop(canvas, cfg, [x, y, w, h], scale, bg_col);
        for (j, (i, &count)) in items.enumerate() {
            let sx = x + pad + if vertical { 0. } else { j as f32 * step * scale };
            let sy = y + pad + 2. * scale + if vertical { j as f32 * 20. * scale } else { 0. };
            // Center each icon and value as a unit without moving the widget when the
            // count gains a digit. Keep enough room for five-digit resource totals.
            let value = count.to_string();
            let size = 8. * scale * cfg.text_scale();
            let icon = tel.counter_icons.get(i).filter(|item| !item.is_empty());
            let prefix = if icon.is_some() { 19. * scale } else { 0. };
            let size = size * ((step * scale - prefix - 2. * scale)
                / canvas.measure(size, false, modern, &value).max(1.)).min(1.);
            let group_w = prefix + canvas.measure(size, false, modern, &value);
            let start = sx + (step * scale - group_w) * 0.5;
            if let Some(item) = icon {
                crate::screens::draw_single_item_with_glint(
                    &mut canvas.batches,
                    (start / scale).round() as i32,
                    (sy / scale).round() as i32,
                    item,
                    scale,
                );
            }
            let color = if cfg.val(Field::LowCount) > 0 && count <= cfg.val(Field::LowCount) as u16 {
                BAD
            } else if count > 0 {
                tc
            } else {
                alpha(tc, if editing { 0.86 } else { 0.55 })
            };
            canvas.text(
                start + prefix,
                sy + 8. * scale - size / 2.,
                size,
                false,
                modern,
                &value,
                color,
                cfg.style.text_shadow,
            );
        }
    }

    fn inventory(self) {
        let Self { canvas, hud_rects, id, cfg, tel, scale, bg_col, screen_width_px, screen_height_px, .. } = self;
        let inv = id == ModId::InventoryHud;
        let pad = cfg.val(Field::Padding) as f32;
        let (w, h) = if inv {
            ((180. + 2. * pad) * scale, (60. + 2. * pad) * scale)
        } else {
            ((52. + 2. * pad) * scale, (88. + 2. * pad) * scale)
        };
        let (x, y) = resolve_hud_pos(cfg, w, h, screen_width_px, screen_height_px);
        hud_rects.push((id, x, y, w, h));
        studio::backdrop(canvas, cfg, [x, y, w, h], scale, bg_col);
        let (x, y) = (x + (pad - 3.) * scale, y + (pad - 3.) * scale);
        if inv {
            for i in 0..27 {
                let sx = x + (4 + 20 * (i % 9)) as f32 * scale;
                let sy = y + (4 + 20 * (i / 9)) as f32 * scale;
                canvas.push_solid(|d| d.push_rect(sx, sy, 18. * scale, 18. * scale, alpha(WHITE, 0.09)));
                if let Some(item) = tel.inventory.get(i) {
                    crate::screens::draw_single_item_with_glint(
                        &mut canvas.batches,
                        (sx / scale).round() as i32 + 1,
                        (sy / scale).round() as i32 + 1,
                        item,
                        scale,
                    );
                }
            }
        }
    }

    fn armor(self) {
        let Self {
            canvas,
            hud_rects,
            id,
            cfg,
            tel,
            scale,
            modern,
            tc,
            bg_col,
            screen_width_px,
            screen_height_px,
            editing,
            ..
        } = self;
        let icons = cfg.val(Field::Icons) != 0;
        let horizontal = cfg.val(Field::Vertical) != 0;
        let bars = cfg.val(Field::Bars) != 0;
        let mut rows = Vec::with_capacity(5);
        for (i, piece) in tel.armor.iter().enumerate() {
            let Some(piece) = piece else { continue };
            if !editing && cfg.val(Field::HideFullArmor)!=0 && piece.remaining==piece.max_durability{continue;}
            let icon = if icons { tel.armor_icons[i].as_ref() } else { None };
            let (name, space) = if icon.is_some() { ("", "") } else { (piece.short_name, " ") };
            let label = if cfg.hud.armor_show_percent {
                format!("{name}{space}{}%", (piece.durability_frac * 100.).round() as i32)
            } else {
                format!("{name}{space}{}/{}", piece.remaining, piece.max_durability)
            };
            rows.push((label, piece.durability_frac, icon));
        }
        if rows.is_empty() && editing {
            for (s, n) in [("HELM", 100), ("CHEST", 78), ("LEGS", 42), ("BOOTS", 18)] {
                rows.push((format!("{s} {n}%"), n as f32 / 100., None));
            }
        }
        if cfg.val(Field::ArmorReverse)!=0 {rows.reverse();}
        if cfg.val(Field::Held) != 0
            && let Some(icon) = &tel.held_icon
        {
            rows.push(("Hand".to_owned(), 1., Some(icon)));
        }
        if !rows.is_empty() {
            let px = 13. * scale * cfg.text_scale();
            let pad = cfg.val(Field::Padding) as f32 * scale;
            let step = (px + 4. * scale).max(if icons || cfg.val(Field::Held) != 0 { 20. * scale } else { 18. * scale });
            let bar = if bars { 42. * scale } else { 0. };
            let col = rows
                .iter()
                .map(|(label, _, icon)| {
                    canvas.measure(px, true, modern, label) + if icon.is_some() { 20. * scale } else { 0. }
                })
                .fold(0., f32::max)
                + bar;
            let n = rows.len() as f32;
            let w = 2. * pad + if horizontal { n * col + (n - 1.) * 7. * scale } else { col };
            let h = 2. * pad + if horizontal { step } else { step * n };
            let (x, y) = resolve_hud_pos(cfg, w, h, screen_width_px, screen_height_px);
            hud_rects.push((id, x, y, w, h));
            studio::backdrop(canvas, cfg, [x, y, w, h], scale, bg_col);
            for (i, (label, frac, icon)) in rows.into_iter().enumerate() {
                let sx = x + pad + if horizontal { i as f32 * (col + 7. * scale) } else { 0. };
                let sy = y + pad + if horizontal { 0. } else { i as f32 * step };
                let low = cfg.val(Field::Warning) > 0 && frac * 100. <= cfg.val(Field::Warning) as f32;
                let color = if low {
                    BAD
                } else if frac <= 0.45 {
                    WARN
                } else {
                    GOOD
                };
                if let Some(item) = icon {
                    crate::screens::draw_single_item_with_glint(
                        &mut canvas.batches,
                        (sx / scale).round() as i32,
                        ((sy + step / 2.) / scale - 8.).round() as i32,
                        item,
                        scale,
                    );
                }
                let tx = sx + if icon.is_some() { 20. * scale } else { 0. };
                canvas.text(
                    tx,
                    sy + (step - px) * 0.5,
                    px,
                    true,
                    modern,
                    &label,
                    if low { BAD } else { tc },
                    cfg.style.text_shadow,
                );
                if bars && label != "Hand" {
                    let (bx, by) = (sx + col - 34. * scale, sy + step / 2. - 2. * scale);
                    canvas.push_solid(|d| {
                        d.push_rect(bx, by, 34. * scale, 4. * scale, alpha(WHITE, 0.15));
                        d.push_rect(bx, by, 34. * scale * frac.clamp(0., 1.), 4. * scale, color);
                    });
                }
            }
        }
    }

    fn effects(self) {
        let Self {
            canvas,
            hud_rects,
            id,
            cfg,
            tel,
            scale,
            modern,
            tc,
            bg_col,
            screen_width_px,
            screen_height_px,
            editing,
            ..
        } = self;
        let mut rows: Vec<(String, String, [f32; 4], bool)> = Vec::new();
        let mut effects: Vec<_> = tel.potions.iter().collect();
        if cfg.val(Field::Sort) != 0 {
            effects.sort_by_key(|p| p.duration_ticks);
        }
        if cfg.val(Field::Reverse) != 0 {
            effects.reverse();
        }
        let icons = cfg.val(Field::Icons) != 0;
        let indent = if icons { 21. } else { 14. } * scale;
        effects.truncate(cfg.val(Field::EffectLimit) as usize);
        for pot in &effects {
            let secs = (pot.duration_ticks.max(0) / 20) as u32;
            let time_s = format!("{}:{:02}", secs / 60, secs % 60);
            let lvl = match pot.amplifier {
                0 => "",
                1 => " II",
                2 => " III",
                3 => " IV",
                _ => " V+",
            };
            let low = cfg.val(Field::Countdown) > 0 && secs <= cfg.val(Field::Countdown) as u32;
            let lvl = if cfg.val(Field::EffectLevel)==0 {""} else {lvl};
            rows.push((format!("{}{lvl}", pot.name), time_s, rgb_u8(pot.color_rgb, 1.0), low));
        }
        if rows.is_empty() && editing {
            rows.push(((if cfg.val(Field::EffectLevel)!=0 {"Speed II"}else{"Speed"}).to_owned(), "2:45".to_owned(), [0.49, 0.69, 0.78, 1.0], false));
            rows.push(("Regeneration".to_owned(), "0:08".to_owned(), [0.80, 0.36, 0.67, 1.0], true));
        }
        rows.truncate(cfg.val(Field::EffectLimit) as usize);
        if cfg.val(Field::EffectTime)==0 {for row in &mut rows{row.1.clear();}}
        if !rows.is_empty() {
            let px = 13.0 * scale * cfg.text_scale();
            let pad_y = cfg.val(Field::Padding) as f32 * scale;
            let pad_x = 1.5 * pad_y;
            let row_h = (19.0 * scale).max(px + 4. * scale);
            let mut max_w = 88.0 * scale;
            for (name, ts, _, _) in &rows {
                let rw = indent
                    + canvas.measure(px, true, modern, name)
                    + 12.0 * scale
                    + canvas.measure(px, false, modern, ts);
                max_w = max_w.max(rw);
            }
            let w = pad_x * 2.0 + max_w;
            let h = pad_y * 2.0 + (rows.len() as f32) * row_h;
            let (x, y) = resolve_hud_pos(cfg, w, h, screen_width_px, screen_height_px);
            hud_rects.push((id, x, y, w, h));
            studio::backdrop(canvas, cfg, [x, y, w, h], scale, bg_col);
            let pulse = 0.82 + 0.18 * ((tel.elapsed_secs * 6.0).sin() as f32);
            for (i, (name, ts, dot_c, low)) in rows.iter().enumerate() {
                let ry = y + pad_y + (i as f32) * row_h;
                let effect_id = effects.get(i).map_or(if i == 0 { 1 } else { 10 }, |p| p.id);
                if icons && let Some(idx) = crate::screens::potion_id_to_icon_index(effect_id) {
                    canvas.batches.batch_mut(ScreenTexture::GuiInventory).push_textured_rect(
                        x + pad_x,
                        ry,
                        17. * scale,
                        17. * scale,
                        crate::screens::potion_effect_icon_uv(idx),
                        WHITE,
                    );
                } else {
                    canvas
                        .push_solid(|d| d.push_circle(x + pad_x + 4.0 * scale, ry + row_h * 0.48, 3.8 * scale, *dot_c));
                }
                canvas.text(x + pad_x + indent, ry + 1.0 * scale, px, true, modern, name, tc, cfg.style.text_shadow);
                let tw = canvas.measure(px, false, modern, ts);
                let t_col = if *low { [1.0, 0.48, 0.52, pulse] } else { [tc[0], tc[1], tc[2], 0.78] };
                canvas.text(x + w - pad_x - tw, ry + 1.0 * scale, px, false, modern, ts, t_col, cfg.style.text_shadow);
            }
        }
    }

    fn reach_combo(self) {
        let Self { cfg, tel, tc, .. } = self;
        let active = tel.last_reach_age_secs < cfg.val(Field::ReachSeconds) as f32 && tel.last_reach_blocks > 0.;
        let combo = tel.combo_count >= cfg.val(Field::MinimumCombo).max(1) as u32;
        if !self.editing
            && cfg.val(Field::IdleHidden) != 0
            && !(cfg.hud.show_reach && active || cfg.hud.show_combo && combo)
        {
            return;
        }
        let n = cfg.val(Field::ReachDecimals) as usize;
        let distance = if active { tel.last_reach_blocks } else { 0. };
        let reach_txt = format!("{distance:.n$} blocks");
        let combo_txt = if combo {
            format!("{} combo", tel.combo_count)
        } else {
            "0 combo".to_owned()
        };
        let show_combo = cfg.hud.show_combo && (combo || self.editing || cfg.val(Field::MinimumCombo) == 0);
        if !cfg.hud.show_reach && !show_combo && cfg.hud.show_combo {
            return;
        }
        let (l1, l2) = match (cfg.hud.show_reach, show_combo) {
            (true, true) => (reach_txt, Some(combo_txt)),
            (true, false) => (reach_txt, None),
            (false, true) => (combo_txt, None),
            (false, false) => ("Reach".to_owned(), None),
        };
        self.pill(&l1, l2.as_deref(), tc);
    }
}
