//! The editor uses the same scoreboard, player list and chat draw routines as gameplay.
use super::{INK, WHITE, canvas::Canvas};
use crate::{
    details::Field as F,
    game_hud,
    overlay_state::{ModConfig, ModId, OverlayTelemetry},
    screens::{ScreenDrawBatches, ScreenTexture},
    tab_and_overlays::{TabListState, TabPlayerEntry, TabPlayerHead, build_styled_tab},
    vanilla_hud::{self as hud, ScaledResolution},
};

pub const PICTURE_KEY: u64 = u64::from_be_bytes(*b"VlkPic01");
#[derive(Default, Debug, Clone)]
pub struct PictureState {
    pub import: bool,
    pub loaded: String,
    pub dimensions: [u32; 2],
    pub error: bool,
}

pub(super) fn compact(id: ModId) -> bool {
    matches!(
        id,
        ModId::ChatTweaks | ModId::TabList | ModId::ScoreboardTweaks | ModId::Picture
    )
}

pub(super) fn format(template: &str, t: &OverlayTelemetry) -> String {
    let ping = if t.ping_ms < 0 {
        "--".into()
    } else {
        t.ping_ms.to_string()
    };
    let pos = [t.pos_x, t.pos_y, t.pos_z].map(|n| (n.floor() as i32).to_string());
    let mut line=template
        .chars()
        .filter(|c| !c.is_control() && *c != '§')
        .take(120)
        .collect::<String>()
        .replace("{fps}", &format!("{:.0}", t.fps.max(0.)))
        .replace("{ping}", &ping)
        .replace("{time}", &format!("{:02}:{:02}", t.local_hour, t.local_min))
        .replace("{xyz}", &pos.join(" / "))
        .replace("{x}", &pos[0])
        .replace("{y}", &pos[1])
        .replace("{z}", &pos[2]);
    // Do not sample or format a metric that the template does not use.
    let r=&t.readings;
    if line.contains("{speed}") {line=line.replace("{speed}",&format!("{:.1}",r.horizontal));}
    if line.contains("{facing}") {line=line.replace("{facing}",super::readouts::heading(t.yaw_deg,true,true));}
    if line.contains("{biome}") {line=line.replace("{biome}",super::readouts::biome(r));}
    if line.contains("{world}") {line=line.replace("{world}",&super::readouts::time(r.time,0));}
    if line.contains("{health}") {line=line.replace("{health}",&format!("{:.1}",r.health));}
    if line.contains("{food}") {line=line.replace("{food}",&r.food.to_string());}
    if line.contains("{session}") {line=line.replace("{session}",&super::readouts::duration(t.elapsed_secs as u64,false,true));}
    if line.contains("{frame}") {line=line.replace("{frame}",&format!("{:.1}",r.frame_ms));}
    line
}

pub(super) fn picture(
    canvas: &mut Canvas<'_>,
    state: &PictureState,
    cfg: &ModConfig,
    scale: f32,
    res: ScaledResolution,
    editing: bool,
) -> Option<[f32; 4]> {
    let loaded =
        state.loaded == cfg.picture_id && !state.loaded.is_empty() && state.dimensions[0] > 0;
    if !loaded && !editing {
        return None;
    }
    let mut w = cfg.val(F::PictureWidth) as f32 * scale;
    let mut h = if loaded {
        w * state.dimensions[1] as f32 / state.dimensions[0] as f32
    } else {
        w * 0.52
    };
    let (sw, sh) = (res.display_width as f32, res.display_height as f32);
    let fit = (sw / w).min(sh / h).min(1.);
    w *= fit;
    h *= fit;
    let (x, y) = super::resolve_hud_pos(cfg, w, h, sw, sh);
    if loaded {
        canvas
            .current_list_mut(ScreenTexture::DynamicUiIcon(PICTURE_KEY))
            .push_textured_rect(
                x,
                y,
                w,
                h,
                [0., 0., 1., 1.],
                super::motion::alpha(WHITE, cfg.val(F::PictureAlpha) as f32 * 0.01),
            );
    } else {
        canvas.panel(
            [x, y, w, h],
            6. * scale,
            scale,
            [0.09, 0.09, 0.14, 0.95],
            super::LINE,
        );
        let caption = if state.error {
            "Relink image"
        } else {
            "Import image"
        };
        let size = (13. * scale).min(w / 9.);
        canvas.text_centered_in(
            x,
            y,
            w,
            h,
            size,
            true,
            canvas.modern_font.is_some(),
            caption,
            INK,
            false,
        );
    }
    Some([x, y, w, h])
}

/// The editor draws this sample. Gameplay may use its measurements for
/// linked widgets while the server is not providing a sidebar.
pub(super) fn sample_sidebar(style: hud::SidebarStyle) -> hud::ScoreboardData {
    let mut sb = hud::ScoreboardData {
        title: "§e§lBED WARS".into(),
        lines: [
            "§7Lobby  L2",
            "",
            "Level: §e7",
            "Progress: §b4.6k§7/§a5k",
            "§b■■■■■■■■■§7■",
            "",
            "Tokens: §a134,915",
            "",
            "Total kills: §a675",
            "Total wins: §a24",
            "",
            "§ewww.hypixel.net",
        ]
        .iter()
        .enumerate()
        .map(|(i, line)| format!("{line}\t{}", 12 - i))
        .collect(),
    };
    game_hud::prepare_scores(&mut sb, style);
    sb
}

pub(super) fn sample(
    canvas: &mut Canvas<'_>,
    id: ModId,
    cfg: &ModConfig,
    res: ScaledResolution,
    tel: &OverlayTelemetry,
    open: bool,
) -> Option<[f32; 4]> {
    let mut batches = ScreenDrawBatches::new();
    let mut reserved = None;
    if id == ModId::TabList {
        let names = [
            "Nova", "Milo", "Arlo", "Orchid", "Echo", "Ivy", "Luca", "Sol", "Kira", "Fox", "Pip",
            "Avery",
        ];
        let players = names
            .iter()
            .enumerate()
            .map(|(i, n)| TabPlayerEntry {
                name: n.to_string(),
                ping_ms: 32 + 13 * i as i32,
                ..Default::default()
            })
            .collect();
        let roster = TabListState {
            players,
            header: Some("§e§lBED WARS".into()),
            footer: Some("§712 players".into()),
            ..Default::default()
        };
        let mut heads = vec![None; names.len()];
        if let Some(key) = tel.profile_skin {
            heads.fill(Some(TabPlayerHead::new(ScreenTexture::DynamicUiIcon(key))));
        }
        batches = build_styled_tab(res, &roster, &heads, Some(game_hud::TabStyle::new(cfg)));
    } else {
        let mut out = hud::VanillaHudBatches::default();
        let (w, h, g) = (
            res.scaled_width as i32,
            res.scaled_height as i32,
            res.scale_factor as f32,
        );
        if id == ModId::ScoreboardTweaks {
            let style = game_hud::sidebar(cfg);
            let example;
            let sb = if let Some(live) = tel.sidebar.as_ref() {
                reserved = tel.sidebar_rect;
                live
            } else {
                example = sample_sidebar(style);
                reserved = hud::sidebar_bounds(res, &example, style);
                &example
            };
            hud::draw_vanilla_scoreboard(&mut out, w, h, g, sb, Some(style), &Default::default());
        } else {
            let layout = game_hud::ChatLayout::from_config(
                cfg,
                tel.chat_options.unwrap_or([1., 1., 1., 0.44366196]),
            );
            let [x, y, width, height] =
                layout.bounds(w as f32, h as f32, cfg.val(F::RowGap) as u8, open);
            reserved = Some([
                x * g,
                (y - height).max(0.) * g,
                width * g,
                height.min(y) * g,
            ]);
            let messages = [
                "§eParty §7» §fReady?",
                "§bNova §7» §fMeet at the bridge",
                "§aMilo §7» §fLet's go!",
                "§dOrchid §7» §fGood luck",
            ];
            let state = hud::VanillaHudState {
                chat_open: open,
                chat_gap: cfg.val(F::RowGap) as u8,
                chat_bg: Some(cfg.val(F::ChatAlpha) as u8),
                chat_scale: layout.scale,
                chat_layout: Some(layout),
                chat_width: layout.width,
                chat_height_focused: layout.open,
                chat_height_unfocused: layout.closed,
                chat_lines: (0..if open { 24 } else { 6 })
                    .map(|i| hud::ChatMessage {
                        text: format!(
                            "{}{}",
                            if cfg.chat.timestamps {
                                "§7[19:03] "
                            } else {
                                ""
                            },
                            messages[i % 4]
                        ),
                        age_secs: 0.,
                    })
                    .collect(),
                ..Default::default()
            };
            hud::draw_vanilla_chat(&mut out, w, h, g, &state);
        }
        for (tex, layer) in [
            (ScreenTexture::Solid, out.solid),
            (ScreenTexture::FontAscii, out.font),
            (ScreenTexture::FontUnicode04, out.font_unicode04),
        ] {
            if !layer.vertices.is_empty() {
                batches.batches.push((tex, layer.into()));
            }
        }
        for (page, layer) in out.font_unicode_pages {
            batches
                .batches
                .push((ScreenTexture::for_unicode_page(page), layer.into()));
        }
    }
    let (mut x, mut y, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (_, batch) in &batches.batches {
        for v in &batch.vertices {
            x = x.min(v.pos[0]);
            y = y.min(v.pos[1]);
            right = right.max(v.pos[0]);
            bottom = bottom.max(v.pos[1]);
        }
    }
    canvas.batches.batches.extend(batches.batches);
    reserved.or_else(|| (right > x && bottom > y).then_some([x, y, right - x, bottom - y]))
}
