//! Mods window, category filters and card grid.

use super::canvas::LabelRole;
use super::{
    BAD, ColorPicker, ColorTarget, DARK_INK, HitAction, HitRegion, INK, INK_2, INK_3, LINE_2, MENU_H, MENU_PAD,
    MENU_W, OverlayUiState, WHITE, navigation,
};
use super::canvas::Canvas;
use super::icons::{IconKind, draw_icon};
use super::keybinds::render_keybinds_page;
use super::motion::{alpha, ease, mix};
use super::navigation::draw_star;
use super::preferences::render_prefs_page;
use super::profiles::render_profiles_page;
use super::settings::render_mod_settings;
use super::widgets::{theme_rgb, tile};
use crate::overlay_state::{ModCategory, ModId, OverlayPage, OverlayRuntime, OverlayTelemetry, rgb_u8};

/// Shade an existing rounded surface in place, keeping the SDF corner mask and alpha intact.
fn surface_gradient(
    list: &mut crate::quad::UiDrawList, start: usize, y: f32, height: f32,
    top: [f32; 4], bottom: [f32; 4],
) {
    for v in &mut list.vertices[start..] {
        v.color = mix(top, bottom, ((v.pos[1] - y) / height).clamp(0., 1.));
    }
}

pub(super) fn frame_bounds(width: f32, height: f32, dp: f32) -> [f32; 4] {
    let w = ((MENU_W + 166.) * dp).min(width * 0.94 - 2. * MENU_PAD * dp).max(MENU_W * dp);
    let h = MENU_H * dp;
    let inset = (MENU_PAD * dp).round();
    [((width-w)*0.5).round()-inset, ((height-h)*0.5).round()-inset, w+2.*inset, h+2.*inset]
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_mod_menu(
    canvas: &mut Canvas<'_>,
    runtime: &mut OverlayRuntime,
    ui: &mut OverlayUiState,
    tel: &OverlayTelemetry,
    screen_width_px: f32,
    screen_height_px: f32,
    mouse_x: f32,
    mouse_y: f32,
    dp: f32,
) {
    let accent = runtime.store.accent_rgba(1.0);
    let modern = canvas.modern_menu;
    let glass = canvas.glass;
    let light_menu = canvas.light;

    // Display the grid behind the picker without changing the saved colors or active page.
    let preview_grid = runtime.color_picker.as_ref().is_some_and(ColorPicker::previews_grid);
    let (page, settings) =
        if preview_grid { (OverlayPage::Mods, None) } else { (runtime.page, runtime.active_mod_settings) };
    let (mouse_x, mouse_y) = if preview_grid { (-1., -1.) } else { (mouse_x, mouse_y) };
    let background = theme_rgb(runtime, ColorTarget::MenuBackground);
    // The full-screen hit sits behind the frame and every interactive control.
    ui.hits.push(HitRegion { x: 0., y: 0., w: screen_width_px, h: screen_height_px, action: HitAction::ScrimClose });

    let catalog = runtime.store.prefs.catalog_layout();
    let bounds = frame_bounds(screen_width_px,screen_height_px,dp);
    let [frame_left, frame_top, frame_width, frame_height] = bounds;
    let inset = (MENU_PAD * dp).round();
    let menu_left = frame_left + inset;
    let menu_top = frame_top + inset;
    let menu_width = frame_width - 2. * inset;
    let menu_height = frame_height - 2. * inset;
    let theme=super::native::Theme::new(runtime);
    let wide=runtime.store.prefs.wide_sidebar();
    let rail = if catalog && !wide { super::native::rail_width(runtime,frame_height) } else { 207. * dp + inset };
    let stroke = dp.round().max(1.);
    let radius = if modern { canvas.metrics.radius(18.) * dp } else { 0. };
    canvas.shadow(bounds, radius, 38. * dp, if glass { 0.095 } else if modern { 0.32 } else { 0.55 });
    canvas.push_solid(|d| {
        let start = d.vertices.len();
        let base = rgb_u8(background, 0.81);
        d.push_rounded_rect(frame_left, frame_top, frame_width, frame_height, radius, base);
        if glass {
            let panel = runtime.store.prefs.glass_opacity as f32 * 0.01;
            let opacity = 0.36 + panel * 0.37 + if light_menu {0.09} else {0.};
            let tint = alpha(base, opacity);
            let light = runtime.store.prefs.light_menu();
            let top = alpha(mix(tint,WHITE, if light {0.03} else {0.017}),opacity);
            surface_gradient(d, start, frame_top, frame_height, top, tint);
            let reflection = if light { DARK_INK } else { WHITE };
            let [dx,dy] = ui.motion.glass_offset([
                ((mouse_x-frame_left)/frame_width-0.5).clamp(-0.5,0.5),
                ((mouse_y-frame_top)/frame_height-0.5).clamp(-0.5,0.5)
            ],runtime.store.prefs.reduce_motion);
            // Broad low-alpha pools below every control. No continuous animation when idle.
            let center = [frame_left+frame_width*(0.30+0.10*dx),frame_top+frame_height*(0.12+0.13*dy)];
            d.push_clipped_glow(center,frame_height*0.81,bounds,radius,alpha(reflection,0.028+0.025*(1.-opacity)));
            let lower = [frame_left+frame_width*(0.77-0.04*dx),frame_top+frame_height*(0.92-0.09*dy)];
            d.push_clipped_glow(lower,frame_height*0.75,bounds,radius,alpha(reflection,0.023));
        } else if catalog {
            let surface=theme.base;
            surface_gradient(d, start, frame_top, frame_height, surface, surface);
        } else if modern {
            // Busy scenes need a little more contrast when the dimmer is off.
            let extra = if runtime.store.prefs.dim_backdrop { 0. } else { 0.10 };
            let standard = background == crate::overlay_state::DEFAULT_MENU_BG;
            let surface = if standard { [0.163, 0.192, 0.244, 1.] } else { base };
            let top = alpha(mix(surface, accent, if standard { 0.055 } else { 0.035 }), 0.81 + extra);
            let bottom = alpha(mix(surface, WHITE, if standard { 0.012 } else { 0.02 }), 0.84 + extra);
            surface_gradient(d, start, frame_top, frame_height, top, bottom);
        }
        let sidebar = if catalog {theme.sidebar} else if modern { mix([0.24, 0.27, 0.34, 1.], accent, 0.065) } else { DARK_INK };

        d.push_rounded_rect_corners(
            frame_left, frame_top, rail, frame_height, radius,
            true, false, false, true, alpha(sidebar, if glass {0.62} else if catalog {1.} else if modern { 0.24 } else { 0.32 }),
        );
        // The rail has to read as its own plane. A near-invisible seam lets the
        // two halves merge into one sheet, so give it a shadow the eye can catch.
        // INK is the pale foreground; the falloff has to be drawn with DARK_INK.
        let seam = if glass { alpha(if light_menu { DARK_INK } else { INK }, 0.10) } else if modern { alpha(INK, 0.07) } else { LINE_2 };
        d.push_rect(frame_left + rail, frame_top, dp.max(1.), frame_height, seam);
        if glass || modern {
            // Fall off across x, not y: a flat band reads as a second border.
            let depth = (10. * dp).round().max(2.);
            let x0 = frame_left + rail + dp.max(1.);
            let start = d.vertices.len();
            d.push_rect(x0, frame_top, depth, frame_height, alpha(DARK_INK, 0.));
            let peak = if light_menu { 0.045 } else { 0.14 };
            for v in &mut d.vertices[start..] {
                let t = ((v.pos[0] - x0) / depth).clamp(0., 1.);
                v.color = alpha(DARK_INK, peak * (1. - t).powi(2));
            }
        }
        if !modern {
            d.push_border(frame_left, frame_top, frame_width, frame_height, stroke, alpha(INK, 0.18));
        }
    });
    canvas.accent_frame(bounds, radius, runtime);
    ui.hits.push(HitRegion { x: frame_left, y: frame_top, w: frame_width, h: frame_height, action: HitAction::ModalConsume });
    // Lift the whole header while keeping the window centred and preserving the bottom inset.
    let menu_bottom = menu_top + menu_height;
    let menu_top = menu_top - (10. * dp).round();
    let grid = page == OverlayPage::Mods && settings.is_none();
    if catalog && wide {
        super::catalog::sidebar(canvas, runtime, ui, tel, page, [menu_left, menu_top], [mouse_x, mouse_y], dp, preview_grid);
    } else if catalog {
        super::native::catalog_rail(canvas, ui, runtime, tel, bounds, [mouse_x, mouse_y]);
    } else {
        navigation::sidebar(canvas, ui, page, [menu_left, menu_top], [mouse_x, mouse_y], dp, accent);
    }
    let content_left = frame_left + rail + inset;
    let content_width = menu_left + menu_width - content_left;
    let gap = 12. * dp;
    let side = 40. * dp;
    let button_radius = canvas.metrics.radius(if grid && glass {11.} else {10.}) * dp;
    let button_y = menu_top + (51. * dp - side) * 0.5;
    let exit_x = content_left + content_width - side;
    if !grid {
        let back = HitRegion {
            x: content_left, y: button_y, w: side, h: side,
            action: if settings.is_some() { HitAction::BackToMods } else { HitAction::NavPage(OverlayPage::Mods) },
        };
        let over = back.contains(mouse_x, mouse_y);
        let emphasis = ui.motion.toolbar_hover(0, over);
        let tint = super::catalog::accent(runtime);
        if modern && emphasis > 0.005 {
            canvas.push_solid(|d| d.push_rounded_rect(back.x, back.y, side, side, button_radius, alpha(tint, 0.14 * emphasis)));
        }
        draw_icon(canvas, IconKind::Back, back.x + back.w * 0.5, back.y + side * 0.5, 21. * dp, mix(INK, tint, emphasis));
        let left = back.x + back.w + 6. * dp;
        ui.hits.push(back);
        if let Some(id) = settings {
            super::settings::render_mod_header(
                canvas, runtime, ui, id, [left, button_y, exit_x - gap - left, side], [mouse_x, mouse_y], dp,
            );
        } else {
            let name = match page {
                OverlayPage::Mods => "Mods",
                OverlayPage::Radio => "Radio",
            OverlayPage::Wardrobe => "Wardrobe",
                OverlayPage::Preferences => "Preferences",
                OverlayPage::Profiles => "Profiles",
                OverlayPage::Keybinds => "Keybinds",
            };
            let size = super::tokens::TITLE * dp;
            if modern {
                canvas.label(left, button_y + (side-size)*0.5, size, LabelRole::Title, name, WHITE);
            } else {
                canvas.text(left, button_y + (side-size)*0.5, size, true, false, name, WHITE, true);
            }
            if page==OverlayPage::Radio{
                let start=left+102.*dp;
                super::radio::header(canvas,runtime,ui,[start,button_y,exit_x-gap-start,side],[mouse_x,mouse_y],dp);
            }
            if page == OverlayPage::Preferences || ui.previewing_defaults {
                super::preferences::preview_button(canvas, ui, runtime,
                    [exit_x - gap, button_y + side * 0.5], [mouse_x, mouse_y], dp);
            }
        }
        if !glass {
            canvas.push_solid(|d| d.push_rect(content_left, menu_top + 62. * dp, content_width, dp.max(1.), if modern { super::LINE } else { LINE_2 }));
        }
    }

    {
        let x = exit_x;
        let over = mouse_x >= x && mouse_x < x + side && mouse_y >= button_y && mouse_y < button_y + side;
        let hover = ui.motion.toolbar_hover(1, over);
        if !modern {
            tile(canvas, x, button_y, side, side, dp, over, false);
        } else if glass {
            if hover>0.005 {
                canvas.push_solid(|d|d.push_rounded_rect(x,button_y,side,side,button_radius,alpha(BAD,0.16*hover)));
            }
        } else {
            let ink = if canvas.light { DARK_INK } else { WHITE };
            canvas.push_solid(|d| {
                d.push_rounded_rect(x, button_y, side, side, button_radius,
                    mix(alpha(ink, 0.042), alpha(BAD, 0.16), hover));
                d.push_rounded_border(x, button_y, side, side, button_radius, false,
                    mix(alpha(ink, 0.10), alpha(BAD, 0.27), hover));
            });
        }
        draw_icon(
            canvas,
            IconKind::Close,
            x + side * 0.5,
            button_y + side * 0.5,
            20. * dp,
            mix(INK, BAD, hover),
        );
        ui.hits.push(HitRegion { x, y: button_y, w: side, h: side, action: HitAction::CloseMenu });
    }

    let mut page_top = menu_top + 72. * dp;
    if grid && catalog {
        // Align the gap below the controls to the card gutters. Keep the
        // toolbar itself fixed so scrolling never moves a click target.
        let density = runtime.store.prefs.menu_density.clamp(-1,1) as f32;
        let gutter = (13. + 3. * density) * dp;
        page_top = (button_y + side + gutter).round();
        super::catalog::header(canvas, runtime, ui, tel, [content_left, menu_top, exit_x-gap-content_left], [mouse_x,mouse_y], dp,preview_grid);
    } else if grid {
        let query = if preview_grid { "" } else { runtime.search_query.as_str() };
        let focus = ui.motion.focus;
        let expanded = if query.is_empty() { focus } else { 1. };
        let search_w = side + 176. * dp * expanded;
        let search_x = exit_x - 8. * dp - search_w;
        let search_h = side;
        let mid = button_y + search_h * 0.5;
        let search = HitRegion { x: search_x, y: button_y, w: search_w, h: search_h, action: HitAction::FocusSearch };
        let over = search.contains(mouse_x, mouse_y);
        if !query.is_empty() {
            tile(canvas, search_x, button_y, search_w, search_h, dp, over, runtime.search_focused);
        }
        let icon = if over || runtime.search_focused { WHITE } else { INK_2 };
        draw_icon(canvas, IconKind::Search, search_x + side * 0.5, mid, 20. * dp, icon);
        ui.hits.push(search);
        let left = search_x + 36. * dp;
        let px = 14. * dp;
        let right = search_x + search_w;
        if !query.is_empty() {
            draw_icon(canvas, IconKind::Close, right - 19. * dp, mid, 16. * dp, INK);
            ui.hits.push(HitRegion::new(
                [right - search_h, button_y, search_h, search_h],
                HitAction::ClearSearch,
            ));
        }
        let mut query = query;
        let smooth = modern || !query.is_ascii();
        while !query.is_empty() && canvas.measure(px, false, smooth, query) > right - search_h - left {
            query = &query[query.chars().next().unwrap().len_utf8()..];
        }
        let tw = canvas.text(left, mid - px * 0.5, px, false, smooth, query, INK, !modern);
        if runtime.search_focused && expanded > 0.15 && tel.elapsed_secs.fract() < 0.58 {
            canvas.push_solid(|d| d.push_rect(left + tw, mid - 10. * dp, 2. * dp, 20. * dp, WHITE));
        }
        navigation::categories(
            canvas,
            runtime,
            ui,
            [content_left, menu_top, search_x - content_left - gap],
            [mouse_x, mouse_y],
            dp,
            preview_grid,
            &tel.server_host,
        );
    }

    // Keep the frame, sidebar and toolbar fixed while the content changes.
    let animate_pages=catalog && !preview_grid && runtime.color_picker.is_none() && !runtime.store.prefs.reduce_motion;
    let slide=if animate_pages {
        ui.pages.begin(runtime,tel.elapsed_secs,[content_left,menu_top+50.*dp,content_width,menu_bottom],dp,ui.motion.layout_dt())
    } else {
        ui.pages.reset();
        Default::default()
    };
    let mouse_x=mouse_x-slide.offset;
    let page_hit_start=ui.hits.len();
    let page_layer=canvas.batches.batches.len();
    if animate_pages {
        canvas.batches.batches.push((crate::screens::ScreenTexture::Solid,crate::quad::UiDrawList::new().into()));
    }
    // Move the filters with the catalog. Keep a stable viewport for the page slide.
    if grid && catalog && !runtime.store.prefs.categories_in_sidebar() {
        navigation::categories(canvas, runtime, ui, [content_left, menu_top+50.*dp, content_width],
            [mouse_x,mouse_y], dp, preview_grid, &tel.server_host);
        page_top = (menu_top + 104.*dp).ceil();
    }
    // Full-width pages share one surface for their controls.
    // The title and keybind remain in the regular fixed header.
    let grouped = settings.filter(|&id| super::settings::grouped(canvas, id,ui.grouped_settings) && !super::settings::status_only(id)
        && !(ui.grouped_settings && super::settings::filterable(id)));
    let layer = canvas.batches.batches.len();
    let group_top = page_top;
    if grouped.is_some() {
        // Reserve the backing layer now. Otherwise the label can merge into the
        // preceding header text batch and be covered by the panel drawn later.
        canvas.batches.batches.push((crate::screens::ScreenTexture::Solid, crate::quad::UiDrawList::new().into()));
        page_top += 12. * dp;
    }
    // Scrollable Page Viewport
    let inset = if grouped.is_some() { 20. * dp } else { 0. };
    let page_x = content_left + inset;
    let page_w = content_width - 2. * inset;
    let page_bottom = if page == OverlayPage::Preferences && settings.is_none() {
        // Keep appearance controls fixed and outside the scrolling settings viewport.
        super::native::appearance(canvas, ui, runtime, [content_left, menu_left + menu_width, menu_bottom], [mouse_x,mouse_y], dp);
        menu_bottom - 74. * dp
    } else if grid && catalog {
        menu_bottom + 5. * dp
    } else { menu_bottom };
    let page_h = (page_bottom - page_top).max(60.0);
    ui.scroll_area = Some([page_x, page_top, page_w, page_h]);
    canvas.clip_y = Some((page_top, page_bottom));

    let content_hit_start = ui.hits.len();
    let content_mark = canvas.vertex_mark();
    let content_h = match (page, settings) {
        (OverlayPage::Mods, None) => {
            render_mods_grid(canvas, runtime, ui, tel, page_x, page_top, page_w, page_bottom, mouse_x, mouse_y, dp)
        }
        (OverlayPage::Mods, Some(mod_id)) => render_mod_settings(
            canvas,
            runtime,
            ui,
            tel,
            mod_id,
            page_x,
            page_top,
            page_w,
            page_bottom,
            mouse_x,
            mouse_y,
            dp,
        ),
        (OverlayPage::Radio, _) => {super::radio::draw(canvas,runtime,ui,[page_x,page_top,page_w,page_h],[mouse_x,mouse_y],dp);page_h}
        (OverlayPage::Wardrobe, _) => {
            super::wardrobe::draw(canvas, runtime, ui, tel, [page_x,page_top,page_w,page_h], [mouse_x,mouse_y], dp);
            page_h
        }
        (OverlayPage::Profiles, _) => {
            render_profiles_page(canvas, runtime, ui, page_x, page_top, page_w, page_bottom, mouse_x, mouse_y, dp)
        }
        (OverlayPage::Keybinds, _) => {
            render_keybinds_page(canvas, runtime, ui, page_x, page_top, page_w, page_bottom, mouse_x, mouse_y, dp)
        }
        (OverlayPage::Preferences, _) => {
            render_prefs_page(canvas, runtime, ui, page_x, page_top, page_w, page_bottom, mouse_x, mouse_y, dp)
        }
    };

    let mut grid_blur = None;
    if settings.is_none() {
        // Match the drawn scroll position even during wheel easing. Whole-row
        // layouts get a narrow edge so their last label stays legible.
        let offset = if !grid { runtime.scroll_y } else if preview_grid { 0. } else { ui.motion.grid_scroll };
        let depth = 36.;
        let top_depth = if grid && catalog { 10. } else { depth };
        if let Some(pass) = canvas.fade_scroll_edges(content_mark, [page_top, page_bottom],
            offset, content_h-page_h, [top_depth * dp, depth * dp], Some(&mut ui.catalog_fades))
        {
            // The opening fade changes every vertex's alpha. Keep those batches
            // editable so animation doesn't have to copy frozen geometry.
            if animate_pages && grid && !ui.pages.active && ui.motion.open == 1. {
                if ui.defer_catalog_blur {
                    ui.catalog_blur = Some(pass);
                } else {
                    grid_blur = Some(pass);
                }
            } else {
                pass.expand(&mut canvas.batches);
            }
        }
    }

    ui.pages.filter_grid(grid_blur, &mut canvas.batches, page_layer);

    // Fade the new page in place so clickable rows stay under the pointer.
    if !grid && canvas.modern_menu {
        ui.motion.reveal_content(canvas, content_mark, page_top, page_h);
    } else if !catalog && !grid && ui.motion.page < 0.999 {
        canvas.modulate_since(content_mark, |_| 0.56 + 0.44 * ui.motion.page);
    }
    if grouped.is_some() {
        let radius = canvas.metrics.radius(super::tokens::PANEL) * dp;
        let panel = &mut canvas.batches.batches[layer].1;
        let height = (page_top - group_top) + (content_h + 9. * dp).min(page_h);
        let edge = if canvas.light { DARK_INK } else { INK };
        panel.push_rounded_rect(content_left, group_top, content_width, height, radius,
            alpha(theme.card, if glass { 0.86 } else { 1. }));
        panel.push_rounded_border(content_left, group_top, content_width, height, radius, false, alpha(edge, 0.10));
    }
    // Scrollable controls must never intercept clicks on the fixed header.
    for hit in &mut ui.hits[content_hit_start..] {
        let end = (hit.y + hit.h).min(page_bottom);
        hit.y = hit.y.max(page_top);
        hit.h = (end - hit.y).max(0.);
    }
    ui.hits.retain(|hit| hit.h > 0.);
    canvas.clip_y = None;
    ui.max_scroll_y = (content_h - page_h).max(0.0);
    if !preview_grid {
        runtime.scroll_y = runtime.scroll_y.clamp(0.0, ui.max_scroll_y);
    }

    // After expansion, the newly measured content height is available. The next
    // frame draws and hit-tests the same scroll position, even on a short window.
    if !preview_grid && let Some(id)=runtime.studio.reveal_end.take()
        && settings==Some(id) && ui.grouped_settings && runtime.option_search.is_empty() {
        if ui.motion.sections.moving {runtime.studio.reveal_end=Some(id);}
        let delta=ui.max_scroll_y-runtime.scroll_y;
        if delta>0.5 {
            runtime.scroll_y+=delta*ui.motion.reveal_step();
            if ui.max_scroll_y-runtime.scroll_y>0.5 {runtime.studio.reveal_end=Some(id);}
            else {runtime.scroll_y=ui.max_scroll_y;}
        }
    }
    // Sleek vertical scrollbar thumb when content overflows
    if ui.max_scroll_y > 1.0 {
        let track_x = (content_left + content_width + 8. * dp).round();
        let thumb_h = ((page_h / content_h) * page_h).clamp(28.0 * dp, page_h);
        let frac = (if grid { ui.motion.grid_scroll } else { runtime.scroll_y } / ui.max_scroll_y).clamp(0., 1.);
        let thumb_y = page_top + frac * (page_h - thumb_h);
        let ink = if canvas.light { DARK_INK } else { INK };
        let stroke = (2.4 * dp).round().max(2.);
        canvas.push_solid(|d| {
            d.push_rounded_rect(track_x, page_top, stroke, page_h, stroke * 0.5, alpha(ink, 0.06));
            d.push_rounded_rect(track_x, thumb_y.round(), stroke, thumb_h.round(), stroke * 0.5, alpha(ink, 0.29));
        });
    }
    if animate_pages {
        ui.pages.paint(&mut canvas.batches,page_layer,&mut ui.hits[page_hit_start..],slide,ui.catalog_blur);
        if ui.pages.active {
            ui.hits.retain(|r|r.w>0.);
        }
    }
}

// Searchable controls share the exact row captions used by the settings renderer.
pub(super) fn setting_index(id: ModId) -> &'static [(&'static str, &'static str)] {
    static INDEX: std::sync::LazyLock<Vec<Vec<(&'static str, &'static str)>>> = std::sync::LazyLock::new(|| {
        ModId::ALL
            .into_iter()
            .map(|id| {
                let mut rows = mod_options(id).to_vec();
                if super::instruments::visibility_controls(id) {
                    rows.extend([
                        ("Show in", "multiplayer singleplayer"),
                        ("Hide with F3", "debug"),
                        ("Hide while chatting", "chat visibility"),
                    ]);
                }
                rows
            })
            .collect()
    });
    &INDEX[id as usize]
}

fn mod_options(id: ModId) -> &'static [(&'static str, &'static str)] {
    use ModId::*;
    match id {
        TimeChanger => &[("Sky", "time"), ("Hour", "custom time"), ("Minute", "custom time")],
        WeatherChanger => &[("Sky", "weather"), ("Intensity", "rain snow")],
        Fullbright => &[
            ("Brightness", "brightness"),
            ("Fade time", "lightfade"),
            ("Only at night", "nightonly"),
        ],
        Speed => &[
            ("Units", "speedunit"),
            ("Decimals", "precision"),
            ("Include vertical speed", "withvertical"),
            ("Show vertical speed", "showvelocity"),
            ("Smoothing", "speedsmooth"),
            ("Hide when stationary", "idlehidden"),
            ("Text size", "font"),
            ("Scale", "size"),
            ("Text color", "colour"),
            ("Show background", "plate"),
        ],
        Direction => &[
            ("Compass strip", "compassstrip"),
            ("Compass labels", "compassshort"),
            ("Directions", "compasseight"),
            ("Show bearing", "bearing"),
            ("Show axis", "axis"),
            ("Text size", "font"),
            ("Scale", "size"),
            ("Text color", "colour"),
            ("Show background", "plate"),
        ],
        Biome => &[
            ("Show dimension", "dimensionlabel"),
            ("Show biome ID", "biomenumber"),
            ("Text size", "font"),
            ("Scale", "size"),
            ("Text color", "colour"),
            ("Show background", "plate"),
        ],
        WorldClock => &[
            ("Time format", "worldformat"),
            ("Show world day", "daycount"),
            ("Show moon phase", "moonphase"),
            ("Text size", "font"),
            ("Scale", "size"),
            ("Text color", "colour"),
            ("Show background", "plate"),
        ],
        SessionTime => &[
            ("Timer style", "timerformat"),
            ("Show seconds", "timerseconds"),
            ("Session reminder", "timerlimit"),
            ("Text size", "font"),
            ("Scale", "size"),
            ("Text color", "colour"),
            ("Show background", "plate"),
        ],
        HealthHud => &[
            ("Health bar", "meter"),
            ("Units", "heartunits"),
            ("Show maximum", "showmax"),
            ("Show absorption", "absorption"),
            ("Warn below", "healthalert"),
            ("Hide at full health", "onlydamaged"),
            ("Text size", "font"),
            ("Scale", "size"),
            ("Text color", "colour"),
            ("Show background", "plate"),
        ],
        Saturation => &[
            ("Saturation bar", "meter"),
            ("Show hunger", "showfood"),
            ("Decimals", "precision"),
            ("Warn below", "foodalert"),
            ("Text size", "font"),
            ("Scale", "size"),
            ("Text color", "colour"),
            ("Show background", "plate"),
        ],
        FrameTime => &[
            ("Frame history", "framechart"),
            ("Sample window", "framewindow"),
            ("Show worst frame", "worstframe"),
            ("Decimals", "precision"),
            ("Warn above", "framealert"),
            ("Text size", "font"),
            ("Scale", "size"),
            ("Text color", "colour"),
            ("Show background", "plate"),
        ],
        Coordinates => &[
            ("Show facing direction", "направление"),
            ("Decimals", "точность координат"),
            ("Coordinate space", "coorddimension"),
            ("Show Y", "coordy"),
            ("Label axes", "coordaxes"),
            ("Show yaw", "coordyaw"),
            ("Show biome", "coordbiome"),
        ],
        Cps => &[
            ("Show label", "подпись"),
            ("Format", "mouse button"),
            ("Layout", "vertical"),
            ("Separator", "clickdivider"),
            ("Hide when idle", "idlehidden"),
        ],
        Clock => &[
            ("Show seconds", "секунды"),
            ("Format", "формат времени"),
            ("Time offset", "clockoffset"),
            ("Pad 12-hour time", "clockpad"),
        ],
        Fps => &[
            ("Show label", "подпись"),
            ("Warn below", "warning"),
            ("Update interval", "refresh"),
            ("Statistics", "average 1% low"),
            ("Hide above", "hidefast"),
        ],
        Ping => &[
            ("Show label", "подпись"),
            ("Warn above", "latency"),
            ("Update interval", "refresh"),
            ("Hide when unavailable", "hideunknown"),
        ],
        ReachCombo => &[
            ("Show hit reach (blocks)", "distance"),
            ("Show hit combo streak", "combo"),
            ("Hit display time", "reachseconds"),
            ("Distance precision", "reachdecimals"),
            ("Minimum combo", "minimumcombo"),
            ("Hide when idle", "idlehidden"),
        ],
        ArmorStatus => &[
            ("Show durability percent", "durability"),
            ("Equipment", "icons"),
            ("Durability bars", "armor"),
            ("Held item", "hand"),
            ("Hide undamaged items", "hidefullarmor"),
            ("Reverse armor order", "armorreverse"),
        ],
        PotionEffects => &[
            ("Effect icons", "buffs"),
            ("Sort by", "duration"),
            ("Order", "reverse"),
            ("Pulse below", "warning"),
            ("Maximum effects", "effectlimit"),
            ("Show effect levels", "effectlevel"),
            ("Show duration", "effecttime"),
        ],
        ConfirmDisconnect => &[
            ("Singleplayer", "confirmsingle"),
            ("Multiplayer", "confirmmulti"),
            ("Confirmation window", "confirmseconds"),
        ],
        ScrollableTooltips => &[
            ("Lines per notch", "scrolllines"),
            ("Reverse scrolling", "reversescroll"),
        ],
        Crosshair => &[
            ("Gap", "зазор"),
            ("Thickness", "толщина"),
            ("Outline", "обводка"),
            ("Center dot", "точка в центре"),
            ("Size", "размер прицела"),
            ("Shape", "форма прицела"),
            ("Opacity", "прозрачность прицела"),
            ("Color", "цвет прицела"),
        ],
        ItemPhysics => &[
            ("Spin speed", "скорость вращения"),
            ("Smooth landing", "плавная посадка"),
            ("Bounce on impact", "отскок"),
            ("Reverse spin", "обратное вращение"),
            ("Fixed orientation", "фиксированный угол"),
            ("Yaw", "поворот предмета"),
            ("Landing time", "время приземления"),
            ("Bounce height", "высота отскока"),
        ],
        BlockHighlight => &[
            ("Outline width", "толщина контура"),
            ("Outline opacity", "прозрачность контура"),
            ("Fill opacity", "прозрачность заливки"),
            ("Center gap", "разрыв контура"),
            ("Vertical gradient", "градиент"),
            ("Bottom color", "нижний цвет"),
            ("Outline color", "цвет контура"),
            ("Separate fill color", "отдельный цвет заливки"),
            ("Fill color", "цвет заливки"),
            ("Outline aimed face only", "контур грани"),
            ("Fill aimed face only", "заливка грани"),
            ("RGB speed", "скорость rgb"),
        ],
        Keystrokes => &[
            ("Show mouse buttons", "кнопки мыши"),
            ("Show space bar", "пробел"),
            ("Pressed key color", "цвет нажатия"),
            ("Show CPS on mouse buttons", "клики мыши"),
        ],

        CameraTweaks => &[
            ("Distance", "расстояние"),
            ("Shoulder offset", "смещение плеча"),
            ("Height", "высота камеры"),
            ("Smooth return", "плавный возврат"),
        ],
        ColorCorrection => &[
            ("Contrast", "контраст"),
            ("Temperature", "температура"),
            ("Saturation", "насыщенность"),
        ],
        Hotbar => &[
            ("Selection animation", "анимация выбора"),
            ("Selected slot", "выбранный слот"),
        ],
        Nametags => &[
            ("Name size", "размер имени"),
            ("Lettering", "начертание"),
            ("Plate color", "цвет таблички"),
        ],
        ChatTweaks => &[
            ("Timestamps", "метки времени"),
            ("Group repeated messages", "повторы сообщений"),
        ],
        Particles => &[
            ("Particle density", "плотность частиц"),
            ("Particle size", "размер частиц"),
        ],
        LowFire => &[("Fire height", "высота огня")],
        MotionBlur | GuiBlur => &[("Blur strength", "сила размытия")],
        WavyCapes => &[
            ("Wave strength", "сила волны"),
            ("Wave speed", "скорость волн"),
            ("Cape lift", "подъём плаща"),
            ("Side wind", "боковой ветер"),
        ],
        SkinLayers => &[("Layer depth", "глубина слоя")],
        _ => &[],
    }
}

/// Keep the visible term when a search has a mod qualifier ("Zoom: smooth").
pub(super) fn option_term<'a>(query: &'a str, name: &str) -> &'a str {
    let q = query.trim();
    if q.get(..name.len()).is_some_and(|s| s.eq_ignore_ascii_case(name)) {
        let term = q[name.len()..].trim_start_matches([' ', '/', ':', '>']);
        if !term.is_empty() {
            return term;
        }
    }
    q
}

pub(super) fn setting_match(id: ModId, query: &str) -> Option<&'static str> {
    if query.len() < 2 {
        return None;
    }
    let q = query
        .strip_prefix(&id.meta().name.to_ascii_lowercase())
        .unwrap_or(query)
        .trim_start_matches([' ', '/', ':', '>']);
    if q.is_empty() {
        return None;
    }
    let entries = setting_index(id);
    entries
        .iter()
        .find(|(en, ru)| en.eq_ignore_ascii_case(q) || *ru == q)
        .or_else(|| {
            entries
                .iter()
                .find(|(en, ru)| q.chars().count() >= 3 && (en.to_ascii_lowercase().contains(q) || ru.contains(q)))
        })
        .map(|pair| pair.0)
}

pub(super) fn visible_match(rt: &OverlayRuntime, id: ModId) -> Option<&'static str> {
    use crate::overlay_state::CrosshairStyle::*;
    let query = rt.search_query.trim().to_lowercase();
    // A mod-name search such as "particle" is not a request for the first
    // partially matching setting ("Particle density").
    if query.is_empty() || id.meta().name.to_ascii_lowercase().contains(&query) {
        return None;
    }
    let target = setting_match(id, &query)?;
    let c=rt.store.profile().get(id);
    if (id==ModId::TimeChanger && c.mode!=4 && matches!(target,"Hour"|"Minute")) ||
        (id==ModId::WeatherChanger && c.mode==0 && target=="Intensity"){return Some("Sky");}
    if id == ModId::Crosshair {
        let shape = rt.store.profile().get(id).reticle.style;
        let hidden = match target {
            "Gap" => shape != Plus,
            "Thickness" | "Center dot" => !matches!(shape, Plus | Circle),
            "Outline" => matches!(shape, Png | Pixels),
            "Color" => shape == Png,
            _ => false,
        };
        if hidden {
            return Some("Shape");
        }
    }
    Some(target)
}

pub(super) fn matches_query(id: ModId, query: &str) -> bool {
    if query.is_empty() { return true; }
    static INDEX: std::sync::LazyLock<[[String; 3]; ModId::ALL.len()]> =
        std::sync::LazyLock::new(|| ModId::ALL.map(|id| {
            let meta = id.meta();
            [meta.name, meta.desc, super::catalog::labels(id).0].map(str::to_ascii_lowercase)
        }));
    id.search_haystack().contains(query)
        || super::catalog::labels(id).1.contains(query)
        || INDEX[id as usize].iter().any(|field| field.contains(query))
        || setting_match(id,query).is_some()
}

pub(super) fn filtered_mods<'a>(
    rt: &'a OverlayRuntime,
    category: ModCategory,
    query: &'a str,
    host: &'a str,
) -> impl Iterator<Item = ModId> + 'a {
    ModId::ALL.into_iter().filter(move |&id| category.matches(id, rt, host) && matches_query(id, query))
}

pub(super) fn ordered_mods(rt:&OverlayRuntime, category:ModCategory, query:&str,host:&str)->Vec<ModId>{
    let mut list:Vec<_>=filtered_mods(rt,category,query,host).collect();
    if !rt.store.prefs.card_order.is_empty() {
        let mut rank = [usize::MAX; ModId::ALL.len()];
        for (i,id) in rt.store.prefs.card_order.iter().enumerate() { rank[*id as usize] = i; }
        list.sort_by_key(|m|rank[*m as usize]);
    }
    if !query.is_empty() { list.sort_by_key(|id| (!id.meta().name.to_ascii_lowercase().starts_with(query),setting_match(*id,query).is_none())); }
    list.sort_by_key(|m| !rt.store.prefs.favorites.contains(m));
    if rt.store.prefs.catalog_layout() {
        // Keep the best search match first, then group the remaining matches by kind.
        let hud_first=!query.is_empty() && list.first().is_some_and(|id|id.meta().is_hud);
        list.sort_by_key(|id|id.meta().is_hud!=hud_first);
    }
    list
}

pub(super) fn bar_ink(fill: [f32; 4], _light: [f32; 4]) -> [f32; 4] {
    super::catalog::on_fill(fill)
}

// Both the mod browser and the HUD chooser use the profile's accent and card colors.
pub(super) fn card_surface(
    canvas: &mut Canvas<'_>,
    [cx, cy, width, body_h, bar_h]: [f32; 5],
    dp: f32,
    card: [f32; 4],
    accent: [f32; 4],
    [hover, level]: [f32; 2],
    over_bar: bool,
) -> [f32; 4] {
    if canvas.glass {
        let color = mix(card, accent, 0.17 * level + 0.045 * hover);
        let edge = mix(INK, accent, 0.46 * level);
        let body = alpha(color, 0.29 + hover * 0.16);
        let strip = alpha(mix(card, accent, 0.55 * level), 0.36 + level * 0.18);
        let strip = mix(strip, alpha(WHITE,0.64), if over_bar {0.12} else {0.02});
        let radius = 12. * dp;
        canvas.push_solid(|d| {
            let start = d.vertices.len();
            d.push_rounded_rect_corners(cx, cy, width, body_h, radius, true, true, false, false, body);
            surface_gradient(d, start, cy, body_h, mix(body, alpha(WHITE,0.5), 0.108 + hover*0.10), body);
            d.push_rounded_rect_corners(cx, cy+body_h, width, bar_h, radius, false, false, true, true, strip);
            d.push_rect(cx,cy+body_h,width,dp.max(1.),alpha(edge,0.11 + level*0.18));
            let rim = d.vertices.len();
            d.push_rounded_border(cx,cy,width,body_h+bar_h,radius,false,edge);
            surface_gradient(d,rim,cy,body_h+bar_h,
                alpha(edge,0.26+0.22*level+hover*0.39),alpha(edge,0.12+0.12*level+hover*0.23));
        });
        return mix(INK_2,WHITE,0.35+0.65*level.max(hover));
    }
    let bg = mix(card, alpha(mix(card, WHITE, 0.065), 0.82), hover);
    let edge = alpha(mix(INK, accent, hover * 0.55), 0.15 + 0.55 * hover);
    let bar = mix([0.19, 0.215, 0.26, 0.74], mix(accent, DARK_INK, 0.10), level);
    let bar = mix(bar, WHITE, if over_bar { 0.11 } else { 0.035 * hover });
    let modern = canvas.modern_menu;
    canvas.push_solid(|d| {
        if modern {
            let radius = 13. * dp;
            let start = d.vertices.len();
            d.push_rounded_rect_corners(cx, cy, width, body_h, radius, true, true, false, false, bg);
            let face = alpha(mix(bg, WHITE, 0.14 + hover * 0.035), 0.67 + hover * 0.12);
            let edge_light = mix(face, WHITE, 0.025);
            surface_gradient(d, start, cy, body_h, edge_light, face);
            d.push_radial_fade(cx, cy, width, body_h, [0.02, 0.03, 0.07, 0.22 - hover * 0.10]);
            let start = d.vertices.len();
            let neutral = alpha(mix(card, WHITE, 0.215), 0.69);
            let fill = mix(neutral, bar, level);
            let fill = mix(fill, WHITE, if over_bar { 0.09 * (1. - level) } else { 0. });
            d.push_rounded_rect_corners(cx, cy + body_h, width, bar_h, radius, false, false, true, true, fill);
            surface_gradient(d, start, cy + body_h, bar_h, mix(fill, WHITE, 0.055 * level), fill);
            d.push_rounded_border(cx, cy, width, body_h + bar_h, radius, false, alpha(edge, 0.06 + 0.26 * hover));
        } else {
            d.push_rect(cx, cy, width, body_h, bg);
            d.push_border(cx, cy, width, body_h, dp.round().max(1.), edge);
            d.push_rect(cx, cy + body_h, width, bar_h, bar);
        }
    });
    bar_ink(bar, mix(INK_2, WHITE, level.max(hover)))
}

#[allow(clippy::too_many_arguments)]
fn render_mods_grid(
    canvas: &mut Canvas<'_>,
    runtime: &OverlayRuntime,
    ui: &mut OverlayUiState,
    tel: &OverlayTelemetry,
    x: f32,
    y_top: f32,
    w: f32,
    y_bottom: f32,
    mouse_x: f32,
    mouse_y: f32,
    dp: f32,
) -> f32 {
    let preview_grid = runtime.color_picker.as_ref().is_some_and(ColorPicker::previews_grid);
    let q = runtime.search_query.trim().to_lowercase();
    let mut list: Vec<ModId> = if preview_grid {
        let mut entries:Vec<_>=ModId::ALL.into_iter().filter(|&id|runtime.library().includes(id)).collect();
        if runtime.store.prefs.catalog_layout() {entries.sort_by_key(|id|id.meta().is_hud);}
        entries
    } else {
        ordered_mods(runtime,runtime.category,&q,&tel.server_host)
    };

    let modern = canvas.modern_menu;
    if list.is_empty() {
        if runtime.store.prefs.catalog_layout(){
            super::catalog::cards(canvas,runtime,ui,tel,&list,[x,y_top,w,y_bottom-y_top],[mouse_x,mouse_y],dp,preview_grid);
        }
        let empty_mark=canvas.vertex_mark();
        let msg = match runtime.category {
            _ if runtime.library().included_count()==0 => "Restore mods in the launcher under Browse.",
            ModCategory::Favorites if runtime.store.prefs.favorites.is_empty() => {
                "Click the star on a mod to add it here."
            }
            ModCategory::Enabled if q.is_empty() => "No mods currently enabled.",
            _ => "No matches. Try All mods or a different keyword.",
        };
        let mid = (y_top + y_bottom) * 0.5;
        if runtime.category == ModCategory::Favorites && runtime.store.prefs.favorites.is_empty() {
            draw_star(canvas, x + w * 0.5, mid - 32. * dp, 2. * dp, true, 0., 0.);
        } else {
            draw_icon(canvas, IconKind::Search, x + w * 0.5, mid - 32. * dp, 34. * dp, INK_3);
        }
        canvas.text_centered_in(x, mid, w, 30. * dp, 15. * dp, false, modern, msg, INK_2, false);
        let fade=ui.motion.page;
        canvas.modulate_since(empty_mark,|_|fade);
        return 0.;
    }

    if runtime.store.prefs.catalog_layout() {
        if let Some(drag) = &runtime.studio.card_drag { drag.preview(&mut list); }
        return super::catalog::cards(canvas,runtime,ui,tel,&list,
            [x,y_top,w,y_bottom-y_top],[mouse_x,mouse_y],dp,preview_grid);
    }
    let gap = 19. * dp;
    let cols = 4usize;
    let card_w = (w - gap * (cols as f32 - 1.0)) / cols as f32;
    let card_h = 142. * dp;
    let bar_h = 42.0 * dp;
    let body_h = card_h - bar_h;
    let accent = runtime.store.accent_rgba(1.0);

    let rows = list.len().div_ceil(cols);
    let height = rows as f32 * (card_h + gap) - gap;
    let max_scroll = (height - (y_bottom - y_top)).max(0.);
    let scroll = if preview_grid { 0. } else { ui.motion.grid_scroll.clamp(0., max_scroll) };
    let card_rgb = theme_rgb(runtime, ColorTarget::CardBackground);
    let card = rgb_u8(card_rgb, 0.60);
    for (idx, id) in list.iter().copied().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let cx = x + (col as f32) * (card_w + gap);
        let enter = ease((ui.motion.age - row.min(2) as f32 * 0.022) / 0.19).min(ui.motion.page);
        let cy = y_top + row as f32 * (card_h + gap) - scroll + (1.0 - enter) * 11.0 * dp;
        if cy + card_h < y_top || cy > y_bottom {
            continue;
        }
        let meta = id.meta();
        let cfg = runtime.store.profile().get(id);
        let blocked = runtime.blocked_reason(id, &tel.server_host);
        let on = cfg.enabled && blocked.is_none();
        let in_clip = mouse_y >= y_top && mouse_y <= y_bottom;
        let card_hov = in_clip && mouse_x >= cx && mouse_x <= cx + card_w && mouse_y >= cy && mouse_y <= cy + card_h;
        let animate = !runtime.store.prefs.reduce_motion;
        let over_body = card_hov && mouse_y < cy + body_h
            && !(mouse_x >= cx + card_w - 36. * dp && mouse_y < cy + 36. * dp);
        let (hover, reveal, time) = ui.motion.card_hover(id, card_hov,
            animate && blocked.is_none() && over_body);
        let level = ui.motion.mod_switch(id, on);
        let ink = card_surface(
            canvas,
            [cx, cy, card_w, body_h, bar_h],
            dp,
            card,
            accent,
            [hover, level],
            card_hov && mouse_y >= cy + body_h,
        );
        let center = cx + card_w * 0.5;
        if let Some(host) = blocked {
            draw_icon(canvas, IconKind::Lock, center, cy + 37. * dp, 23. * dp, INK_2);
            canvas.text_centered_in(
                cx,
                cy + 59. * dp,
                card_w,
                19. * dp,
                13. * dp,
                true,
                modern,
                &format!("Blocked on {host}"),
                BAD,
                false,
            );
        } else {
            let color = mix(mix(INK_2, WHITE, 0.10), mix(INK, accent, 0.07), level);
            let art = super::card_art::Art {
                id, ink: canvas.foreground(color), accent, amount: reveal, time,
            };
            art.draw(canvas, [center, cy + body_h * 0.5], (46. * dp).min(body_h * 0.53));
            ui.live_preview |= reveal > 0.001;
            if modern && level > 0.01 && hover < 0.9 {
                let a = level * (1. - hover).powi(2);
                let (x, y) = (cx + 17. * dp, cy + 17. * dp);
                canvas.push_solid(|d| {
                    let dot = super::widgets::detail_ink(accent);
                    d.push_glow(x, y, 20. * dp, alpha(dot, 0.93 * a));
                    d.push_circle(x, y, 3.8 * dp, alpha(mix(dot, WHITE, 0.17), a));
                });
            }
        }
        if hover > 0.02 && blocked.is_none() {
            draw_icon(canvas, IconKind::Gear, cx + 17.0 * dp, cy + 17.0 * dp, 17.0 * dp, alpha(INK, hover));
        }
        let star = HitRegion::new(
            [cx + card_w - 36. * dp, cy, 36. * dp, 36. * dp],
            HitAction::ToggleFavorite(id),
        );
        let starred = runtime.store.prefs.favorites.contains(&id);
        let over_star = in_clip && star.contains(mouse_x, mouse_y);
        let star_alpha = if !modern || starred || over_star { 1. } else { hover };
        canvas.fade(star_alpha, |c| draw_star(c, star.x + star.w * 0.5, cy + 18. * dp, dp, starred, over_star as u8 as f32, hover));
        let px = super::tokens::MOD_NAME * dp;
        let px = px * ((card_w - 14. * dp) / canvas.measure(px, true, modern, meta.name).max(1.)).min(1.);
        let fg = if blocked.is_some() { INK_3 } else { ink };
        canvas.text_centered_in(cx, cy + body_h, card_w, bar_h, px, true, modern, meta.name, fg, false);

        // Hit regions (body opens settings, gear opens settings, bar toggles mod)
        let clipped_y0 = cy.max(y_top);
        let clipped_y1 = (cy + card_h).min(y_bottom);
        if clipped_y1 > clipped_y0 {
            let body_end = (cy + body_h).min(y_bottom);
            if body_end > clipped_y0 {
                ui.hits.push(HitRegion::new(
                    [cx, clipped_y0, card_w, body_end - clipped_y0],
                    HitAction::OpenModSettings(id),
                ));
                ui.hits.push(star);
            }
            let bar_start = (cy + body_h).max(y_top);
            if clipped_y1 > bar_start {
                ui.hits.push(HitRegion::new(
                    [cx, bar_start, card_w, clipped_y1 - bar_start],
                    HitAction::ToggleMod(id),
                ));
            }
        }
    }

    height
}
