//! Theme, interface scale and editor preferences.

use super::{
    HitAction, HitRegion, OverlayRuntime, OverlayUiState, WHITE, canvas::Canvas,
    catalog, icons::{IconKind, draw_icon}, motion::{alpha, mix},
};

/// Keep the preview action beside the window controls, outside the scrollable cards.
pub(super) fn preview_button(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    rt: &OverlayRuntime,
    [right, cy]: [f32; 2],
    [mx, my]: [f32; 2],
    dp: f32,
) {
    let active = ui.previewing_defaults;
    let (label, action, icon) = if active {
        ("Exit preview", HitAction::ExitPreview, IconKind::Back)
    } else {
        ("Preview defaults", HitAction::PreviewDefaults, IconKind::Eye)
    };
    let accent = catalog::accent(rt);
    let h = 36. * dp;
    let w = c.measure(14. * dp, true, true, label) + 52. * dp;
    let x = right - w;
    let y = cy - h * 0.5;
    let hit = HitRegion { x, y, w, h, action };
    let hot = hit.contains(mx, my);
    let base = super::native::Theme::new(rt).card;
    let fill = mix(base, accent, if hot { 0.26 } else if active { 0.18 } else { 0.07 });
    c.panel([x, y, w, h], 10. * dp, dp, fill, alpha(accent, if hot { 0.62 } else { 0.32 }));
    draw_icon(c, icon, x + 19. * dp, cy, 17. * dp, accent);
    c.text_centered_in(x + 30. * dp, y, w - 42. * dp, h, 14. * dp, true, true, label, WHITE, false);
    if active {
        c.text_centered_in(x - 100. * dp, y, 92. * dp, h, 13. * dp, true, true, "Read only", WHITE, false);
    }
    ui.hits.push(hit);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_prefs_page(
    canvas: &mut Canvas<'_>,
    runtime: &OverlayRuntime,
    ui: &mut OverlayUiState,
    x: f32,
    y_top: f32,
    w: f32,
    y_bottom: f32,
    mouse_x: f32,
    mouse_y: f32,
    dp: f32,
) -> f32 {
    let _ = y_bottom;
    super::native::controls::preferences(
        canvas,
        ui,
        runtime,
        [x, y_top - runtime.scroll_y, w],
        [mouse_x, mouse_y],
        dp,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay_state::{OverlayPage, OverlayTelemetry};
    use crate::overlay_ui::{
        OverlayInput, RamEditor, ScaledResolution, build_overlay_full_batches, handle_overlay_input,
    };

    #[test]
    fn private_mode_round_trips_and_masks_the_defaults_preview() {
        use crate::overlay_ui::PrefField;
        use crate::overlay_state::{OverlayPrefs, SidebarLayout};
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        rt.page = OverlayPage::Preferences;
        let mut ui = OverlayUiState::default();
        let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
        let legacy: OverlayPrefs = serde_json::from_str("{}").unwrap();
        assert!(!legacy.private_mode);
        for layout in [SidebarLayout::Wide, SidebarLayout::Compact, SidebarLayout::Icons] {
            rt.store.prefs.sidebar_layout = layout;
            let original = rt.store.prefs.clone();
            for private in [true, false] {
                let res = ScaledResolution::new(1179,709,2,false);
                build_overlay_full_batches(&mut rt,&mut ui,&OverlayTelemetry::default(),res,0.,0.,Some(&font));
                let hit = ui.hits.iter().find(|h|h.action == HitAction::TogglePref(PrefField::PrivateMode)).unwrap();
                let input = OverlayInput { left_pressed: true, mouse_x: hit.x+hit.w*0.5,
                    mouse_y: hit.y+hit.h*0.5, ..Default::default() };
                handle_overlay_input(&mut rt,&ui,&input,"");
                let saved: OverlayPrefs = serde_json::from_str(&serde_json::to_string(&rt.store.prefs).unwrap()).unwrap();
                assert_eq!(saved.private_mode, private);
                rt.preview_defaults();
                assert_eq!(rt.menu_prefs().private_mode, private);
                rt.defaults_preview = None;
            }
            assert_eq!(rt.store.prefs,original);
        }
    }

    #[test]
    fn preview_is_read_only_and_returns_to_the_current_profile() {
        let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
        let tel = OverlayTelemetry { elapsed_secs: 5., ..Default::default() };
        for (native, glass) in [(false, true), (true, false), (false, false)] {
            let mut rt = OverlayRuntime::default();
            rt.open_menu();
            rt.page = OverlayPage::Preferences;
            rt.ram = Some(RamEditor::default());
            rt.store.prefs.native_menu = native;
            rt.store.prefs.glass_menu = glass;
            rt.store.prefs.dim_backdrop = false;
            rt.store.prefs.glass_opacity = 34;
            rt.store.prefs.menu_corners = -1;
            rt.store.prefs.interface_scale = 115;
            let original = rt.store.clone();
            let mut ui = OverlayUiState::default();
            let mut click = |rt: &mut OverlayRuntime, action: HitAction| {
                let res = ScaledResolution::new(1179, 709, 2, false);
                build_overlay_full_batches(rt, &mut ui, &tel, res, 0., 0., Some(&font));
                let hit = ui.hits.iter().find(|h| h.action == action).expect("visible control");
                let input = OverlayInput {
                    left_pressed: true,
                    mouse_x: hit.x + hit.w * 0.5,
                    mouse_y: hit.y + hit.h * 0.5,
                    ..Default::default()
                };
                let out = handle_overlay_input(rt, &ui, &input, "");
                assert!(out.ram_limit.is_none() && out.copy_to_clipboard.is_none());
            };
            click(&mut rt, HitAction::PreviewDefaults);
            assert_eq!(rt.menu_prefs().interface_scale, 100);
            assert!(rt.menu_prefs().sidebar_search && rt.menu_prefs().categories_in_sidebar());
            assert!(rt.menu_prefs().snapping);
            assert_eq!(rt.menu_prefs().menu_corners, 0);
            assert!(rt.menu_prefs().blur_menu_backdrop());
            click(&mut rt, HitAction::RamAuto);
            click(&mut rt, HitAction::CycleCorners);
            assert_eq!(rt.menu_prefs().menu_corners, 0);
            click(&mut rt, HitAction::NavPage(OverlayPage::Mods));
            let preview = rt.defaults_preview.as_ref().unwrap();
            assert_eq!(preview.page, OverlayPage::Mods);
            assert_eq!(preview.store.profile().enabled_count(), 0);
            click(&mut rt, HitAction::ExitPreview);
            assert_eq!(rt.page, OverlayPage::Preferences);
            assert_eq!(rt.menu_prefs(), &original.prefs);
            click(&mut rt, HitAction::PreviewDefaults);
            rt.close();
            assert!(rt.defaults_preview.is_none());
            assert!(!rt.dirty_save);
            assert_eq!(rt.store, original);
        }
    }

    #[test]
    fn escape_drops_preview_without_losing_pending_edits() {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        rt.page = OverlayPage::Preferences;
        rt.store.prefs.glass_opacity = 42;
        rt.mark_changed(1.);
        rt.preview_defaults();
        assert_eq!(rt.menu_prefs().glass_opacity, 34);
        assert_eq!(rt.defaults_preview.as_ref().unwrap().store.accent_rgb(), [0x7c,0x5c,0xff]);
        let input = OverlayInput { escape_pressed: true, ..Default::default() };
        handle_overlay_input(&mut rt, &OverlayUiState::default(), &input, "");
        assert!(rt.is_open() && rt.dirty_save);
        assert_eq!(rt.menu_prefs().glass_opacity, 42);
    }
}
