//! Individual mod pages and the appearance options shared by HUD widgets.

use super::canvas::LabelRole;
use super::{
    BoolField, ColorField, HitAction, HitRegion, INK, INK_2, OverlayUiState, RAISE_2, SegField, WHITE,
    counter, resize, studio,
};
use super::canvas::Canvas;
use super::icons::{IconKind, draw_icon, mod_icon};
use super::rows::SettingsRowCtx;
use super::widgets::{draw_pill_button, draw_switch_visual};
use crate::overlay_state::{ModConfig, ModId, OverlayRuntime, OverlayTelemetry, SliderTarget};
use crate::screens::ScreenTexture;

use crate::customization::Adjustment;

pub(super) fn status_only(id: ModId) -> bool {
    use ModId::*;
    matches!(id, Exclusive)
}

pub(super) fn grouped(canvas: &Canvas<'_>, id: ModId, simple:bool) -> bool {
    if super::effect_preview::supports(id) || (simple && id==ModId::WeatherChanger) || super::world_preview::supports(id) || super::has_avatar_preview(id) { return false; }
    canvas.modern_menu && !(id == ModId::Hotbar && canvas.modern_font.is_some()) && !id.meta().is_hud && !matches!(id, ModId::Crosshair | ModId::Nametags)
}

fn master_switch(
    canvas: &mut Canvas<'_>, rt: &OverlayRuntime, ui: &mut OverlayUiState, id: ModId,
    x: f32, mid: f32, dp: f32,
) {
    let level = ui.motion.mod_switch(id, rt.store.profile().get(id).enabled);
    draw_switch_visual(canvas, x, mid - 10. * dp, 36. * dp, 20. * dp, level, if id==ModId::Hotbar && rt.store.prefs.catalog_layout() {super::catalog::accent(rt)}else{super::native::accent(rt,1.)});
    ui.hits.push(HitRegion::new([x - 4. * dp, mid - 16. * dp, 44. * dp, 32. * dp], HitAction::ToggleMod(id)));
}

// Reserve header space only for shortcuts or compatibility limits.
fn header_note(rt: &OverlayRuntime, id: ModId) -> Option<std::borrow::Cow<'static, str>> {
    match id {
        ModId::Zoom if rt.store.bindings().zoom.is_empty() => Some("Set a hold key in Keybinds.".into()),
        ModId::Zoom => Some(format!("Zoom key · {}", crate::overlay_state::pretty_key_name(&rt.store.bindings().zoom)).into()),
        ModId::MotionBlur => Some("Unavailable with shaders or Weak GPU mode.".into()),
        ModId::GuiBlur | ModId::ColorCorrection => Some("Unavailable with shaders.".into()),
        _ => None,
    }
}

// Custom editors have their own input fields and rendering paths.
pub(super) fn filterable(id:ModId)->bool {
    use ModId::*;
    !matches!(id,Hotbar|ItemCounter|Skybox|Viewmodel|PlayerPreview|Exclusive)
}

/// Fixed controls share the page title row and stay outside the settings scroll clip.
pub(super) fn render_mod_header(
    canvas: &mut Canvas<'_>,
    rt: &OverlayRuntime,
    ui: &mut OverlayUiState,
    id: ModId,
    [x, y, w, h]: [f32; 4],
    [mx, my]: [f32; 2],
    dp: f32,
) {
    use crate::overlay_state::{KeybindSlot, pretty_key_name};
    let meta = id.meta();
    let accent = if id == ModId::Hotbar && rt.store.prefs.catalog_layout() {
        super::catalog::accent(rt)
    } else {
        super::native::accent(rt, 1.)
    };
    let modern = canvas.modern_menu;
    let mid = y + h * 0.5;
    let slot = KeybindSlot::ModToggle(id);
    let capturing = rt.capturing_keybind == Some(slot);
    let bound = rt.keybind_value(slot);
    let key = if capturing {
        "Press key...".to_owned()
    } else if bound.is_empty() {
        "Keybind".to_owned()
    } else {
        pretty_key_name(bound)
    };
    let mut right = x + w;
    if ui.grouped_settings && modern {
        use super::detail::{Part, command, plate};
        // One toolbar for mod actions, with a single quiet outer edge.
        let measure=|text:&str| canvas.measure(super::detail::COMMAND_LABEL*dp,true,true,text);
        let key_w=(measure(&key)+51.*dp).clamp(99.*dp,146.*dp).round();
        let move_w=if meta.is_hud {(measure("Move HUD")+51.*dp).round()}else{0.};
        let reset_w=(measure("Reset")+51.*dp).round();
        let switch_w=(62.*dp).round();
        let total=key_w+move_w+reset_w+switch_w;
        let left=right-total;
        let top=mid-h*0.5;
        let pointer=(!rt.store.prefs.reduce_motion).then_some([mx,my]);
        if canvas.glass {
            super::frost::control_glass(canvas,[left,top,total,h],dp,pointer,0.,accent,false);
        } else {
            plate(canvas, [left,top,total,h], dp, accent, 0., false);
        }
        let mut bx = left;
        for (i, (width, icon, label, action)) in [
            (key_w, IconKind::Keyboard, key.as_str(), HitAction::StartRebind(slot)),
            (move_w, IconKind::Layout, "Move HUD", HitAction::JumpToModInEditor(id)),
            (reset_w, IconKind::Reset, "Reset", HitAction::ResetMod(id)),
        ]
        .into_iter()
        .enumerate()
        {
            if width == 0. {
                continue;
            }
            if i > 0 {
                canvas.push_solid(|d| {
                    d.push_rect(bx.round(), (mid-9.*dp).round(), dp.round().max(1.), (18.*dp).round(), super::motion::alpha(INK, 0.13))
                });
            }
            command(
                canvas,
                ui,
                [bx, top, width, h],
                [mx, my],
                dp,
                Some(icon),
                label,
                action,
                accent,
                i == 0 && (capturing || !bound.is_empty()),
                Part::Header(i),
            );
            bx += width;
        }
        {
            canvas
                .push_solid(|d| d.push_rect(bx.round(), (mid-9.*dp).round(), dp.round().max(1.), (18.*dp).round(), super::motion::alpha(INK, 0.13)));
            let hit = HitRegion::new([bx, top, switch_w, h], HitAction::ToggleMod(id));
            let hot = ui.motion.over(Part::Master, hit.contains(mx, my));
            if hot>0.001 {
                let radius=canvas.metrics.radius(if canvas.glass {11.}else{super::tokens::CONTROL})*dp;
                super::detail::segment_fill(canvas,[bx,top,switch_w,h],radius,false,true,
                    super::motion::alpha(accent,0.16*hot));
            }
            let level = ui.motion.mod_switch(id, rt.store.profile().get(id).enabled);
            super::widgets::switch(canvas, [bx + switch_w * 0.5, mid], super::tokens::SWITCH * dp, level, accent, hot);
            ui.hits.push(hit);
        }
        right = left;
    } else {
        {
            master_switch(canvas, rt, ui, id, right - 36. * dp, mid, dp);
            right -= 40. * dp;
        }
        let mut button = |label: &str, icon, width: f32, active, action| {
            right -= (width + 8.) * dp;
            draw_pill_button(
                canvas,
                ui,
                right,
                mid - 17. * dp,
                width * dp,
                34. * dp,
                icon,
                label,
                active,
                false,
                accent,
                super::native::accent(rt, 0.20),
                mx,
                my,
                dp,
                action,
            );
        };
        if id == ModId::Hotbar && modern {
            button("Reset", Some(IconKind::Reset), 89., false, HitAction::ResetMod(id));
        } else {
            button("Reset", None, 68., false, HitAction::ResetMod(id));
        }
        if meta.is_hud {
            button("Move HUD", Some(IconKind::Layout), 114., false, HitAction::JumpToModInEditor(id));
        }
        button(&key, Some(IconKind::Keyboard), 132., capturing || !bound.is_empty(), HitAction::StartRebind(slot));
    }
    if ui.grouped_settings && filterable(id) && !capturing {
        let title_size = super::tokens::TITLE * dp;
        let size = title_size
            * ((right - x - 200. * dp) / canvas.measure(title_size, true, true, meta.name).max(1.)).clamp(0.6, 1.);
        let title_width = canvas.measure(size, true, true, meta.name);
        let width = (right - x - title_width - 32. * dp).min(292. * dp);
        let px = 13. * dp;
        let subtitle = header_note(rt, id)
            .filter(|text| canvas.measure(px, false, true, text) <= right - x - width - 18.*dp);
        let lift = if subtitle.is_some() {9.*dp} else {0.};
        canvas.label(x, mid - size * 0.5 - lift, size, LabelRole::Title, meta.name, INK);
        if let Some(text) = subtitle {
            canvas.label(x, mid + 5.*dp, px, LabelRole::Description, &text, INK_2);
        }
        let left = right - width - 12. * dp;
        let hit = HitRegion { x: left, y: mid-h*0.5, w: width, h, action: HitAction::FilterOptions };
        let hover = ui.motion.over(super::detail::Part::Filter, hit.contains(mx, my));
        let focus = ui.motion.over(super::detail::Part::FilterFocus, rt.option_focus);
        let line = if canvas.light { super::DARK_INK } else { WHITE };
        let recess = if canvas.light { 0.055 } else { 0.32 };
        let focus_color = super::widgets::focus_ink(accent, canvas.light);
        if canvas.glass {
            super::frost::control_glass(canvas,[left,hit.y,width,hit.h],dp,
                (!rt.store.prefs.reduce_motion).then_some([mx,my]),focus,focus_color,true);
        } else {
        canvas.panel([left, hit.y, width, hit.h], 9. * dp, dp,
            super::motion::alpha(super::DARK_INK, recess + 0.04 * hover),
            super::motion::alpha(super::motion::mix(line, focus_color, focus), 0.10 + 0.10 * hover + 0.68 * focus));
        }
        ui.hits.push(hit);
        draw_icon(canvas, IconKind::Search, left + 19. * dp, mid, 18. * dp, super::motion::mix(INK_2, accent, focus));
        let mut text = rt.option_search.as_str();
        let px = 14. * dp;
        while !text.is_empty() && canvas.measure(px, false, true, text) > width - 66. * dp {
            text = &text[text.chars().next().unwrap().len_utf8()..];
        }
        if !rt.option_focus && text.is_empty() && width>155.*dp {
            canvas.text(left+37.*dp,mid-7.*dp,px,false,true,"Search settings",
                super::motion::alpha(INK_2,0.78+0.22*hover),false);
        }
        if rt.option_focus || !text.is_empty() {
            let end = left + 37. * dp + canvas.text(left + 37. * dp, mid - 7. * dp, px, false, true, text, INK, false);
            if rt.option_focus {
                canvas.push_solid(|d| d.push_rect(end + dp, mid - 8. * dp, dp.max(1.), 16. * dp, accent));
            }
            if !text.is_empty() {
                draw_icon(canvas, IconKind::Close, left + width - 14. * dp, mid, 13. * dp, INK_2);
                ui.hits.push(HitRegion::new(
                    [left + width - 27. * dp, mid - 16. * dp, 27. * dp, 32. * dp],
                    HitAction::ClearOptions,
                ));
            }
        }
        return;
    }
    let icon_x = x + 20. * dp;
    let tile = if modern { super::motion::alpha(accent, 0.14) } else { RAISE_2 };
    canvas.push_solid(|d| {
        d.push_rounded_rect(x, mid - 20. * dp, 40. * dp, 40. * dp, if modern { 12. * dp } else { 0. }, tile)
    });
    if modern && canvas.modern_font.is_some() {
        super::icons::symbol(canvas, super::icons::mod_symbol(id), icon_x, mid, 24. * dp, accent);
    } else {
        draw_icon(canvas, mod_icon(id), icon_x, mid, 22. * dp, INK);
    }
    let text_x = x + 52. * dp;
    let note = header_note(rt, id);
    if note.is_none() && !capturing {
        canvas.text(text_x, mid - 10.5 * dp, 21. * dp, true, true, meta.name, INK, false);
        return;
    }
    let desc = if capturing { "Press a key to toggle this mod. Esc cancels, Backspace clears." } else { note.as_deref().unwrap_or_default() };
    let max_w = right - text_x - 10. * dp;
    let size = 13.5 * dp;
    let size = size * (max_w / canvas.measure(size, false, modern, desc).max(1.)).min(1.);
    canvas.text(text_x, mid - 21. * dp, 20. * dp, true, modern, meta.name, INK, false);
    canvas.text(text_x, mid + 5. * dp, size, false, modern, desc, if capturing { INK } else { INK_2 }, false);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_mod_settings(
    canvas: &mut Canvas<'_>,
    runtime: &OverlayRuntime,
    ui: &mut OverlayUiState,
    tel: &OverlayTelemetry,
    id: ModId,
    x: f32,
    y_top: f32,
    w: f32,
    y_bottom: f32,
    mouse_x: f32,
    mouse_y: f32,
    dp: f32,
) -> f32 {
    if id == ModId::Hotbar && canvas.modern_menu && canvas.modern_font.is_some() {
        let mark = canvas.vertex_mark();
        let height = super::native::controls::hotbar(canvas,ui,runtime,tel,
            [x,y_top-runtime.scroll_y,w],[mouse_x,mouse_y],dp);
        canvas.scroll_edges(mark, [y_top, y_bottom], runtime.scroll_y, height - (y_bottom - y_top), 36. * dp);
        return height;
    }
    let meta = id.meta();
    let cfg = runtime.store.profile().get(id);
    let sample = runtime.color_picker.as_ref().and_then(|p| p.preview_config(id, cfg));
    let cfg = sample.as_ref().unwrap_or(cfg);
    let def = ModConfig::default_for(id);
    let accent = super::native::accent(runtime, 1.0);
    let modern = canvas.modern_menu;
    if modern && status_only(id) {
        return super::status::draw(canvas, runtime, tel, id, [x, y_top, w, y_bottom - y_top], dp);
    }
    let counter_panel = ui.grouped_settings && modern && id == ModId::ItemCounter;
    let effect = modern && super::effect_preview::supports(id);
    let split = (modern && id == ModId::Fullbright) || effect || counter_panel || (super::has_avatar_preview(id) || super::world_preview::supports(id) || meta.is_hud || (ui.grouped_settings && id==ModId::WeatherChanger) || id == ModId::Crosshair || (modern && id == ModId::Nametags)) && !matches!(id, ModId::ItemCounter | ModId::PlayerPreview);
    let mut cy = y_top - runtime.scroll_y;
    let grouped = grouped(canvas,id,ui.grouped_settings);
    let detail_mode=counter_panel || (ui.grouped_settings && filterable(id));
    let query=if detail_mode && !counter_panel {runtime.option_search.trim().to_lowercase()}else{String::new()};
    let alias=super::menu::setting_match(id,&query);
    let mut ctx = SettingsRowCtx {
        defaults: &def, focused: runtime.menu_focus.as_deref(), group: Default::default(), row_hot: false,
        edit: runtime.studio.value_edit.as_ref(),
        group_layer:None, entering:None, section_no:0,advanced_open:runtime.studio.advanced==Some(id), group_y:cy, group_color:super::native::Theme::new(runtime).card,
        id, detail_mode, query, alias, folded: &runtime.folded, skip:false, group_match:false, found:false,
        canvas, ui, x, w, y_top, y_bottom, mouse_x, mouse_y, dp, accent,
        grouped, first_section: true, row_index: 0,
        search_target: super::menu::visible_match(runtime,id),
        parent_query: super::menu::option_term(runtime.search_query.trim(),id.meta().name),
        spacious: modern && id == ModId::Nametags, hover: 0.,
    };

    let mut rows_mark = ctx.canvas.vertex_mark();
    if !split && grouped && detail_mode {
        ctx.group_layer=Some(ctx.canvas.batches.batches.len());
        ctx.canvas.batches.batches.push((ScreenTexture::Solid,crate::quad::UiDrawList::new().into()));
        ctx.x += 16.*dp;
        ctx.w -= 32.*dp;
        cy += 5.*dp;
        ctx.group_y = cy;
    }
    let mut counter_start = None;
    if split {
        let filter=std::mem::take(&mut ctx.query);
        if id==ModId::Fullbright {
            let gamma = if tel.readings.connected {tel.readings.gamma} else {0.5};
            super::instruments::light_panel(&mut ctx,cfg,gamma);
        } else if effect {
            super::effect_preview::panel(&mut ctx,runtime,cfg);
        } else if super::has_avatar_preview(id) {
            super::avatar_panel::panel(&mut ctx,runtime,tel);
        }else if super::world_preview::supports(id) {
            super::world_preview::panel(&mut ctx,runtime,cfg,tel);
        } else {
            studio::panel(&mut ctx, runtime, tel, id, cfg);
        }
        ctx.query=filter;
        ctx.found=false;
        if id==ModId::KillEffects {
            ctx.y_top = super::effect_list::tabs(&mut ctx, runtime);
            cy = ctx.y_top - runtime.scroll_y;
            ctx.canvas.clip_y=Some((ctx.y_top,y_bottom));
            if runtime.studio.viewer.effect_tab!=2 {
                let mark = ctx.canvas.vertex_mark();
                let height = super::effect_list::cards(&mut ctx, runtime,cfg,cy) + runtime.scroll_y - y_top;
                ctx.canvas.scroll_edges(mark, [ctx.y_top, y_bottom], runtime.scroll_y,
                    height - (y_bottom - y_top), 36. * dp);
                return height;
            }
            counter_start=Some((ctx.ui.hits.len(),ctx.canvas.vertex_mark()));
        }
        if counter_panel {
            ctx.y_top = counter::header(&mut ctx,runtime,tel.elapsed_secs);
            cy = ctx.y_top - runtime.scroll_y;
            counter_start = Some((ctx.ui.hits.len(),ctx.canvas.vertex_mark()));
        }
        // The live preview, search field and effect tabs stay anchored.
        rows_mark = ctx.canvas.vertex_mark();
        ctx.canvas.clip_y = Some((ctx.y_top, y_bottom));
        if modern {
            let card = super::native::Theme::new(runtime).card;
            let surface = super::motion::alpha(card, if ctx.canvas.glass { 0.90 } else { 1. });
            let edge = super::motion::alpha(if ctx.canvas.light { super::DARK_INK } else { WHITE }, 0.08);
            let height = if id == ModId::Nametags { 288. * dp } else { y_bottom - ctx.y_top };
            if detail_mode {
                ctx.group_layer=Some(ctx.canvas.batches.batches.len());
                ctx.canvas.batches.batches.push((ScreenTexture::Solid,crate::quad::UiDrawList::new().into()));
                ctx.group_y = cy + 5.*dp;
            } else {
                let radius = ctx.canvas.metrics.radius(super::tokens::PANEL) * dp;
                ctx.canvas.push_solid(|d| {
                d.push_rounded_rect(x, ctx.y_top, ctx.w, height, radius, surface);
                d.push_rounded_border(x, ctx.y_top, ctx.w, height, radius, false, edge);
            });
                rows_mark = ctx.canvas.vertex_mark();
            }
            ctx.x += 16. * dp;
            ctx.w -= 32. * dp;
            cy += 5. * dp;
        }
    }
    let page = ModSettings { id, cfg, def: &def };
    cy = page.specific_rows(&mut ctx, runtime, tel, cy);
    cy = super::instruments::options(&mut ctx,id,cfg,cy);
    cy = studio::specific(&mut ctx, runtime, id, cfg, cy);
    if meta.is_hud {
        cy = page.hud_rows(&mut ctx, runtime, cy);
    }

    cy=ctx.finish_group(cy);
    if !ctx.query.is_empty() && !ctx.found {
        ctx.canvas.text_centered_in(ctx.x,y_top+28.*dp,ctx.w,35.*dp,15.*dp,false,true,"No matching options. Press Esc to clear.",INK_2,false);
    }
    if let Some((hit_start, (batch_start,mut skip))) = counter_start {
        // Icons can append textured batches outside Canvas. Clip their pixels
        // and click targets to the exact same viewport as the scrolling rows.
        for (_,batch) in &mut ctx.canvas.batches.batches[batch_start..] {
            super::canvas::clip_quads_y(batch,skip/4,ctx.y_top,y_bottom);
            skip=0;
        }
        for r in &mut ctx.ui.hits[hit_start..] {
            let end=r.y+r.h;
            r.y=r.y.max(ctx.y_top);
            r.h=(end-r.y).max(0.);
        }
        ctx.canvas.clip_y=Some((y_top,y_bottom));
    }
    let rows = cy + runtime.scroll_y - y_top;
    let height = if detail_mode { rows+5.*dp } else if grouped { rows.max(0.) } else { rows + 16. * dp };
    ctx.canvas.scroll_edges(rows_mark, [ctx.y_top, y_bottom], runtime.scroll_y,
        height - (y_bottom - y_top), 36. * dp);
    height
}

/// Clip in screen space before splitting at the moving panorama seam. The
/// scroll clipper expects axis-aligned quads, so only the corners need rows.
pub(super) fn draw_sky_preview(
    image: &mut crate::quad::UiDrawList,
    [x, y, w, h]: [f32; 4],
    radius: f32,
    start: f32,
    exposure: f32,
) {
    if w <= 0. || h <= 0. {
        return;
    }
    let split = (1. - start) * w;
    let v = |dy: f32| 0.31 + 0.26 * dy / h;
    let mut span = |left: f32, right: f32, top: f32, bottom: f32, alpha: f32| {
        for (a, b, offset) in [(left, right.min(split), start), (left.max(split), right, start - 1.)] {
            if a < b {
                let u = |dx: f32| (offset + dx / w).clamp(0., 1.);
                image.push_textured_rect(
                    x + a, y + top, b - a, bottom - top,
                    [u(a), v(top), u(b), v(bottom)],
                    [exposure, exposure, exposure, alpha],
                );
            }
        }
    };
    let r = radius.round().min((w.min(h) * 0.5).floor()).max(0.);
    span(0., w, r, h - r, 1.);
    for row in 0..r as usize {
        let y0 = row as f32;
        let dy = r - y0 - 0.5;
        let mut inset = 0.;
        // Mirror the antialiased edge on all four corners. Each row's
        // opaque interior is a single continuous span across the preview.
        while inset < r {
            let dx = r - inset - 0.5;
            let alpha = r + 0.5 - (dx * dx + dy * dy).sqrt();
            if alpha >= 1. {
                break;
            }
            if alpha > 0. {
                for left in [inset, w - inset - 1.] {
                    span(left, left + 1., y0, y0 + 1., alpha);
                    span(left, left + 1., h - y0 - 1., h - y0, alpha);
                }
            }
            inset += 1.;
        }
        span(inset, w - inset, y0, y0 + 1., 1.);
        span(inset, w - inset, h - y0 - 1., h - y0, 1.);
    }
}

/// Current and factory values always refer to the same mod. Rows use both to mark edits.
struct ModSettings<'a> {
    id: ModId,
    cfg: &'a ModConfig,
    def: &'a ModConfig,
}

impl ModSettings<'_> {
    fn switch(&self, ctx: &mut SettingsRowCtx<'_, '_>, y: f32, label: &str, field: BoolField) -> f32 {
        let value = field.read(self.cfg);
        ctx.switch_row(y, label, value, value != field.read(self.def), self.id, field)
    }

    fn specific_rows(
        &self,
        ctx: &mut SettingsRowCtx<'_, '_>,
        runtime: &OverlayRuntime,
        tel: &OverlayTelemetry,
        mut cy: f32,
    ) -> f32 {
        let Self { id, cfg, def } = *self;
        use crate::overlay_state::KeybindSlot as K;
        use crate::details::Field as F;
        let modes = &["Hold","Toggle","Tap / hold"];
        match id {
            ModId::Fullbright | ModId::ConfirmDisconnect | ModId::ScrollableTooltips
            | ModId::Speed | ModId::Direction | ModId::Biome | ModId::WorldClock | ModId::SessionTime | ModId::HealthHud | ModId::Saturation | ModId::FrameTime => {}
            ModId::Picture | ModId::CustomText | ModId::TabList => {
                cy=studio::layer_controls(ctx,runtime,id,cfg,cy);
            }
            ModId::LookBack => {
                cy=ctx.section(cy,"CAMERA");
                cy=super::keybinds::action_row(ctx,runtime,cy,K::LookBack);
                cy=ctx.choice(cy,cfg,F::LookView,"View",&["Behind","Chase","First"]);
                cy=ctx.choice(cy,cfg,F::LookMode,"Activation",modes);
                cy=super::keybinds::action_row(ctx,runtime,cy,K::ThirdPerson);
                cy=ctx.choice(cy,cfg,F::ThirdMode,"Third person activation",modes);
                if cfg.val(F::LookMode)==2 || cfg.val(F::ThirdMode)==2 {cy=ctx.fine(cy,id,cfg,F::TapThreshold,"Tap threshold");}
                cy=ctx.section(cy,"LENS");
                cy=ctx.fine(cy,id,cfg,F::LookDistance,"Camera distance");
                cy=ctx.fine(cy,id,cfg,F::LookFov,"Field of view");
                cy=ctx.fine(cy,id,cfg,F::LookTransition,"Transition");
            }
            ModId::NowPlaying => {
                cy=super::media::settings(ctx,runtime,cfg,cy);
            }
            ModId::Keystrokes => cy = self.keystrokes(ctx, cy),
            ModId::Cps => {
                cy = ctx.section(cy, "DISPLAY");
                cy = ctx.seg_row(
                    cy,
                    "Format",
                    &["Both", "Left only", "Right only"],
                    if cfg.hud.cps_both_buttons { 0 } else if cfg.val(F::RightOnly)!=0 {2} else {1},
                    !cfg.hud.cps_both_buttons,
                    id,
                    SegField::CpsFormat,
                );
                cy = self.switch(ctx, cy, "Show label", BoolField::ShowLabel);
            }
            ModId::Fps | ModId::Ping => {
                cy = ctx.section(cy, "DISPLAY");
                cy = self.switch(ctx, cy, "Show label", BoolField::ShowLabel);
            }
            ModId::Coordinates => {
                cy = ctx.section(cy, "DISPLAY");
                cy = self.switch(ctx, cy, "Show facing direction", BoolField::ShowFacing);
                cy = ctx.seg_row(
                    cy,
                    "Decimals",
                    &["0", "0.0"],
                    usize::from(cfg.hud.decimals != 0),
                    cfg.hud.decimals != def.hud.decimals,
                    id,
                    SegField::CoordsDecimals,
                );
            }
            ModId::Clock => {
                cy = ctx.section(cy, "DISPLAY");
                cy = ctx.seg_row(
                    cy,
                    "Format",
                    &["24h", "12h"],
                    usize::from(!cfg.hud.clock_24h),
                    cfg.hud.clock_24h != def.hud.clock_24h,
                    id,
                    SegField::ClockFormat,
                );
                cy = self.switch(ctx, cy, "Show seconds", BoolField::ClockSeconds);
            }
            ModId::ToggleSprint => {
                cy = ctx.section(cy, "DISPLAY");
                cy = self.switch(ctx, cy, "Show status text", BoolField::ShowStatusText);
            }
            ModId::Crosshair => {
                cy = studio::crosshair(ctx, runtime, cfg, cy);
            }
            ModId::Skybox => cy = self.skybox(ctx, runtime, tel, cy),
            ModId::Viewmodel => cy = self.viewmodel(ctx, tel, cy),
            ModId::ColorCorrection => {
                cy = ctx.section(cy, "WORLD COLOR");
                for (label, param) in [
                    ("Saturation", Adjustment::Saturation),
                    ("Contrast", Adjustment::Contrast),
                    ("Temperature", Adjustment::Temperature),
                ] {
                    cy = ctx.adjust(cy, label, id, param, cfg, def);
                }
            }
            ModId::CameraTweaks => {
                cy = ctx.section(cy, "THIRD PERSON");
                cy=super::keybinds::action_row(ctx,runtime,cy,K::SwapShoulder);
                for (label, param) in [
                    ("Distance", Adjustment::Distance),
                    ("Shoulder offset", Adjustment::Shoulder),
                    ("Height", Adjustment::Elevation),
                    ("Smooth return", Adjustment::Smooth),
                ] {
                    cy = ctx.adjust(cy, label, id, param, cfg, def);
                }
            }
            ModId::Hotbar | ModId::Nametags => {
                if id==ModId::Nametags {
                    cy=ctx.choice(cy,cfg,F::ShowOwnTag,"Own nametag in F5",&["Off","On"]);
                    cy=ctx.choice(cy,cfg,F::TagPing,"Player ping",&["Off","On"]);
                }
                cy = ctx.section(cy, "APPEARANCE");
                if id == ModId::Hotbar {
                    cy = ctx.adjust(cy, "Selection animation", id, Adjustment::Smooth, cfg, def);
                    cy = ctx.color_row(
                        cy,
                        "Selected slot",
                        cfg.effects.color,
                        cfg.style.chroma,
                        cfg.effects.color != def.effects.color || cfg.style.chroma,
                        id,
                        ColorField::Effect,
                        true,
                    );
                } else {
                    cy = ctx.adjust(cy, "Name size", id, Adjustment::Scale, cfg, def);
                    cy = ctx.seg_row(
                        cy,
                        "Lettering",
                        &["Regular", "Bold"],
                        cfg.mode as usize,
                        cfg.mode != 0,
                        id,
                        SegField::Mode,
                    );
                }
                if id == ModId::Nametags && ctx.canvas.modern_menu {
                    cy = ctx.section(cy, "BACKGROUND");
                }
                cy = ctx.color_row(
                    cy,
                    if id == ModId::Nametags { "Plate color" } else { "Background" },
                    cfg.style.bg_color,
                    false,
                    cfg.style.bg_color != def.style.bg_color,
                    id,
                    ColorField::Background,
                    false,
                );
                cy = ctx.slider_row(
                    cy,
                    "Opacity",
                    cfg.style.bg_opacity.min(90) as f32 / 90.,
                    &format!("{}%", cfg.style.bg_opacity),
                    cfg.style.bg_opacity != def.style.bg_opacity,
                    id,
                    SliderTarget::BgOpacity,
                );
            }
            ModId::TimeChanger | ModId::WeatherChanger => {
                cy = ctx.section(cy, "WORLD");
                let choices: &[&str] = if id == ModId::TimeChanger {
                    &["Noon", "Sunset", "Night", "Dawn", "Custom"]
                } else {
                    &["Clear", "Rain", "Snow"]
                };
                cy = ctx.seg_row(cy, "Sky", choices, cfg.mode as usize, cfg.mode != def.mode, id, SegField::Mode);
                if id==ModId::TimeChanger && cfg.mode==4 {
                    cy=ctx.fine(cy,id,cfg,F::SkyHour,"Hour");
                    cy=ctx.fine(cy,id,cfg,F::SkyMinute,"Minute");
                }
                if id==ModId::WeatherChanger && cfg.mode!=0 {
                    cy=ctx.fine(cy,id,cfg,F::WeatherAmount,"Intensity");
                }
            }
            ModId::KillEffects => cy=super::effect_list::controls(ctx,cfg,cy),
            ModId::ChatTweaks => {
                cy=ctx.section(cy,"WINDOW");
                for (field,title) in [(F::ChatPanelWidth,"Width"),(F::ChatClosedHeight,"Closed height"),(F::ChatOpenHeight,"Open height")]{
                    cy=ctx.fine(cy,id,cfg,field,title);
                }
                cy = ctx.section(cy, "MESSAGES");
                cy = ctx.choice(cy,cfg,F::ChatHeads,"Player heads",&["Off","Grouped","Always"]);
                cy = ctx.fine(cy,id,cfg,F::ChatArrivalMs,"Message animation");
                cy = ctx.fine(cy,id,cfg,F::ChatScrollMs,"Smooth scrolling");
                cy = self.switch(ctx, cy, "Timestamps", BoolField::Timestamps);
                cy = self.switch(ctx, cy, "Group repeated messages", BoolField::GroupRepeats);
                if cfg.chat.group_repeats {
                    cy=ctx.choice(cy,cfg,F::ChatGroupWindow,"Group within",&["In a row","60 seconds"]);
                }
            }
            ModId::Particles | ModId::LowFire | ModId::FovChanger | ModId::GuiBlur | ModId::MotionBlur
            | ModId::SkinLayers | ModId::WavyCapes => {
                cy = ctx.section(cy, "APPEARANCE");
                let choices: Option<(&str, [&str; 2])> = match id {
                    ModId::MotionBlur => Some(("Method", ["Phosphor", "Directional"])),
                    ModId::SkinLayers => Some(("Players", ["Nearby", "Only me"])),
                    ModId::WavyCapes => Some(("My cape", [if runtime.store.prefs.private_mode {"Automatic"} else {"Account or VALKYRIA"}, "Account only"])),
                    _ => None,
                };
                if let Some((label, opts)) = choices {
                    cy = ctx.seg_row(cy,label,&opts,cfg.mode.min(1) as usize,cfg.mode != 0,id,SegField::Mode);
                }
                let label = match id {
                    ModId::SkinLayers => "Layer depth",
                    ModId::WavyCapes => "Wave strength",
                    ModId::Particles => "Particle density",
                    ModId::LowFire => "Fire height",
                    ModId::FovChanger => "Dynamic FOV",
                    _ => "Blur strength",
                };
                let phosphor = id == ModId::MotionBlur && cfg.mode == 0;
                let (fraction, value) = cfg.effects.strength_display(phosphor);
                let changed = if phosphor {
                    cfg.effects.phosphor_level() != def.effects.phosphor_level()
                } else {
                    cfg.effects.strength != def.effects.strength
                };
                cy = ctx.slider_row(
                    cy,
                    label,
                    fraction,
                    &value,
                    changed,
                    id,
                    SliderTarget::EffectStrength,
                );
                if id == ModId::WavyCapes {
                    let e = &cfg.effects;
                    let d = &def.effects;
                    cy = ctx.slider_row(cy, "Wave speed", (e.cape_speed.clamp(10,200)-10) as f32 / 190.,
                        &format!("{}%", e.cape_speed), e.cape_speed != d.cape_speed, id, SliderTarget::CapeSpeed);
                    cy = ctx.slider_row(cy, "Cape lift", (e.cape_lift.clamp(50,150)-50) as f32 / 100.,
                        &format!("{}%", e.cape_lift), e.cape_lift != d.cape_lift, id, SliderTarget::CapeLift);
                    cy = ctx.slider_row(cy, "Side wind", e.cape_wind.min(20) as f32 / 20.,
                        &format!("{}°", e.cape_wind), e.cape_wind != d.cape_wind, id, SliderTarget::CapeWind);
                } else if id == ModId::Particles {
                    cy = ctx.slider_row(
                        cy,
                        "Particle size",
                        (cfg.effects.particle_scale.clamp(25, 200) - 25) as f32 / 175.,
                        &format!("{}%", cfg.effects.particle_scale),
                        cfg.effects.particle_scale != def.effects.particle_scale,
                        id,
                        SliderTarget::ParticleScale,
                    );
                    cy = self.switch(ctx, cy, "Tint particles", BoolField::TintParticles);
                    cy = ctx.color_row(
                        cy,
                        "Tint",
                        cfg.effects.color,
                        cfg.style.chroma,
                        cfg.effects.color != def.effects.color || cfg.style.chroma,
                        id,
                        ColorField::Effect,
                        true,
                    );
                } else if id == ModId::FovChanger {
                    cy = self.switch(ctx, cy, "Keep bow zoom", BoolField::BowFov);
                }
            }
            ModId::Exclusive | ModId::PlayerPreview => {}
            ModId::InventoryHud => {}
            ModId::ItemCounter => {
                cy = counter::settings(ctx, runtime, tel, cy);
                cy =
                    ctx.seg_row(cy, "Layout", &["Row", "Column"], cfg.mode as usize, cfg.mode != 0, id, SegField::Mode);
            }
            ModId::OldAnimations => {
                cy = ctx.section(cy, "SWING");
                cy = ctx.choice(cy, cfg, F::ClassicEatSwing, "Eating and drinking", &["Off", "On attack", "Auto swing"]);
                cy = ctx.choice(cy, cfg, F::ClassicUseSwing, "Swing on attack", &["Off", "Blocks", "Anywhere"]);
                if cfg.val(F::ClassicUseSwing) != 0 {
                    cy = ctx.choice(cy, cfg, F::ClassicHitParticles, "Block hit particles", &["Off", "On"]);
                }
                cy = ctx.choice(cy, cfg, F::MissSwing, "Swing on missed clicks", &["Off", "On"]);
                cy = ctx.section(cy, "FIRST PERSON");
                for (name, field) in [
                    ("Block hit", BoolField::ClassicBlock),
                    ("Bow draw", BoolField::ClassicBow),
                    ("Fishing rod", BoolField::ClassicRod),
                ] {
                    cy = self.switch(ctx, cy, name, field);
                }
                cy = ctx.choice(cy, cfg, F::ClassicHeldItems, "Other held items", &["1.8", "1.7"]);
            }
            ModId::BlockHighlight | ModId::DamageTint | ModId::HurtCam | ModId::GlintCustomizer => {
                cy = self.visual_effects(ctx, cy)
            }
            ModId::ItemPhysics => cy = self.item_physics(ctx, cy),
            ModId::Zoom | ModId::Freelook => {
                let (slot,field) = if id==ModId::Zoom{(K::Zoom,F::ZoomMode)}else{(K::Freelook,F::FreelookMode)};
                cy=ctx.section(cy,"INPUT");
                cy=super::keybinds::action_row(ctx,runtime,cy,slot);
                cy=ctx.choice(cy,cfg,field,"Activation",modes);
                if cfg.val(field)==2 {cy=ctx.fine(cy,id,cfg,F::TapThreshold,"Tap threshold");}
                if id==ModId::Zoom { cy = self.zoom(ctx, cy); }
            }
            ModId::ArmorStatus => {
                cy = ctx.section(cy, "DISPLAY");
                cy = self.switch(ctx, cy, "Show durability percent", BoolField::ArmorPercent);
            }
            ModId::ScoreboardTweaks => cy = self.scoreboard(ctx, cy),
            ModId::ReachCombo => cy = self.reach_combo(ctx, cy),
            ModId::PotionEffects => {}
        }

        cy
    }

    fn keystrokes(&self, ctx: &mut SettingsRowCtx<'_, '_>, mut cy: f32) -> f32 {
        let Self { id, cfg, def } = *self;
        cy = ctx.section(cy, "DISPLAY");
        cy = self.switch(ctx, cy, "Show mouse buttons", BoolField::ShowMouse);
        cy = self.switch(ctx, cy, "Show CPS on mouse buttons", BoolField::ShowCps);
        cy = self.switch(ctx, cy, "Show space bar", BoolField::ShowSpace);
        cy = ctx.color_row(
            cy,
            "Pressed key color",
            cfg.keystrokes.press_color,
            false,
            cfg.keystrokes.press_color != def.keystrokes.press_color,
            id,
            ColorField::PressColor,
            false,
        );
        cy
    }

    fn skybox(
        &self,
        ctx: &mut SettingsRowCtx<'_, '_>,
        runtime: &OverlayRuntime,
        tel: &OverlayTelemetry,
        mut cy: f32,
    ) -> f32 {
        let Self { id, cfg, def } = *self;
        let (x, w, dp, mouse_x, mouse_y, accent) = (ctx.x, ctx.w, ctx.dp, ctx.mouse_x, ctx.mouse_y, ctx.accent);
        let accent_soft = super::native::accent(runtime, 0.20);
        cy = ctx.section(cy, "360° PANORAMA");
        let h = 92. * dp;
        let bounds = [x, cy, w, h];
        let corner = super::tokens::CONTROL * dp;
        let radius = ctx.canvas.metrics.radius(corner);
        if let Some(key) = runtime.sky_preview {
            let exposure = 1. + cfg.custom.brightness.clamp(-90, 50) as f32 / 100.;
            let start = (cfg.custom.sky_angle as f32 / 360.
                + tel.elapsed_secs as f32 * cfg.custom.sky_speed as f32 / 360.)
                .rem_euclid(1.);
            let blend = ctx.ui.motion.sky_blend(key);
            let mut draw = |key, opacity| {
                ctx.canvas.fade(opacity, |canvas| {
                    let image = canvas.batches.batch_mut(ScreenTexture::DynamicUiIcon(key));
                    draw_sky_preview(image, bounds, radius, start, exposure);
                });
            };
            if let Some((old, progress)) = blend {
                draw(old, 1.);
                draw(key, progress);
            } else {
                draw(key, 1.);
            }
        } else {
            // Reserve the same space while the worker decodes the panorama.
            ctx.canvas.panel(bounds, corner, dp, super::motion::alpha(accent, 0.06), accent_soft);
        }
        cy += h + 4. * dp;
        let name = if runtime.sky_status.is_empty() {
            if cfg.custom.panorama.is_empty() { "Twilight" } else { &cfg.custom.panorama }
        } else {
            &runtime.sky_status
        };
        ctx.canvas.text(
            x + 10. * dp,
            cy + 10. * dp,
            14. * dp,
            true,
            ctx.canvas.modern_menu,
            &name.chars().take(62).collect::<String>(),
            INK,
            false,
        );
        cy += 36. * dp;
        use crate::customization::SkyAction;
        let controls = [
            ("Previous", SkyAction::Previous),
            ("Next", SkyAction::Next),
            ("Import", SkyAction::Import),
            ("Folder", SkyAction::Folder),
            ("Reload", SkyAction::Reload),
        ];
        let bw = (w - 32. * dp) / 5.;
        for (i, (label, action)) in controls.into_iter().enumerate() {
            draw_pill_button(
                ctx.canvas,
                ctx.ui,
                x + i as f32 * (bw + 8. * dp),
                cy,
                bw,
                36. * dp,
                None,
                label,
                false,
                false,
                accent,
                accent_soft,
                mouse_x,
                mouse_y,
                dp,
                HitAction::Sky(action),
            );
        }
        cy += 46. * dp;
        for (label, param) in
            [("Rotation", Adjustment::SkyAngle), ("Drift", Adjustment::SkySpeed), ("Brightness", Adjustment::Brightness)]
        {
            cy = ctx.adjust(cy, label, id, param, cfg, def);
        }
        cy = self.switch(ctx, cy, "Show sun, moon and stars", BoolField::Celestial);
        cy = self.switch(ctx, cy, "Hide clouds", BoolField::HideClouds);
        cy
    }

    fn viewmodel(&self, ctx: &mut SettingsRowCtx<'_, '_>, tel: &OverlayTelemetry, mut cy: f32) -> f32 {
        let Self { id, cfg, def } = *self;
        use super::StudioAction::{Hand, HandCategory};
        cy = ctx.section(cy, "HAND & ITEM");
        let item = tel.held_id;
        if let Some(group) = crate::overlay_state::config::HandGroup::of(item) {
            let custom = cfg.hand_presets.contains_key(&item);
            let grouped = cfg.hand_groups.contains_key(&group);
            let source = if custom { format!("Item #{item}") }
                else if grouped { group.label().to_owned() } else { "Default".to_owned() };
            let dp=ctx.dp;
            let h = ctx.row_bg_and_label(cy, &format!("Editing · {source}"), false);
            if h>0. {
                let w=(ctx.w * 0.30).min(188.*dp);
                let top=cy+(h-32.*dp)*0.5;
                let end=ctx.x+ctx.w;
                if custom {
                    let parent=if grouped {group.label()} else {"Default"};
                    ctx.button([end-w,top,w,32.*dp],&format!("Use {parent}"),false,Hand(item));
                } else {
                    let class = if grouped {"Use default".to_owned()} else {format!("Customize {}",group.label())};
                    ctx.button([end-2.*w-6.*dp,top,w,32.*dp],&class,false,HandCategory(item));
                    ctx.button([end-w,top,w,32.*dp],&format!("Customize item #{item}"),false,Hand(item));
                }
                cy+=h;
            }
        }
        let mut resolved = ModConfig::default_for(id);
        resolved.custom.clone_from(cfg.hand_pose(tel.held_id));
        let cfg = &resolved;
        cy = ctx.adjust(cy, "Scale", id, Adjustment::Scale, cfg, def);
        for (i, label) in ["Horizontal", "Vertical", "Depth"].into_iter().enumerate() {
            cy = ctx.adjust(cy, label, id, Adjustment::Offset(i), cfg, def);
        }
        for (i, label) in ["Pitch", "Yaw", "Roll"].into_iter().enumerate() {
            cy = ctx.adjust(cy, label, id, Adjustment::Rotation(i), cfg, def);
        }
        cy
    }

    fn visual_effects(&self, ctx: &mut SettingsRowCtx<'_, '_>, mut cy: f32) -> f32 {
        let Self { id, cfg, def } = *self;
        cy = ctx.section(cy, if id == ModId::BlockHighlight { "OUTLINE" } else { "APPEARANCE" });
        if id != ModId::HurtCam {
            cy = ctx.color_row(
                cy,
                if id == ModId::BlockHighlight { "Outline color" } else { "Color" },
                cfg.effects.color,
                cfg.style.chroma,
                cfg.effects.color != def.effects.color || cfg.style.chroma != def.style.chroma,
                id,
                ColorField::Effect,
                true,
            );
        }
        let label = match id {
            ModId::BlockHighlight => "Outline opacity",
            ModId::HurtCam => "Camera shake",
            ModId::DamageTint => "Flash intensity",
            _ => "Glow intensity",
        };
        cy = ctx.slider_row(
            cy,
            label,
            cfg.effects.strength.min(100) as f32 / 100.,
            &format!("{}%", cfg.effects.strength),
            cfg.effects.strength != def.effects.strength,
            id,
            SliderTarget::EffectStrength,
        );
        if id == ModId::BlockHighlight {
            cy = ctx.slider_row(
                cy,
                "Outline width",
                (cfg.effects.outline_width.clamp(1, 8) - 1) as f32 / 7.,
                &cfg.effects.outline_width.to_string(),
                cfg.effects.outline_width != def.effects.outline_width,
                id,
                SliderTarget::OutlineWidth,
            );
            let e = &cfg.effects;
            let d = &def.effects;
            cy = ctx.slider_row(cy, "Center gap", e.outline_gap.min(90) as f32 / 90.,
                &format!("{}%", e.outline_gap), e.outline_gap != d.outline_gap, id, SliderTarget::OutlineGap);
            cy = self.switch(ctx, cy, "Outline aimed face only", BoolField::OutlineTarget);
            if cfg.style.chroma {
                cy = ctx.slider_row(cy, "RGB speed", (e.outline_cycle.clamp(10,300) - 10) as f32 / 290.,
                    &format!("{}%", e.outline_cycle), e.outline_cycle != d.outline_cycle, id, SliderTarget::OutlineCycle);
            }
            cy = self.switch(ctx, cy, "Vertical gradient", BoolField::OutlineGradient);
            if e.outline_gradient {
                cy = ctx.color_row(cy, "Bottom color", e.outline_end, false,
                    e.outline_end != d.outline_end, id, ColorField::OutlineEnd, false);
            }
            cy = ctx.section(cy, "FILL");
            cy = self.switch(ctx, cy, "Fill aimed face only", BoolField::FillTarget);
            cy = self.switch(ctx, cy, "Separate fill color", BoolField::CustomFill);
            if e.custom_fill {
                cy = ctx.color_row(cy, "Fill color", e.fill_color, false,
                    e.fill_color != d.fill_color, id, ColorField::Fill, false);
            }
            cy = ctx.slider_row(
                cy,
                "Fill opacity",
                cfg.effects.fill_opacity.min(100) as f32 / 100.,
                &format!("{}%", cfg.effects.fill_opacity),
                cfg.effects.fill_opacity != def.effects.fill_opacity,
                id,
                SliderTarget::FillOpacity,
            );
        } else if id == ModId::GlintCustomizer {
            cy = ctx.slider_row(
                cy,
                "Scroll speed",
                cfg.effects.glint_speed.min(200) as f32 / 200.,
                &format!("{}%", cfg.effects.glint_speed),
                cfg.effects.glint_speed != def.effects.glint_speed,
                id,
                SliderTarget::GlintSpeed,
            );
        }
        cy
    }

    fn item_physics(&self, ctx: &mut SettingsRowCtx<'_, '_>, mut cy: f32) -> f32 {
        let Self { id, cfg, def } = *self;
        cy = ctx.section(cy, "ROTATION");
        cy = ctx.slider_row(
            cy,
            "Spin speed",
            cfg.items.spin_speed.min(200) as f32 / 200.,
            &format!("{}%", cfg.items.spin_speed),
            cfg.items.spin_speed != def.items.spin_speed,
            id,
            SliderTarget::ItemSpinSpeed,
        );
        cy = self.switch(ctx, cy, "Reverse spin", BoolField::ReverseSpin);
        cy = self.switch(ctx, cy, "Fixed orientation", BoolField::FixedYaw);
        let i = cfg.items;
        if i.item_fixed_yaw {
            cy = ctx.slider_row(cy, "Yaw", (i.item_yaw.clamp(-180,180) as f32 + 180.) / 360.,
                &format!("{}°", i.item_yaw), i.item_yaw != def.items.item_yaw, id, SliderTarget::ItemYaw);
        } else {
            ctx.hidden_slider(SliderTarget::ItemYaw, i.item_yaw != def.items.item_yaw);
        }
        cy = ctx.section(cy, "LANDING");
        cy = self.switch(ctx, cy, "Smooth landing", BoolField::ItemSettle);
        cy = self.switch(ctx, cy, "Bounce on impact", BoolField::ItemBounce);
        if i.bounce {
            cy = ctx.slider_row(cy, "Bounce height", i.bounce_scale() / 2.,
                &format!("{}%", i.item_bounce_height), i.item_bounce_height != def.items.item_bounce_height,
                id, SliderTarget::ItemBounceHeight);
        } else {
            ctx.hidden_slider(SliderTarget::ItemBounceHeight, i.item_bounce_height != def.items.item_bounce_height);
        }
        if i.bounce || i.settle {
            cy = ctx.slider_row(cy, "Landing time", (i.landing_ticks() - 1) as f32 / 11.,
                &format!("{} ticks", i.landing_ticks()), i.landing_ticks() != def.items.landing_ticks(),
                id, SliderTarget::ItemLandTicks);
        } else {
            ctx.hidden_slider(SliderTarget::ItemLandTicks, i.landing_ticks() != def.items.landing_ticks());
        }
        cy
    }

    fn zoom(&self, ctx: &mut SettingsRowCtx<'_, '_>, mut cy: f32) -> f32 {
        let Self { id, cfg, def } = *self;
        cy = ctx.section(cy, "ZOOM");
        cy = ctx.slider_row(
            cy,
            "Zoom amount",
            (cfg.zoom.factor - 2.0) / 6.0,
            &format!("{:.1}×", cfg.zoom.factor),
            (cfg.zoom.factor - def.zoom.factor).abs() > 0.01,
            id,
            SliderTarget::ZoomFactor,
        );
        cy = self.switch(ctx, cy, "Smooth zoom", BoolField::SmoothZoom);
        cy
    }

    fn scoreboard(&self, ctx: &mut SettingsRowCtx<'_, '_>, mut cy: f32) -> f32 {
        cy = ctx.section(cy, "SIDEBAR");
        use crate::details::Field as F;
        cy = self.switch(ctx, cy, "Hide red score numbers", BoolField::ScoreboardHideNumbers);
        if !self.cfg.scoreboard.hide_numbers {
            cy=ctx.choice(cy,self.cfg,F::ScoreAuto,"Hide ordering numbers",&["Off","Auto"]);
        }
        cy=ctx.choice(cy,self.cfg,F::ScoreTitle,"Title",&["Off","On"]);
        if self.cfg.val(F::ScoreTitle)!=0 {cy=ctx.fine(cy,self.id,self.cfg,F::ScoreTitleAlpha,"Title opacity");}
        cy=ctx.choice(cy,self.cfg,F::ScoreCompact,"Empty rows",&["Keep","Collapse"]);
        cy = self.switch(ctx, cy, "Hide scoreboard completely", BoolField::ScoreboardHidden);
        cy
    }

    fn reach_combo(&self, ctx: &mut SettingsRowCtx<'_, '_>, mut cy: f32) -> f32 {
        cy = ctx.section(cy, "DISPLAY");
        cy = self.switch(ctx, cy, "Show hit reach (blocks)", BoolField::ShowReach);
        cy = self.switch(ctx, cy, "Show hit combo streak", BoolField::ShowCombo);
        cy
    }

    fn hud_rows(&self, ctx: &mut SettingsRowCtx<'_, '_>, runtime: &OverlayRuntime, mut cy: f32) -> f32 {
        let Self { id, cfg, def } = *self;
        cy = ctx.section(cy, "SIZE");
        cy = ctx.slider_row(
            cy,
            "Scale",
            (cfg.scale - resize::MIN_SCALE) / (resize::MAX_SCALE - resize::MIN_SCALE),
            &format!("{:.2}×", cfg.scale),
            (cfg.scale - def.scale).abs() > 0.01,
            id,
            SliderTarget::Scale,
        );

        if super::layers::compact(id) {return cy;}
        cy = ctx.section(cy, "BACKGROUND");
        cy = self.switch(ctx, cy, "Show background", BoolField::ShowBg);
        cy = ctx.color_row(
            cy,
            "Background color",
            cfg.style.bg_color,
            false,
            cfg.style.bg_color != def.style.bg_color,
            id,
            ColorField::Background,
            false,
        );
        cy = ctx.slider_row(
            cy,
            "Background opacity",
            (cfg.style.bg_opacity as f32) / 90.0,
            &format!("{}%", cfg.style.bg_opacity),
            cfg.style.bg_opacity != def.style.bg_opacity,
            id,
            SliderTarget::BgOpacity,
        );

        if !matches!(id, ModId::InventoryHud | ModId::PlayerPreview) {
            cy = ctx.section(cy, "TEXT");
            let supports_parts = id.is_readout() || matches!(id, ModId::Fps | ModId::Ping | ModId::Cps | ModId::Clock | ModId::Coordinates);
            let split_colors = supports_parts && cfg.val(crate::details::Field::SplitColors) != 0;
            if supports_parts {
                cy = ctx.choice(cy, cfg, crate::details::Field::SplitColors, "Separate label colors", &["Off","On"]);
            }
            if split_colors {
                cy = ctx.color_row(cy, "Prefix color", cfg.style.prefix_color.unwrap_or(cfg.style.text_color),
                    false, cfg.style.prefix_color.is_some(), id, ColorField::PrefixColor, false);
            }
            cy = ctx.color_row(
                cy,
                if split_colors { "Value color" } else { "Text color" },
                cfg.style.text_color,
                cfg.style.chroma,
                cfg.style.text_color != def.style.text_color || cfg.style.chroma != def.style.chroma,
                id,
                ColorField::TextColor,
                true,
            );
            if split_colors {
                cy = ctx.color_row(cy, "Suffix color", cfg.style.suffix_color.unwrap_or(cfg.style.text_color),
                    false, cfg.style.suffix_color.is_some(), id, ColorField::SuffixColor, false);
            }
            cy = self.switch(ctx, cy, "Text shadow", BoolField::TextShadow);
            cy = ctx.seg_row(
                cy,
                "Font",
                &crate::overlay_state::config::HudStyle::FONT_NAMES,
                cfg.style.font_index(),
                cfg.style.font_index() != def.style.font_index(),
                id,
                SegField::Font,
            );
        }

        studio::advanced(ctx, runtime, id, cfg, cy)
    }
}
