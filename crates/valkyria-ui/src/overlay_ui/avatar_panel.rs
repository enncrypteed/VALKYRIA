//! Camera and playback controls for the cosmetic previews. No persistent
//! settings are touched by dragging, comparing, or changing the test pose.
use super::{
    HitAction, HitRegion, INK, INK_2, OverlayInput, OverlayUiState, StudioAction, WHITE,
    detail::{self, Part},
    motion::{alpha, mix},
    rows::SettingsRowCtx,
};
use crate::{
    overlay_state::config::{ParticleStyle,Finisher},
    overlay_state::{ModId, OverlayMode, OverlayPage, OverlayRuntime, OverlayTelemetry},
    screens::ScreenTexture,
};

pub const AVATAR_PREVIEW_KEY: u64 = u64::from_be_bytes(*b"valkTry3");

pub fn has_avatar_preview(id: ModId) -> bool {
    matches!(id, ModId::WavyCapes | ModId::SkinLayers | ModId::Particles | ModId::KillEffects)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AvatarAction {
    Orbit,
    Reset,
    Jump,
    Head,
    Pause,
    Speed(usize),
    Compare(bool),
    Hit,
    Burst(usize),
    Scrub,
    Slow,
    Animal(bool),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AvatarInfo {
    pub available: bool,
    pub sample_skin: bool,
    pub sample_cape: bool,
    pub missing_cape: bool,
    pub flat_skin: bool,
    pub foot_y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AvatarRequest {
    pub outfit: Option<super::wardrobe::Outfit>,
    pub fitting_tiles: Option<super::wardrobe::FittingTiles>,
    pub equipped_cape: Option<super::wardrobe::Item>,
    pub id: ModId,
    pub time: f64,
    pub jump_start: Option<f64>,
    pub speed: usize,
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub head: bool,
    pub custom: bool,
    pub strength: f32,
    pub account_only: bool,
    pub cape_motion: [f32; 3],
    pub layer_depth: f32,
    pub impact: Option<(usize, ParticleStyle)>,
    pub finisher: Option<Finisher>,
    pub animal: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Viewer {
    id: Option<ModId>,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    head: bool,
    drag: Option<[f32; 2]>,
    paused: bool,
    speed: usize,
    custom: bool,
    enabled: bool,
    strength: u8,
    cape_motion: [f32; 3],
    reduced: bool,
    last: f64,
    clock: f64,
    jump: Option<f64>,
    burst: usize,
    particles: Option<ParticleStyle>,
    finisher: Option<Finisher>,
    animals_enabled: bool,
    animal: bool,
    clickable: bool,
    single_hit: bool,
    pub(super) effect_tab: u8,
    seeking: bool,
    slow: bool,
}
impl Viewer {
    fn reset_camera(&mut self) {
        (self.yaw, self.pitch) = match self.id {
            Some(ModId::KillEffects) => (0., 0.),
            Some(ModId::WavyCapes) => (147., 7.),
            Some(ModId::BlockHighlight) => (38., 29.),
            _ => (-23., 7.),
        };
        self.zoom = 1.;
        self.head = false;
        self.drag = None;
    }
    pub(super) fn camera(&self) -> [f32; 3] {
        [self.yaw, self.pitch, self.zoom]
    }
    pub(super) fn act(&mut self, a: AvatarAction) {
        match a {
            AvatarAction::Reset => self.reset_camera(),
            AvatarAction::Slow => self.slow = !self.slow,
            AvatarAction::Scrub => {},
            AvatarAction::Animal(animal) => {
                self.animal = animal && self.animals_enabled;
                self.clock = if self.paused {
                    self.finisher.map_or(0.,|f|f.seconds()*0.43)
                } else {0.};
            }
            AvatarAction::Pause => {
                self.paused = !self.paused;
                self.single_hit = false;
            }
            AvatarAction::Hit => {
                self.clock = 0.;
                self.single_hit = self.reduced && self.id == Some(ModId::Particles);
                self.paused = false;
            }
            AvatarAction::Burst(i) => {
                self.burst = i.min(4);
                self.clock = if self.paused { 0.32 } else { 0. };
            }
            AvatarAction::Speed(i) => {
                self.speed = i.min(2);
                self.paused = false;
            }
            AvatarAction::Head => {
                self.head = !self.head;
                self.zoom = 1.;
            }
            AvatarAction::Jump => {
                self.jump = Some(self.clock);
                self.paused = false;
            }
            AvatarAction::Compare(custom) => self.custom = custom,
            AvatarAction::Orbit => {}
        }
    }
}

pub fn avatar_request(rt: &mut OverlayRuntime, now: f64) -> Option<AvatarRequest> {
    if let Some(preview) = rt.defaults_preview.as_deref_mut() {
        return avatar_request(preview, now);
    }
    if rt.mode == OverlayMode::Menu && rt.page == OverlayPage::Wardrobe {
        rt.studio.viewer.id = None;
        let reduced=rt.store.prefs.reduce_motion;
        let mut req=rt.wardrobe.request(now,reduced);
        let cape=rt.store.profile().get(ModId::WavyCapes);
        req.custom=!reduced && cape.enabled && rt.library().includes(ModId::WavyCapes);
        req.cape_motion=cape.effects.cape_motion();
        req.strength=if req.custom {cape.effects.strength.min(100) as f32/100.}else{0.};
        let layers=rt.store.profile().get(ModId::SkinLayers);
        req.layer_depth=if layers.enabled && rt.library().includes(ModId::SkinLayers) {layers.effects.strength.min(100) as f32*0.01} else {0.};
        return Some(req);
    }
    let library_player=rt.mode==OverlayMode::HudEditor && rt.hud_library.as_ref().is_some_and(|lib|lib.shows_player(rt));
    let gallery_player=rt.gallery_player && super::catalog::active(rt);
    let id = if library_player || gallery_player {Some(ModId::SkinLayers)}else{rt.active_mod_settings.or_else(||super::native::inline_avatar(rt)).filter(|&id| {
        (has_avatar_preview(id) || id == ModId::BlockHighlight)
            && rt.mode == OverlayMode::Menu
            && rt.page == OverlayPage::Mods
    })};
    let s = &mut rt.studio.viewer;
    let Some(id) = id else {
        s.id = None;
        s.drag = None;
        return None;
    };
    let p = rt.store.profile();
    let cfg = p.get(id);
    let reduced = rt.store.prefs.reduce_motion;
    if s.id != Some(id) || now < s.last {
        *s = Viewer {
            id: Some(id),
            paused: reduced,
            speed: usize::from(id == ModId::WavyCapes),
            last: now,
            custom: id!=ModId::WavyCapes || cfg.enabled,
            enabled: cfg.enabled,
            strength: cfg.effects.strength,
            cape_motion: cfg.effects.cape_motion(),
            reduced,
            ..Default::default()
        };
        s.reset_camera();
    }
    if s.reduced != reduced {
        s.paused = reduced;
        s.reduced = reduced;
    }
    if s.enabled != cfg.enabled {
        s.enabled = cfg.enabled;
        s.custom = cfg.enabled;
    }
    if s.strength != cfg.effects.strength || s.cape_motion != cfg.effects.cape_motion() {
        s.cape_motion = cfg.effects.cape_motion();
        s.custom = id!=ModId::WavyCapes || cfg.enabled;
        s.strength = cfg.effects.strength;
    }
    if !s.paused {
        s.clock += (now - s.last).clamp(0., 0.15) * if s.slow {0.35} else {1.};
        if s.single_hit && s.clock >= 0.32 {
            s.paused = true;
            s.single_hit = false;
            s.clock = 0.32;
        }
    }
    s.last = now;
    if id == ModId::Particles {
        let draft = rt
            .color_picker
            .as_ref()
            .and_then(|picker| picker.preview_config(id, cfg));
        let style = draft.as_ref().unwrap_or(cfg).particle_style();
        if s.particles != Some(style) {
            if let Some(old) = s.particles {
                if let Some(index) = (0..4).find(|&i| old.rates[i] != style.rates[i]) {
                    s.burst = index + 1;
                }
                s.custom = true;
            }
            // Show the impact immediately on entry and while tuning a slider.
            s.clock = 0.32;
            s.particles = Some(style);
        }
    }
    if id == ModId::KillEffects {
        let draft=rt.color_picker.as_ref().and_then(|picker|picker.preview_config(id,cfg));
        let next=draft.as_ref().unwrap_or(cfg).finisher();
        if s.finisher.map(|v|v.kind)!=Some(next.kind) {
            s.clock = if s.paused { next.seconds()*0.43 } else {0.};
        } else if let Some(old)=s.finisher && old.duration_ms!=next.duration_ms {
            s.clock = ((s.clock % (old.seconds()+0.30))/old.seconds()).min(1.)*next.seconds();
        }
        s.finisher=Some(next);
        let animals=cfg.val(crate::details::Field::KillAnimals)!=0;
        if s.animals_enabled != animals {
            s.animals_enabled=animals;
            s.act(AvatarAction::Animal(animals));
        }
    }
    if id == ModId::BlockHighlight {
        return None;
    }
    let layers = p.get(ModId::SkinLayers);
    Some(AvatarRequest {
        outfit: None,
        fitting_tiles: None,
        equipped_cape: if id==ModId::WavyCapes {rt.wardrobe.equipped()[1]} else {None},
        id,
        time: if gallery_player {0.}else{s.clock},
        jump_start: s.jump,
        speed: s.speed,
        yaw: s.yaw,
        pitch: s.pitch,
        zoom: s.zoom,
        head: s.head,
        custom: s.custom,
        strength: cfg.effects.strength.min(100) as f32 * 0.01,
        account_only: p.get(ModId::WavyCapes).mode == 1,
        cape_motion: s.cape_motion,
        finisher:s.finisher,
        animal:s.animal,
        impact: s.particles.map(|style| {
            (
                s.burst,
                if s.custom {
                    style
                } else {
                    ParticleStyle::VANILLA
                },
            )
        }),
        layer_depth: if layers.enabled {
            layers.effects.strength.min(100) as f32 * 0.01
        } else {
            0.
        },
    })
}

pub(super) fn input(rt: &mut OverlayRuntime, ui: &OverlayUiState, i: &OverlayInput<'_>) -> bool {
    let selected=rt.active_mod_settings.or_else(||super::native::inline_avatar(rt));
    if !selected.is_some_and(|id| has_avatar_preview(id) || id == ModId::BlockHighlight)
        || rt.capturing_keybind.is_some()
        || rt.dragging_slider.is_some()
        || rt.color_picker.is_some()
        || rt.mode != OverlayMode::Menu
    {
        rt.studio.viewer.drag = None;
        return false;
    }
    if selected==Some(ModId::KillEffects) {
        let v=&mut rt.studio.viewer;
        if !i.left_down && !i.left_pressed {v.seeking=false;}
        if let Some(track)=ui.hits.iter().find(|h|h.action==HitAction::Studio(StudioAction::Avatar(AvatarAction::Scrub)))
            && (v.seeking || (i.left_pressed && track.contains(i.mouse_x,i.mouse_y)))
            && let Some(fx)=v.finisher {
            v.paused=true;
            v.seeking=true;
            v.drag=None;
            v.clock=fx.seconds()*((i.mouse_x-track.x)/track.w.max(1.)).clamp(0.,0.999) as f64;
            rt.invalidate();
            return true;
        }
    }
    let Some(area) = ui.hits.iter().rev().find(|r| {
        matches!(
            r.action,
            HitAction::Studio(StudioAction::Avatar(AvatarAction::Orbit))
        )
    }) else {
        return false;
    };
    let s = &mut rt.studio.viewer;
    let at = [i.mouse_x, i.mouse_y];
    if i.escape_pressed {
        s.drag = None;
        return false;
    }
    if let Some([x, y]) = s.drag {
        let moved = (at[0] - x).hypot(at[1] - y);
        if i.left_released || !i.left_down {
            if s.clickable && moved <= 3. && area.contains(at[0], at[1]) {
                s.act(AvatarAction::Hit);
            }
            s.drag = None;
            s.clickable = false;
        } else {
            if s.clickable && moved <= 3. {
                return true;
            }
            s.clickable = false;
            let k = 220. / area.h.max(1.);
            s.yaw = (s.yaw + (at[0] - x) * k).rem_euclid(360.);
            s.pitch = (s.pitch + (at[1] - y) * k * 0.55).clamp(-46., 54.);
            s.drag = Some(at);
        }
    } else if area.contains(at[0], at[1]) {
        if i.right_pressed {
            s.reset_camera();
        } else if i.left_pressed {
            s.drag = Some(at);
            s.clickable = matches!(s.id,Some(ModId::Particles | ModId::KillEffects));
        } else if i.scroll_delta != 0 && !i.ctrl_down {
            s.zoom = (s.zoom * 1.14_f32.powi(i.scroll_delta.clamp(-6, 6))).clamp(0.65, 2.4);
        } else {
            return false;
        }
    } else {
        return false;
    }
    if s.id == Some(ModId::BlockHighlight) {
        s.pitch = s.pitch.clamp(6., 70.);
        s.zoom = s.zoom.clamp(0.65, 1.10);
    }
    rt.option_focus = false;
    rt.invalidate();
    true
}

/// A solid, theme-tinted studio shared by the model and object viewers.
pub(super) fn studio_background(
    canvas: &mut super::canvas::Canvas<'_>,
    [left, y, width, height]: [f32; 4],
    dp: f32,
    accent: [f32; 4],
    hover: f32,
    shadow: bool,
) {
    let light = canvas.light;
    let cx = left + width * 0.5;
    let background = if light {
        [0.74, 0.78, 0.86, 1.]
    } else {
        [0.07, 0.075, 0.12, 1.]
    };
    canvas.push_solid(|d| {
        let first = d.vertices.len();
        d.push_rounded_rect(left, y, width, height, 14. * dp, background);
        for v in &mut d.vertices[first..] {
            let f = ((v.pos[1] - y) / height).clamp(0., 1.);
            v.color = mix(background, accent, 0.10 + 0.12 * f);
        }
        let base = y + height * 0.904;
        d.push_radial_fade(
            cx - width * 0.39,
            y + height * 0.10,
            width * 0.78,
            height * 0.78,
            alpha(accent, 0.20),
        );
        if shadow {
            d.push_radial_fade(
                cx - width * 0.31,
                base - height * 0.055,
                width * 0.62,
                height * 0.11,
                [0.012, 0.015, 0.04, 0.58],
            );
        }
        d.push_rounded_border(
            left,
            y,
            width,
            height,
            14. * dp,
            false,
            alpha(mix(INK, accent, hover), 0.14 + 0.44 * hover),
        );
    });
}

pub(super) fn panel(ctx: &mut SettingsRowCtx<'_, '_>, rt: &OverlayRuntime, tel: &OverlayTelemetry) {
    let width=(ctx.w*0.42).min(396.*ctx.dp);
    let left=ctx.x+ctx.w-width;
    ctx.w=left-ctx.x-20.*ctx.dp;
    viewer_panel(ctx.canvas,ctx.ui,rt,tel,ctx.id,[left,ctx.y_top,width,ctx.y_bottom],
        [ctx.mouse_x,ctx.mouse_y],ctx.dp,ctx.accent);
}

struct Preview<'a,'b>{
    canvas:&'a mut super::canvas::Canvas<'b>,
    ui:&'a mut OverlayUiState,
    dp:f32,
    accent:[f32;4],
    id:ModId,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn viewer_panel(canvas:&mut super::canvas::Canvas<'_>,ui:&mut OverlayUiState,
    rt:&OverlayRuntime,tel:&OverlayTelemetry,id:ModId,
    [left,top,width,bottom]:[f32;4],mouse:[f32;2],dp:f32,accent:[f32;4]) {
    use AvatarAction::*;
    let ctx=&mut Preview {canvas,ui,dp,accent,id};
    let viewer=&rt.studio.viewer;
    let cape=id==ModId::WavyCapes;
    let info=tel.avatar;
    let y = top + 38. * dp;
    let height = (width * 0.84)
        .min(bottom - y - if viewer.animals_enabled { 178. * dp } else if cape || id==ModId::SkinLayers { 118.*dp } else { 143. * dp })
        .max(64. * dp);

    let action = |a| HitAction::Studio(StudioAction::Avatar(a));
    detail::command(
        ctx.canvas,
        ctx.ui,
        [left + width - 111. * dp, top + 5. * dp, 111. * dp, 28. * dp],
        mouse,
        dp,
        Some(super::icons::IconKind::Reset),
        "Reset view",
        action(Reset),
        accent,
        false,
        Part::Tool(30),
    );
    let hit = HitRegion::new([left, y, width, height], action(Orbit));
    let over = hit.contains(mouse[0], mouse[1]);
    let hover = ctx
        .ui
        .motion
        .over(Part::Tool(31), over || viewer.drag.is_some());
    ctx.ui.hits.push(hit);
    let cx = left + width * 0.5;
    studio_background(
        ctx.canvas,
        [left, y, width, height],
        dp,
        accent,
        hover,
        !viewer.head && viewer.zoom <= 1.05,
    );
    if info.available {
        let side = height - 6. * dp;
        ctx.canvas
            .current_list_mut(ScreenTexture::DynamicUiIcon(AVATAR_PREVIEW_KEY))
            .push_textured_rect(
                cx - side * 0.5,
                y + 3. * dp,
                side,
                side,
                [0., 0., 1., 1.],
                WHITE,
            );
    } else {
        ctx.canvas.text_centered_in(
            left,
            y,
            width,
            height,
            15. * dp,
            true,
            true,
            "Loading model…",
            INK_2,
            false,
        );
    }
    if ctx.id == ModId::KillEffects && let Some(fx)=viewer.finisher {
        let row=y+height+9.*dp;
        let progress=((viewer.clock%(fx.seconds()+0.30))/fx.seconds()).min(1.) as f32;
        let ink=if ctx.canvas.light { super::DARK_INK } else { WHITE };
        let duration=format!("{:.2} s",fx.seconds());
        let tw=ctx.canvas.measure(13.*dp,true,true,&duration);
        let title=super::effect_list::name(fx.kind);
        let start=left+2.*dp;
        let label_w=ctx.canvas.text(start,row+4.*dp,14.*dp,true,true,title,INK,false);
        let tx=start+label_w+12.*dp;
        let end=left+width-tw-14.*dp;
        ctx.canvas.text(end+12.*dp,row+4.*dp,13.*dp,true,true,&duration,INK_2,false);
        let span=(end-tx).max(5.*dp);
        ctx.canvas.push_solid(|d| {
            d.push_rounded_rect(tx,row+9.*dp,span,4.*dp,2.*dp,alpha(ink,0.17));
            d.push_rounded_rect(tx,row+9.*dp,span*progress,4.*dp,2.*dp,accent);
            d.push_circle(tx+progress*span,row+11.*dp,5.*dp,accent);
        });
        ctx.ui.hits.push(HitRegion{x:tx,y:row,w:span,h:22.*dp,action:action(Scrub)});
        let row=row+29.*dp;
        let bw=(width-12.*dp)/3.;
        for (i,(a,label)) in [(Pause, if viewer.paused {"Play"} else {"Pause"}), (Slow,"Slow"), (Hit,"Replay")].into_iter().enumerate() {
            let rect=[left+(bw+6.*dp)*i as f32,row,bw,32.*dp];
            detail::plate(ctx.canvas,rect,dp,accent,0.,i==1 && viewer.slow);
            detail::command(ctx.canvas,ctx.ui,rect,mouse,dp,(i==2).then_some(super::icons::IconKind::Reset),
                label,action(a),accent,i==2 || (i==1 && viewer.slow),Part::Tool(44+i));
        }
        let note=if viewer.animals_enabled {
            detail::segments(ctx.canvas,ctx.ui,[left,row+40.*dp,width,32.*dp],mouse,dp,163,
                &["Player","Pig"],usize::from(viewer.animal),accent,
                |i|action(Animal(i==1)));
            "Animals · Death within 3s of your hit"
        } else if rt.store.profile().get(ctx.id).val(crate::details::Field::KillTrigger)==0 {
            "Requires server kill credit"
        } else {
            "Also counts deaths within 3s of your hit"
        };
        let offset=if viewer.animals_enabled {78.} else {38.};
        ctx.canvas.text_centered_in(left,row+offset*dp,width,23.*dp,12.5*dp,false,true,note,INK_2,false);
        return;
    }
    let hint = if viewer.drag.is_some() {
        "Release to stop"
    } else if ctx.id == ModId::Particles {
        "Click to hit  ·  Drag to rotate  ·  Scroll to zoom"
    } else {
        "Drag to rotate  ·  Scroll to zoom"
    };
    ctx.canvas.text_centered_in(
        left,
        y + height + 3. * dp,
        width,
        26. * dp,
        12.5 * dp,
        false,
        true,
        hint,
        INK_2,
        false,
    );
    let row = y + height + 33. * dp;
    if ctx.id == ModId::Particles {
        particle_controls(ctx, viewer, [left, row, width], mouse);
        return;
    }
    let controls = |i| action(Speed(i));
    let gait_width = width - 84. * dp;
    detail::segments(
        ctx.canvas,
        ctx.ui,
        [left, row, gait_width, 32. * dp],
        mouse,
        dp,
        150,
        &["Idle", "Walk", "Sprint"],
        viewer.speed,
        accent,
        controls,
    );
    let button = [left + gait_width + 6. * dp, row, 78. * dp, 32. * dp];
    detail::plate(ctx.canvas, button, dp, accent, 0., viewer.paused);
    detail::command(
        ctx.canvas,
        ctx.ui,
        button,
        mouse,
        dp,
        None,
        if viewer.paused { "Play" } else { "Pause" },
        action(Pause),
        accent,
        false,
        Part::Tool(32),
    );
    let row = row + 40. * dp;
    let label = if cape { "Wavy Capes" } else { "3D Layers" };
    detail::segments(
        ctx.canvas,
        ctx.ui,
        [left, row, gait_width, 32. * dp],
        mouse,
        dp,
        151,
        &["Vanilla", label],
        viewer.custom as usize,
        accent,
        |i| action(Compare(i == 1)),
    );
    let button = [left + gait_width + 6. * dp, row, 78. * dp, 32. * dp];
    detail::plate(ctx.canvas, button, dp, accent, 0., viewer.head);
    detail::command(
        ctx.canvas,
        ctx.ui,
        button,
        mouse,
        dp,
        None,
        if cape {
            "Jump"
        } else if viewer.head {
            "Body"
        } else {
            "Head"
        },
        action(if cape { Jump } else { Head }),
        accent,
        false,
        Part::Tool(33),
    );
}

fn particle_controls(
    ctx: &mut Preview<'_, '_>,
    viewer: &Viewer,
    [x, y, w]: [f32; 3],
    mouse: [f32; 2],
) {
    use AvatarAction::*;
    let dp = ctx.dp;
    let accent = ctx.accent;
    let action = |a| HitAction::Studio(StudioAction::Avatar(a));
    detail::segments(
        ctx.canvas,
        ctx.ui,
        [x, y, w, 32. * dp],
        mouse,
        dp,
        152,
        &["Both", "Crit", "Magic", "Potion", "Debris"],
        viewer.burst,
        accent,
        |i| action(Burst(i)),
    );
    let y = y + 40. * dp;
    let button = (w * 0.194).min(76. * dp);
    let span = w - 2. * button - 12. * dp;
    detail::segments(
        ctx.canvas,
        ctx.ui,
        [x, y, span, 32. * dp],
        mouse,
        dp,
        153,
        &["Vanilla", "Custom"],
        viewer.custom as usize,
        accent,
        |i| action(Compare(i == 1)),
    );
    for (i, (a, label)) in [
        (Pause, if viewer.paused { "Play" } else { "Pause" }),
        (Hit, "Hit"),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = [
            x + span + 6. * dp + (button + 6. * dp) * i as f32,
            y,
            button,
            32. * dp,
        ];
        detail::plate(
            ctx.canvas,
            rect,
            dp,
            accent,
            if i == 1 { 0.55 } else { 0. },
            false,
        );
        detail::command(
            ctx.canvas,
            ctx.ui,
            rect,
            mouse,
            dp,
            (i == 1).then_some(super::icons::IconKind::Sword),
            label,
            action(a),
            accent,
            i == 1,
            Part::Tool(40 + i),
        );
    }
    if viewer.custom
        && let Some(s) = viewer.particles
    {
        let empty = if viewer.burst == 0 {
            s.rates[..2] == [0, 0]
        } else {
            s.rates[viewer.burst - 1] == 0
        };
        let note = if s.density == 0 {
            "Particle density is zero"
        } else if empty {
            "Selected effect is at 0%"
        } else {
            ""
        };
        if !note.is_empty() {
            ctx.canvas.text_centered_in(
                x,
                y + 37. * dp,
                w,
                22. * dp,
                12.5 * dp,
                false,
                true,
                note,
                INK_2,
                false,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        modern_font::ModernFontAtlas,
        overlay_ui::{build_overlay_full_batches, handle_overlay_input},
        vanilla_hud::ScaledResolution,
    };
    #[test]
    fn animal_toggle_saves_and_switches_only_the_preview_subject() {
        use crate::details::Field;
        use crate::overlay_state::OverlayStore;
        let font = ModernFontAtlas::try_load_bundled().unwrap();
        for (w, h) in [(640,480), (1280,720), (1920,1080)] {
            let mut rt = OverlayRuntime::default();
            let id = ModId::KillEffects;
            rt.open_menu();
            rt.store.prefs.reduce_motion=true;
            rt.active_mod_settings=Some(id);
            let mut ui=OverlayUiState::default();
            let draw=|rt: &mut OverlayRuntime,ui:&mut OverlayUiState| {
                build_overlay_full_batches(rt,ui,&OverlayTelemetry {elapsed_secs:2.,..Default::default()},
                    ScaledResolution::new(w,h,0,false),-1.,-1.,Some(&font));
                avatar_request(rt,2.).unwrap()
            };
            let click=|rt:&mut OverlayRuntime,ui:&OverlayUiState,act| {
                let b=ui.hits.iter().find(|r|r.action==HitAction::Studio(act)).unwrap();
                assert!(b.x>=0. && b.y>=0. && b.x+b.w<=w as f32 && b.y+b.h<=h as f32);
                handle_overlay_input(rt,ui,&OverlayInput{mouse_x:b.x+b.w*0.5,mouse_y:b.y+b.h*0.5,
                    left_pressed:true,now_secs:2.,..Default::default()},"");
            };
            let toggle=StudioAction::Toggle(Field::KillAnimals);
            assert!(!draw(&mut rt,&mut ui).animal);
            click(&mut rt,&ui,StudioAction::EffectTab(2));
            draw(&mut rt,&mut ui);
            click(&mut rt,&ui,toggle);
            assert!(draw(&mut rt,&mut ui).animal);
            let saved=rt.store.clone();
            for choice in [false,true] {
                click(&mut rt,&ui,StudioAction::Avatar(AvatarAction::Animal(choice)));
                assert_eq!(draw(&mut rt,&mut ui).animal,choice);
                assert_eq!(rt.store,saved);
            }
            let copy:OverlayStore=serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
            assert_eq!(copy.profile().get(id).val(Field::KillAnimals),1);
            click(&mut rt,&ui,toggle);
            assert!(!draw(&mut rt,&mut ui).animal);
            assert!(!rt.store.profile().get(id).enabled);
        }
    }

    #[test]
    fn particle_controls_are_local_and_inside_the_panel() {
        use AvatarAction::*;
        let font = ModernFontAtlas::try_load_bundled().unwrap();
        for (w, h) in [
            (640, 480),
            (854, 480),
            (1280, 720),
            (1920, 1080),
            (3440, 1440),
        ] {
            let mut rt = OverlayRuntime::default();
            rt.open_menu();
            rt.active_mod_settings = Some(ModId::Particles);
            let before = rt.store.clone();
            let mut ui = OverlayUiState::default();
            let tel = OverlayTelemetry {
                elapsed_secs: 2.,
                ..Default::default()
            };
            let out = build_overlay_full_batches(
                &mut rt,
                &mut ui,
                &tel,
                ScaledResolution::new(w, h, 0, false),
                -1.,
                -1.,
                Some(&font),
            );
            assert!(out.batches.iter().all(|(tex,_)| !matches!(*tex,ScreenTexture::DynamicUiIcon(super::super::ROOM_KEY | super::super::WEATHER_RAIN | super::super::WEATHER_SNOW))));
            let [x, y, width, height] = ui.scroll_area.unwrap();
            let area = |a| {
                ui.hits
                    .iter()
                    .find(|r| r.action == HitAction::Studio(StudioAction::Avatar(a)))
                    .unwrap()
            };
            for a in [
                Orbit,
                Reset,
                Burst(0),
                Burst(1),
                Burst(2),
                Burst(3),
                Burst(4),
                Pause,
                Compare(false),
                Compare(true),
                Hit,
            ] {
                let b = area(a);
                assert!(
                    b.x >= x
                        && b.x + b.w <= x + width + 0.1
                        && b.y >= y
                        && b.y + b.h <= y + height + 0.1,
                    "{w} {a:?}"
                );
            }
            let click = |r: &mut OverlayRuntime, a| {
                let b = area(a);
                let mut i = OverlayInput {
                    mouse_x: b.x + b.w * 0.5,
                    mouse_y: b.y + b.h * 0.5,
                    now_secs: 2.,
                    left_pressed: true,
                    left_down: true,
                    ..Default::default()
                };
                handle_overlay_input(r, &ui, &i, "");
                i.left_pressed = false;
                i.left_down = false;
                i.left_released = true;
                handle_overlay_input(r, &ui, &i, "");
            };
            click(&mut rt, Burst(2));
            click(&mut rt, Compare(false));
            assert_eq!(
                avatar_request(&mut rt, 2.).unwrap().impact,
                Some((2, ParticleStyle::VANILLA))
            );
            click(&mut rt, Pause);
            let paused = avatar_request(&mut rt, 2.4).unwrap();
            assert_eq!(paused, avatar_request(&mut rt, 2.8).unwrap());
            click(&mut rt, Orbit);
            assert_eq!(avatar_request(&mut rt, 2.8).unwrap().time, 0.);
            let area = area(Orbit);
            let mut i = OverlayInput {
                mouse_x: area.x + 20.,
                mouse_y: area.y + 15.,
                left_pressed: true,
                left_down: true,
                ..Default::default()
            };
            let a = avatar_request(&mut rt, 2.9).unwrap();
            assert!(input(&mut rt, &ui, &i));
            i.left_pressed = false;
            i.mouse_x += 20.;
            assert!(input(&mut rt, &ui, &i));
            i.left_down = false;
            i.left_released = true;
            assert!(input(&mut rt, &ui, &i));
            let b = avatar_request(&mut rt, 2.9).unwrap();
            assert_ne!(a.yaw, b.yaw);
            assert_eq!(a.time, b.time);
            assert_eq!(rt.store, before);
        }
    }

    #[test]
    fn particle_preview_tracks_sliders_and_freezes_for_reduced_motion() {
        use crate::details::Field;
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        rt.active_mod_settings = Some(ModId::Particles);
        rt.store.prefs.reduce_motion = true;
        let req = avatar_request(&mut rt, 1.).unwrap();
        assert_eq!(req, avatar_request(&mut rt, 2.).unwrap());
        for (i, key) in [Field::Crit, Field::Magic, Field::Potions, Field::Debris]
            .into_iter()
            .enumerate()
        {
            rt.studio.viewer.act(AvatarAction::Compare(false));
            rt.store
                .profile_mut()
                .get_mut(ModId::Particles)
                .set(key, 35);
            let (kind, style) = avatar_request(&mut rt, 3.).unwrap().impact.unwrap();
            assert_eq!(kind, i + 1);
            assert_eq!(style.rates[i], 35);
        }
        rt.studio.viewer.act(AvatarAction::Hit);
        for n in 0..10 {
            avatar_request(&mut rt, 3. + n as f64 / 10.);
        }
        assert!(rt.studio.viewer.paused);
        assert_eq!(avatar_request(&mut rt, 5.).unwrap().time, 0.32);
        rt.active_mod_settings = Some(ModId::WavyCapes);
        assert_eq!(avatar_request(&mut rt, 6.).unwrap().impact, None);
    }

    #[test]
    fn orbit_zoom_pause_and_comparison_stay_local() {
        let font = ModernFontAtlas::try_load_bundled().unwrap();
        for id in [ModId::WavyCapes, ModId::SkinLayers, ModId::BlockHighlight] {
            for (w, h) in [
                (854, 480),
                (1280, 720),
                (1440, 840),
                (1920, 1080),
                (3840, 2160),
            ] {
                let mut rt = OverlayRuntime::default();
                rt.open_menu();
                rt.active_mod_settings = Some(id);
                let before = rt.store.clone();
                let mut ui = OverlayUiState::default();
                let t = OverlayTelemetry {
                    elapsed_secs: 2.,
                    ..Default::default()
                };
                build_overlay_full_batches(
                    &mut rt,
                    &mut ui,
                    &t,
                    ScaledResolution::new(w, h, 0, false),
                    -2.,
                    -2.,
                    Some(&font),
                );
                let [x, y, width, height] = ui.scroll_area.unwrap();
                let button = |a| {
                    ui.hits.iter().find(|r|matches!(r.action,HitAction::Studio(StudioAction::Avatar(k)) if k==a)).unwrap()
                };
                for r in ui
                    .hits
                    .iter()
                    .filter(|r| matches!(r.action, HitAction::Studio(StudioAction::Avatar(_))))
                {
                    assert!(
                        r.x >= x
                            && r.x + r.w <= x + width + 0.1
                            && r.y >= y
                            && r.y + r.h <= y + height + 0.1
                    );
                }
                let area = button(AvatarAction::Orbit);
                let start = rt.studio.viewer.camera();
                let mut inp = OverlayInput {
                    mouse_x: area.x + area.w * 0.5,
                    mouse_y: area.y + area.h * 0.5,
                    left_pressed: true,
                    left_down: true,
                    ..Default::default()
                };
                handle_overlay_input(&mut rt, &ui, &inp, "");
                inp.left_pressed = false;
                inp.mouse_x += area.w * 0.23;
                inp.mouse_y += area.h * 0.08;
                handle_overlay_input(&mut rt, &ui, &inp, "");
                assert_ne!(rt.studio.viewer.yaw, start[0]);
                inp.left_down = false;
                inp.left_released = true;
                handle_overlay_input(&mut rt, &ui, &inp, "");
                inp.left_released = false;
                inp.scroll_delta = 1;
                handle_overlay_input(&mut rt, &ui, &inp, "");
                assert!(rt.studio.viewer.zoom > 1.);
                assert_eq!(rt.scroll_y, 0.);
                inp.scroll_delta = 0;
                inp.right_pressed = true;
                handle_overlay_input(&mut rt, &ui, &inp, "");
                assert_eq!(rt.studio.viewer.camera(), start);
                if has_avatar_preview(id) {
                    for a in [
                        AvatarAction::Speed(2),
                        AvatarAction::Compare(false),
                        AvatarAction::Pause,
                    ] {
                        let b = button(a);
                        let click = OverlayInput {
                            mouse_x: b.x + b.w * 0.5,
                            mouse_y: b.y + b.h * 0.5,
                            left_pressed: true,
                            ..Default::default()
                        };
                        handle_overlay_input(&mut rt, &ui, &click, "");
                    }
                    let frozen = avatar_request(&mut rt, 2.1).unwrap();
                    assert_eq!(frozen.speed, 2);
                    assert!(!frozen.custom);
                    assert_eq!(frozen.time, avatar_request(&mut rt, 3.).unwrap().time);
                }
                assert_eq!(rt.store, before);
                assert!(!rt.dirty_save);
            }
        }
    }

    #[test]
    fn cape_preview_respects_off_on_reopen_and_after_adjusting_strength(){
        let mut rt=OverlayRuntime::default();
        rt.open_menu();
        let id=ModId::WavyCapes;
        rt.active_mod_settings=Some(id);
        rt.store.profile_mut().get_mut(id).enabled=true;
        assert!(avatar_request(&mut rt,0.).unwrap().custom);
        rt.store.profile_mut().get_mut(id).enabled=false;
        assert!(!avatar_request(&mut rt,0.1).unwrap().custom);
        rt.active_mod_settings=None;
        avatar_request(&mut rt,0.2);
        rt.active_mod_settings=Some(id);
        assert!(!avatar_request(&mut rt,0.3).unwrap().custom);
        rt.store.profile_mut().get_mut(id).effects.strength=95;
        assert!(!avatar_request(&mut rt,0.4).unwrap().custom);
        rt.page=OverlayPage::Wardrobe;
        assert_eq!(avatar_request(&mut rt,0.5).unwrap().strength,0.);
    }

    #[test]
    fn reduced_motion_starts_paused_and_changing_mod_reframes() {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        rt.store.prefs.reduce_motion = true;
        rt.active_mod_settings = Some(ModId::WavyCapes);
        let a = avatar_request(&mut rt, 1.).unwrap();
        assert_eq!(a.time, avatar_request(&mut rt, 2.).unwrap().time);
        rt.studio.viewer.act(AvatarAction::Jump);
        let jump = avatar_request(&mut rt, 2.1).unwrap();
        assert!(jump.time > a.time && jump.jump_start.is_some());
        rt.active_mod_settings = Some(ModId::SkinLayers);
        let b = avatar_request(&mut rt, 3.).unwrap();
        assert_ne!(a.yaw, b.yaw);
        assert_eq!(b.jump_start, None);
    }
}
