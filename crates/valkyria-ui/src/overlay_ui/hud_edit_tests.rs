use super::*;
use crate::details::Field;
use crate::overlay_state::{ModId::*, OverlayStore, OverlayTelemetry};

fn setup() -> (OverlayRuntime, OverlayUiState) {
    let mut rt = OverlayRuntime::default();
    rt.open_menu();
    rt.enter_editor();
    rt.store.prefs.snapping = false;
    for id in ModId::ALL {
        let c = rt.store.profile_mut().get_mut(id);
        c.enabled = matches!(id, Fps | Ping | Clock);
        if id==ChatTweaks {continue;} // Protected chat stays in its own corner.
        c.style.modern_font = true;
        c.y = 0.4;
        c.x = if id == Fps {
            0.15
        } else if id == Ping {
            0.36
        } else {
            0.72
        };
    }
    let mut ui = OverlayUiState::default();
    draw(&mut rt, &mut ui);
    (rt, ui)
}
fn draw(rt: &mut OverlayRuntime, ui: &mut OverlayUiState) {
    build_overlay_full_batches(
        rt,
        ui,
        &OverlayTelemetry {
            elapsed_secs: 3.,
            fps: 240.,
            ping_ms: 24,
            ..Default::default()
        },
        ScaledResolution::new(1280, 720, 0, false),
        -50.,
        -50.,
        None,
    );
}
fn input(rt: &mut OverlayRuntime, ui: &OverlayUiState, mut i: OverlayInput<'_>) {
    i.display_width = 1280;
    i.display_height = 720;
    handle_overlay_input(rt, ui, &i, "");
}
fn key(rt: &mut OverlayRuntime, ui: &mut OverlayUiState, k: &str) {
    input(
        rt,
        ui,
        OverlayInput {
            ctrl_down: true,
            last_pressed_key: Some(k),
            ..Default::default()
        },
    );
    draw(rt, ui);
}
fn click(rt: &mut OverlayRuntime, ui: &mut OverlayUiState, x: f32, y: f32, ctrl: bool) {
    input(
        rt,
        ui,
        OverlayInput {
            mouse_x: x,
            mouse_y: y,
            left_pressed: true,
            left_down: true,
            ctrl_down: ctrl,
            ..Default::default()
        },
    );
    input(
        rt,
        ui,
        OverlayInput {
            mouse_x: x,
            mouse_y: y,
            left_released: true,
            ..Default::default()
        },
    );
    draw(rt, ui);
}
fn center(rt: &OverlayRuntime, id: ModId) -> (f32, f32) {
    let &(_, x, y, w, h) = rt.hud_rects.iter().find(|r| r.0 == id).unwrap();
    (x + w * 0.5, y + h * 0.5)
}
fn pick(rt: &mut OverlayRuntime, ui: &mut OverlayUiState, id: ModId, ctrl: bool) {
    let (x, y) = center(rt, id);
    click(rt, ui, x, y, ctrl);
}
fn button(rt: &mut OverlayRuntime, ui: &mut OverlayUiState, action: HitAction) {
    let h = ui.hits.iter().find(|h| h.action == action).unwrap();
    click(rt, ui, h.x + h.w * 0.5, h.y + h.h * 0.5, false);
}
fn group(rt: &mut OverlayRuntime, ui: &mut OverlayUiState) {
    pick(rt, ui, Fps, false);
    pick(rt, ui, Ping, true);
    key(rt, ui, "KeyG");
    assert!(hud_edit::is_group(rt));
}
fn drag(rt: &mut OverlayRuntime, ui: &mut OverlayUiState, id: ModId) {
    let (x, y) = center(rt, id);
    for step in 0..=10 {
        input(
            rt,
            ui,
            OverlayInput {
                left_pressed: step == 0,
                left_down: true,
                mouse_x: x + 10. * step as f32,
                mouse_y: y + 6. * step as f32,
                ..Default::default()
            },
        );
        draw(rt, ui);
    }
    input(
        rt,
        ui,
        OverlayInput {
            left_released: true,
            ..Default::default()
        },
    );
    draw(rt, ui);
}

#[test]
fn gestures_undo_as_one_and_groups_survive_save_and_share() {
    let (mut rt, mut ui) = setup();
    group(&mut rt, &mut ui);
    let initial = rt.store.clone();
    let origin = center(&rt, Fps);
    let ping = center(&rt, Ping);
    drag(&mut rt, &mut ui, Fps);
    assert_eq!(center(&rt, Fps), (origin.0 + 100., origin.1 + 60.));
    assert_eq!(center(&rt, Ping), (ping.0 + 100., ping.1 + 60.));
    let moved = rt.store.clone();
    key(&mut rt, &mut ui, "KeyZ");
    assert_eq!(rt.store, initial);
    key(&mut rt, &mut ui, "KeyY");
    assert_eq!(rt.store, moved);
    let data = rt.export_active_profile_share_code().unwrap();
    let mut other = OverlayRuntime::default();
    other.import_profile_share_code(&data, 0.).unwrap();
    assert_eq!(
        other.store.profile().hud_groups,
        rt.store.profile().hud_groups
    );
    let saved: OverlayStore =
        serde_json::from_slice(&serde_json::to_vec(&rt.store).unwrap()).unwrap();
    rt = OverlayRuntime::new(saved);
    rt.enter_editor();
    draw(&mut rt, &mut ui);
    pick(&mut rt, &mut ui, Ping, false);
    assert!(hud_edit::is_group(&rt));
    key(&mut rt, &mut ui, "KeyG");
    assert!(rt.store.profile().hud_groups.is_empty());
    assert_eq!(rt.hud_edit.selection.len(), 1);
}

#[test]
fn style_and_group_lock_apply_across_selection_and_undo_preserves_other_mods() {
    let (mut rt, mut ui) = setup();
    group(&mut rt, &mut ui);
    let untouched = rt.store.profile().get(Clock).clone();
    for action in [
        HudAction::Font(2),
        HudAction::Gradient,
        HudAction::Shadow,
        HudAction::Outline,
        HudAction::Border,
    ] {
        button(&mut rt, &mut ui, HitAction::Hud(action));
    }
    for id in [Fps, Ping] {
        let c = rt.store.profile().get(id);
        assert!(c.style.gradient_end.is_some() && c.style.text_outline);
        assert!(!c.style.modern_font && !c.style.text_shadow);
        assert_eq!(c.val(Field::Border), 1);
    }
    assert_eq!(rt.store.profile().get(Clock), &untouched);
    button(&mut rt, &mut ui, HitAction::EditorToolLock(Ping));
    let saved = rt.store.clone();
    drag(&mut rt, &mut ui, Fps);
    assert_eq!(rt.store, saved);
    rt.store.profile_mut().get_mut(Zoom).zoom.factor = 6.;
    key(&mut rt, &mut ui, "KeyZ");
    assert!(!rt.store.profile().get(Fps).locked && !rt.store.profile().get(Ping).locked);
    assert_eq!(rt.store.profile().get(Zoom).zoom.factor, 6.);
    assert!(rt.hud_edit.can_redo());
    button(&mut rt,&mut ui,HitAction::Hud(HudAction::Tools));
    button(&mut rt, &mut ui, HitAction::Hud(HudAction::Merge));
    assert!(!rt.hud_edit.can_redo());
}

#[test]
fn editor_samples_are_transient_and_do_not_create_history() {
    let (mut rt, mut ui) = setup();
    let before = rt.store.clone();
    for scene in [Some(0), Some(3), Some(1), None] {
        input(
            &mut rt,
            &ui,
            OverlayInput {
                last_pressed_key: Some("KeyP"),
                ..Default::default()
            },
        );
        draw(&mut rt, &mut ui);
        assert_eq!(native_preview_scene(&rt), scene);
        assert_eq!(rt.store, before);
        assert!(!rt.hud_edit.can_undo());
    }
    input(
        &mut rt,
        &ui,
        OverlayInput {
            last_pressed_key: Some("KeyP"),
            ..Default::default()
        },
    );
    draw(&mut rt, &mut ui);
    rt.close();
    assert_eq!(native_preview_scene(&rt), None);
    rt.enter_editor();
    assert_eq!(rt.hud_edit.scenario, 0);
}

#[test]
fn joined_background_has_one_gradient_and_the_original_hit_boxes() {
    let (mut rt, mut ui) = setup();
    let &(_, x, _, w, _) = rt.hud_rects.iter().find(|r| r.0 == Fps).unwrap();
    rt.store.profile_mut().get_mut(Ping).x = (x + w + 3.) / 1280.;
    for id in [Fps, Ping] {
        let c = rt.store.profile_mut().get_mut(id);
        c.style.gradient_end = Some([240, 80, 40]);
        c.style.bg_color = [15, 25, 40];
    }
    draw(&mut rt, &mut ui);
    rt.close();
    let tel = OverlayTelemetry {
        fps: 240.,
        ping_ms: 24,
        ..Default::default()
    };
    let res = ScaledResolution::new(1280, 720, 0, false);
    let merged = build_overlay_hud_batches(&mut rt, &tel, res, None);
    let rects = rt.hud_rects.clone();
    let drawn = |b: &ScreenDrawBatches| {
        b.batches
            .iter()
            .flat_map(|(_, d)| d.vertices.chunks_exact(4))
            .filter(|q| {
                let start = q.iter().map(|v| v.pos[0]).fold(f32::INFINITY, f32::min);
                let end = q.iter().map(|v| v.pos[0]).fold(f32::NEG_INFINITY, f32::max);
                start <= x + 1.
                    && end > x + w + 6.
                    && q.iter().any(|v| v.color[0] > 0.85)
                    && q.iter().any(|v| v.color[0] < 0.1)
            })
            .count()
    };
    assert_eq!(drawn(&merged), 1);
    rt.store.profile_mut().merge_backgrounds = false;
    let separate = build_overlay_hud_batches(&mut rt, &tel, res, None);
    assert_eq!(drawn(&separate), 0);
    assert_eq!(rt.hud_rects, rects);
    rt.store.profile_mut().merge_backgrounds = true;
    rt.store.profile_mut().get_mut(Ping).style.bg_color = [100, 50, 45];
    assert_eq!(
        drawn(&build_overlay_hud_batches(&mut rt, &tel, res, None)),
        0
    );
}

#[test]
fn invalid_and_overlapping_groups_are_sanitized() {
    let mut p = crate::overlay_state::OverlayProfile::default_profile();
    p.hud_groups = vec![
        [Fps, Ping, Zoom].into(),
        [Ping, Clock].into(),
        [Zoom].into(),
    ];
    p.ensure_all_mods();
    assert_eq!(p.hud_groups, vec![[Fps, Ping].into()]);
}

#[test]
fn hiding_resizing_and_color_changes_are_reversible() {
    let (mut rt, mut ui) = setup();
    pick(&mut rt, &mut ui, Fps, false);
    let initial = rt.store.clone();
    let h = ui
        .hits
        .iter()
        .find(|h| h.action == HitAction::ResizeHud(Fps, 1, 1))
        .unwrap();
    let (x, y) = (h.x + h.w * 0.5, h.y + h.h * 0.5);
    for step in 0..=4 {
        input(
            &mut rt,
            &ui,
            OverlayInput {
                mouse_x: x + step as f32 * 8.,
                mouse_y: y + step as f32 * 4.,
                left_pressed: step == 0,
                left_down: step != 4,
                left_released: step == 4,
                ..Default::default()
            },
        );
        draw(&mut rt, &mut ui);
    }
    assert!(rt.store.profile().get(Fps).scale > 1.);
    key(&mut rt, &mut ui, "KeyZ");
    assert_eq!(rt.store, initial);
    group(&mut rt, &mut ui);
    let original = rt.store.clone();
    button(
        &mut rt,
        &mut ui,
        HitAction::OpenColor(ColorTarget::Widget(Ping, ColorField::Gradient)),
    );
    assert!(rt.color_picker.is_some());
    let swatch = ui
        .hits
        .iter()
        .find_map(|h| match h.action {
            HitAction::Picker(PickerControl::Swatch(rgb)) => Some(rgb),
            _ => None,
        })
        .unwrap();
    button(
        &mut rt,
        &mut ui,
        HitAction::Picker(PickerControl::Swatch(swatch)),
    );
    button(&mut rt, &mut ui, HitAction::Picker(PickerControl::Apply));
    for id in [Fps, Ping] {
        assert_eq!(rt.store.profile().get(id).style.gradient_end, Some(swatch));
    }
    key(&mut rt, &mut ui, "KeyZ");
    assert_eq!(rt.store, original);
    pick(&mut rt, &mut ui, Ping, false);
    button(&mut rt, &mut ui, HitAction::EditorToolDisable(Ping));
    assert!(!rt.store.profile().get(Fps).enabled && !rt.store.profile().get(Ping).enabled);
    key(&mut rt, &mut ui, "KeyZ");
    assert_eq!(rt.store, original);
}

#[test]
fn grouped_drag_is_screen_bounded_and_guides_exclude_selected_members() {
    let (mut rt, mut ui) = setup();
    group(&mut rt, &mut ui);
    rt.store.prefs.snapping = true;
    let (x, y) = center(&rt, Fps);
    let delta = center(&rt, Ping).0 - x;
    input(
        &mut rt,
        &ui,
        OverlayInput {
            mouse_x: x,
            mouse_y: y,
            left_pressed: true,
            left_down: true,
            ..Default::default()
        },
    );
    input(
        &mut rt,
        &ui,
        OverlayInput {
            mouse_x: x,
            mouse_y: y,
            left_down: true,
            ..Default::default()
        },
    );
    assert!(rt.active_guides.is_empty());
    input(
        &mut rt,
        &ui,
        OverlayInput {
            mouse_x: 1500.,
            mouse_y: 1000.,
            left_down: true,
            ..Default::default()
        },
    );
    draw(&mut rt, &mut ui);
    for &(_, x, y, w, h) in &rt.hud_rects {
        assert!(x >= 0. && y >= 0. && x + w <= 1280.5 && y + h <= 720.5);
    }
    assert!((center(&rt, Ping).0 - center(&rt, Fps).0 - delta).abs() < 1.);
}

#[test]
fn wheel_scale_keeps_group_members_together_and_preview_mode_does_not_change_live_telemetry() {
    let (mut rt, mut ui) = setup();
    group(&mut rt, &mut ui);
    let (x, y) = center(&rt, Fps);
    input(
        &mut rt,
        &ui,
        OverlayInput {
            mouse_x: x,
            mouse_y: y,
            scroll_delta: 1,
            ..Default::default()
        },
    );
    for id in [Fps, Ping] {
        assert!(rt.store.profile().get(id).scale > 1.);
    }
    assert_eq!(rt.store.profile().get(Clock).scale, 1.);
    let data = OverlayTelemetry {
        fps: 77.,
        ping_ms: 32,
        ..Default::default()
    };
    let c = hud_edit::telemetry(&data, 1);
    let s = hud_edit::telemetry(&data, 3);
    assert!(c.combo_count > 0 && s.ping_ms >= 190 && c.potions != s.potions);
    assert_eq!((data.fps, data.ping_ms), (77., 32));
}

#[test]
fn toolbar_stays_at_the_top_across_resizes_and_collapse() {
    let (mut rt, mut ui) = setup();
    rt.store.prefs.glass_menu = true;
    for (w, h, zoom) in [(854, 480, 85), (1440, 810, 100), (2560, 1385, 130), (3840, 2160, 100)] {
        rt.store.prefs.interface_scale = zoom;
        for collapsed in [false, true] {
            rt.hud_edit.collapsed = collapsed;
            let res = ScaledResolution::new(w, h, 2, false);
            build_overlay_full_batches(&mut rt, &mut ui, &Default::default(), res, -1., -1., None);
            let strip = ui.hits.iter().find(|r| r.action == HitAction::ModalConsume).unwrap();
            let toggle = ui.hits.iter().find(|r| r.action == HitAction::Hud(HudAction::Collapse)).unwrap();
            let padding = (strip.h - toggle.h) * 0.5;
            assert!(strip.y > 0. && (strip.y - padding).abs() <= 0.51);
            assert!((toggle.y - strip.y - padding).abs() < 0.01);
            assert_eq!(ui.editor_glass_regions(&rt)[0][1], strip.y as u32);
        }
    }
}

#[test]
fn toolbar_expands_and_search_does_not_change_the_preview() {
    let (mut rt,mut ui)=setup();
    let controls:Vec<_>=ui.hits.iter().filter(|h|h.action!=HitAction::ModalConsume).collect();
    let expected=[HitAction::EditorOpenMods,HitAction::AddHud,HitAction::Hud(HudAction::Search),
        HitAction::EditorToggleSnap,HitAction::Hud(HudAction::Tools),HitAction::ExitEditor,HitAction::Hud(HudAction::Collapse)];
    assert!(controls.iter().map(|h|&h.action).eq(expected.iter()));
    assert!(controls.windows(2).all(|p|p[0].x+p[0].w<=p[1].x+0.01));
    let end=controls.last().unwrap();
    assert!(((controls[0].x+end.x+end.w)*0.5-640.).abs()<1.);
    button(&mut rt,&mut ui,HitAction::Hud(HudAction::Collapse));
    assert!(!ui.hits.iter().any(|h|h.action==HitAction::AddHud));
    button(&mut rt,&mut ui,HitAction::Hud(HudAction::Collapse));
    button(&mut rt,&mut ui,HitAction::Hud(HudAction::Tools));
    for action in [HitAction::Hud(HudAction::Merge),HitAction::EditorResetLayout] {
        assert!(ui.hits.iter().any(|h|h.action==action));
    }
    button(&mut rt,&mut ui,HitAction::Hud(HudAction::Tools));
    button(&mut rt, &mut ui, HitAction::AddHud);
    input(
        &mut rt,
        &ui,
        OverlayInput {
            last_pressed_key: Some("KeyP"),
            typed_chars: &['p'],
            ..Default::default()
        },
    );
    assert!(rt.hud_library.is_some());
    assert_eq!(rt.hud_edit.scenario, 0);
}

#[test]
fn picker_scales_with_the_viewport_and_never_steals_the_selected_corner() {
    let (mut rt, mut ui) = setup();
    let font = ModernFontAtlas::try_load_bundled().unwrap();
    rt.editing_selected = Some(Fps);
    rt.color_picker = Some(ColorPicker::new(
        &rt,
        ColorTarget::Widget(Fps, ColorField::TextColor),
    ));
    for (w, h) in [
        (320, 240),
        (640, 360),
        (854, 480),
        (1265, 706),
        (1280, 720),
        (1366, 768),
        (1920, 1080),
        (2560, 1385),
        (3840, 2160),
        (900, 1600),
    ] {
        for scale in crate::overlay_state::INTERFACE_SCALES {
            rt.store.prefs.interface_scale = scale;
            for (x, y) in [(0., 0.), (0., 1.), (1., 1.), (1., 0.), (0.5, 0.5)] {
                let c = rt.store.profile_mut().get_mut(Fps);
                c.x = x;
                c.y = y;
                build_overlay_full_batches(
                    &mut rt,
                    &mut ui,
                    &Default::default(),
                    ScaledResolution::new(w, h, 0, false),
                    -1.,
                    -1.,
                    Some(&font),
                );
                assert!(
                    ui.hits
                        .iter()
                        .any(|a| matches!(a.action, HitAction::Picker(PickerControl::Apply)))
                );
                assert!(
                    ui.hits
                        .iter()
                        .all(|a| matches!(a.action, HitAction::Picker(_))
                            && a.x >= 0.
                            && a.y >= 0.
                            && a.x + a.w <= w as f32 + 0.1
                            && a.y + a.h <= h as f32 + 0.1),
                    "{w} {h} {scale}"
                );
                let area = ui
                    .hits
                    .iter()
                    .find(|a| a.action == HitAction::Picker(PickerControl::Area))
                    .unwrap();
                if w == 1265 {
                    assert!(area.w < 225.);
                }
                let (_, wx, wy, ww, hh) =
                    rt.hud_rects.iter().copied().find(|r| r.0 == Fps).unwrap();
                if w >= 640 && x != 0.5 {
                    assert!(ui.hits.iter().all(|r| r.x + r.w <= wx
                        || r.y + r.h <= wy
                        || wx + ww <= r.x
                        || wy + hh <= r.y));
                }
            }
        }
    }
}

#[test]
fn fixed_pixel_and_pack_select_independent_atlases_and_widths() {
    let (mut rt, mut ui) = setup();
    let legacy: crate::overlay_state::config::HudStyle =
        serde_json::from_str(r#"{"modern_font":false}"#).unwrap();
    assert_eq!(legacy.font_index(), 2);
    crate::quad::install_pixel_metrics(std::array::from_fn(|i| {
        if i < 128 {
            crate::quad::ASCII_GLYPH_ADVANCES[i] as f32
        } else {
            6.
        }
    }));
    group(&mut rt, &mut ui);
    let sample = |rt: &mut OverlayRuntime| {
        let meter = build_overlay_hud_batches(
            rt,
            &OverlayTelemetry {
                fps: 122.,
                ..Default::default()
            },
            ScaledResolution::new(1280, 720, 0, false),
            None,
        );
        let width = rt.hud_rects.iter().find(|r| r.0 == Fps).unwrap().3;
        let fixed = meter
            .batches
            .iter()
            .any(|(t, _)| *t == ScreenTexture::DynamicUiIcon(crate::quad::PIXEL_FONT_KEY));
        (width, fixed)
    };
    button(&mut rt, &mut ui, HitAction::Hud(HudAction::Font(0)));
    let (original, fixed) = sample(&mut rt);
    assert!(fixed);
    crate::quad::set_ascii_glyph_advances(&[8.; 256]);
    assert_eq!(sample(&mut rt), (original, true));
    button(&mut rt, &mut ui, HitAction::Hud(HudAction::Font(2)));
    let (pack, fixed) = sample(&mut rt);
    assert!(!fixed && pack > original);
    crate::quad::set_ascii_glyph_advances(&[4.; 256]);
    assert!(sample(&mut rt).0 < pack);
    crate::quad::clear_ascii_glyph_advances();
    for id in [Fps, Ping] {
        assert_eq!(rt.store.profile().get(id).style.font_index(), 2);
    }
    key(&mut rt, &mut ui, "KeyZ");
    for id in [Fps, Ping] {
        assert_eq!(rt.store.profile().get(id).style.font_index(), 0);
    }
    let reloaded: OverlayStore =
        serde_json::from_slice(&serde_json::to_vec(&rt.store).unwrap()).unwrap();
    assert_eq!(reloaded.profile().get(Fps).style.font_index(), 0);
}

// The chooser renders samples of the widgets in the active profile. Showing
// extra information on hover must not shift a widget or its hide button.
#[test]
fn hud_chooser_renders_samples_and_preserves_drag_targets() {
    use crate::modern_font::{ModernFontAtlas, PINNED_MODERN_FONT_ATLAS_KEY};
    let font = ModernFontAtlas::try_load_bundled().unwrap();
    let (mut rt, mut ui) = setup();
    rt.hud_library = Some(HudLibrary::new(0.));

    rt.store.prefs.reduce_motion = false;
    for (width, height) in [(640,480), (1280,720), (1920,1080)] {
        let res = ScaledResolution::new(width,height,0,false);
        let mut seconds = 5.;
        let mut paint = |rt:&mut OverlayRuntime,ui:&mut OverlayUiState,x,y| {
            seconds+=0.05;
            build_overlay_full_batches(rt,ui,&OverlayTelemetry{elapsed_secs:seconds,fps:144.,..Default::default()},res,x,y,Some(&font))
        };
        let out = paint(&mut rt,&mut ui,-1.,-1.);
        let widgets = |ui:&OverlayUiState|ui.hits.iter().filter_map(|hit| {
            if let HitAction::Library(LibraryAction::Widget(id)) = hit.action {
                Some((id,hit.x,hit.y,hit.w,hit.h))
            } else {None}
        }).collect::<Vec<_>>();
        let original = widgets(&ui);
        assert_eq!(original.len(), 9);
        for &(id,x,y,w,h) in &original {
            let found=out.batches.iter().any(|(_,batch)|batch.vertices.iter().any(|v|
                v.pos[0]>x+w*0.25 && v.pos[0]<x+w*0.75 && v.pos[1]>y+h*0.08 && v.pos[1]<y+h*0.63));
            assert!(found,"missing HUD sample for {id:?}");
        }
        assert!(out.batches.iter().any(|(t,_)|*t==ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY)));
        let &(_,x,y,w,h)=original.iter().find(|r|r.0==Fps).unwrap();
        for _ in 0..6 {paint(&mut rt,&mut ui,x+w*0.5,y+h*0.33);}
        assert!(ui.live_preview);
        assert_eq!(original,widgets(&ui));
        assert!(ui.hits.iter().any(|r|r.action==HitAction::Library(LibraryAction::Hide(Fps))));
        rt.store.prefs.reduce_motion=true;
        paint(&mut rt,&mut ui,x+w*0.5,y+h*0.33);
        assert!(!ui.live_preview);
        assert_eq!(original,widgets(&ui));
        rt.store.prefs.reduce_motion=false;
    }
}

#[test]
fn keyboard_alignment_centers_preserves_groups_and_undoes_in_one_step() {
    let (mut rt, mut ui) = setup();
    key(&mut rt, &mut ui, "KeyA");
    let original = rt.store.profile().clone();
    key(&mut rt, &mut ui, "ArrowLeft");
    let left = rt.store.profile().get(Fps).x;
    assert!((rt.store.profile().get(Ping).x - left).abs() < 0.001);
    key(&mut rt, &mut ui, "KeyZ");
    assert_eq!(rt.store.profile(), &original);
    key(&mut rt, &mut ui, "KeyA");
    key(&mut rt, &mut ui, "KeyG");
    assert!(hud_edit::is_group(&rt));
    let old = rt.hud_rects.clone();
    input(&mut rt, &ui, OverlayInput { ctrl_down: true, shift_down: true,
        last_pressed_key: Some("ArrowRight"), ..Default::default() });
    let [l, _, w, _] = hud_edit::bounds(old.iter().copied()).unwrap();
    for &(id, x, _, _, _) in &old {
        let expected = 640. - w / 2. + x - l;
        assert!((rt.store.profile().get(id).x * 1280. - expected).abs() < 0.01);
    }
    rt.store.profile_mut().get_mut(Fps).locked = true;
    let locked = rt.store.profile().clone();
    key(&mut rt, &mut ui, "ArrowUp");
    assert_eq!(rt.store.profile(), &locked);
}

#[test]
fn compact_library_scroll_filter_and_place_with_undo() {
    let (mut rt, mut ui)=setup();
    key(&mut rt,&mut ui,"KeyF");
    let cards=|ui:&OverlayUiState|ui.hits.iter().filter_map(|h|if let HitAction::Library(LibraryAction::Widget(id))=h.action {Some(id)}else{None}).collect::<Vec<_>>();
    let mut seen=cards(&ui);
    assert_eq!(seen.len(),9);
    let [x,y,_,_]=ui.hud_grid.bounds;
    for _ in 0..10 {
        input(&mut rt,&ui,OverlayInput{mouse_x:x+10.,mouse_y:y+10.,scroll_delta:-1,..Default::default()});
        draw(&mut rt,&mut ui);
        for id in cards(&ui){if !seen.contains(&id){seen.push(id);}}
    }
    assert_eq!(seen,ModId::ALL.into_iter().filter(|id|id.meta().is_hud).collect::<Vec<_>>());
    button(&mut rt,&mut ui,HitAction::Library(LibraryAction::Filter(LibraryFilter::Combat)));
    assert!(cards(&ui).contains(&Cps));
    button(&mut rt,&mut ui,HitAction::Library(LibraryAction::Widget(Cps)));
    assert!(rt.store.profile().get(Cps).enabled);
    key(&mut rt,&mut ui,"KeyZ");
    assert!(!rt.store.profile().get(Cps).enabled);
}

#[test]
fn editor_panels_leave_room_for_the_game() {
    let (mut rt,mut ui)=setup();
    let font=crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
    for (w,h) in [(1257,680),(1440,810),(1920,1080)] {
        let res=ScaledResolution::new(w,h,2,false);
        for scale in [70,100,150] {
            rt.store.prefs.interface_scale=scale;
            rt.editing_selected=Some(Clock);
            rt.hud_library=None;
            let mut paint=|rt:&mut OverlayRuntime|{
                build_overlay_full_batches(rt,&mut ui,&OverlayTelemetry::default(),res,0.,0.,Some(&font));
                ui.hits.iter().filter(|hit|hit.action==HitAction::ModalConsume)
                    .max_by(|a,b|a.h.total_cmp(&b.h)).map(|hit|(hit.w,hit.h)).unwrap()
            };
            let (width,height)=paint(&mut rt);
            assert!(width<=w as f32*0.26 && height<=h as f32*0.33);
            rt.hud_library=Some(HudLibrary::new(0.));
            let (width,height)=paint(&mut rt);
            assert!(width<=w as f32*0.74 && height<=h as f32*0.68);
        }
    }
}

#[test]
fn crowded_widget_keeps_its_picker_in_the_inspector() {
    let (mut rt,mut ui)=setup();
    rt.editing_selected=Some(Coordinates);
    let cfg=rt.store.profile_mut().get_mut(Coordinates);
    cfg.enabled=true;
    cfg.x=0.01;
    cfg.y=0.01;
    cfg.scale=2.05;
    let original=cfg.style.bg_color;
    for (i,id) in [Fps,Ping,Clock,Keystrokes,ScoreboardTweaks].into_iter().enumerate() {
        let c=rt.store.profile_mut().get_mut(id);
        c.enabled=true;
        c.x=[0.01,0.22,0.34,0.08,0.45][i];
        c.y=[0.2,0.32,0.05,0.22,0.01][i];
    }
    draw(&mut rt,&mut ui);
    let bounds=ui.inspector_rect.unwrap();
    let [x,y,w,h]=bounds;
    let (_,left,top,width,height)=rt.hud_rects.iter().copied().find(|r|r.0==Coordinates).unwrap();
    let dx=(x-left-width).max(left-x-w).max(0.);
    let dy=(y-top-height).max(top-y-h).max(0.);
    assert!(dx.hypot(dy)<20.);
    let edit=HitAction::OpenColor(ColorTarget::Widget(Coordinates,ColorField::Background));
    button(&mut rt,&mut ui,edit.clone());
    assert_eq!(ui.inspector_rect,Some(bounds));
    assert!(ui.hits.iter().all(|r|matches!(r.action,HitAction::Picker(_)) &&
        r.x>=x && r.y>=y && r.x+r.w<=x+w+0.1 && r.y+r.h<=y+h+0.1));
    button(&mut rt,&mut ui,HitAction::Picker(PickerControl::Swatch([255,104,121])));
    button(&mut rt,&mut ui,HitAction::Picker(PickerControl::Cancel));
    assert_eq!(rt.store.profile().get(Coordinates).style.bg_color,original);
    assert_eq!(ui.inspector_rect,Some(bounds));
    button(&mut rt,&mut ui,edit);
    input(&mut rt,&ui,OverlayInput{paste_text:Some("#5374AC"),..Default::default()});
    button(&mut rt,&mut ui,HitAction::Picker(PickerControl::Apply));
    assert_eq!(rt.store.profile().get(Coordinates).style.bg_color,[83,116,172]);
    assert_eq!(ui.inspector_rect,Some(bounds));
    key(&mut rt,&mut ui,"KeyZ");
    assert_eq!(rt.store.profile().get(Coordinates).style.bg_color,original);
}

#[test]
fn link_persists_follows_resize_and_rejects_cycles() {
    let (mut rt,mut ui)=setup();
    pick(&mut rt,&mut ui,Ping,false);
    button(&mut rt,&mut ui,HitAction::Hud(HudAction::Attach));
    assert!(rt.hud_edit.linking);
    pick(&mut rt,&mut ui,Fps,false);
    let link=rt.store.profile().get(Ping).pin.unwrap();
    assert_eq!(link.parent,Some(Fps));
    let saved=serde_json::to_string(&rt.store).unwrap();
    let loaded:OverlayStore=serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.profile().get(Ping).pin,Some(link));
    let gap=|r:&OverlayRuntime|{
        let a=r.hud_rects.iter().find(|r|r.0==Fps).unwrap();
        let b=r.hud_rects.iter().find(|r|r.0==Ping).unwrap();
        b.1-a.1-a.3
    };
    let before=gap(&rt);
    rt.store.profile_mut().get_mut(Fps).x+=0.08;
    rt.store.profile_mut().get_mut(Fps).stretch[0]=1.4;
    draw(&mut rt,&mut ui);
    assert!((gap(&rt)-before).abs()<1.1);
    pick(&mut rt,&mut ui,Fps,false);
    button(&mut rt,&mut ui,HitAction::Hud(HudAction::Attach));
    pick(&mut rt,&mut ui,Ping,false);
    assert!(rt.store.profile().get(Fps).pin.is_none());
    key(&mut rt,&mut ui,"KeyZ");
    assert!(rt.store.profile().get(Ping).pin.is_none());
    key(&mut rt,&mut ui,"KeyY");
    assert_eq!(rt.store.profile().get(Ping).pin,Some(link));
}
#[test]
fn spacing_repeats_a_gap_and_centers_the_middle_widget() {
    let snap=|x|snap::solve(Clock,[x,20.,40.,20.],[1280.,720.],
        &[(Fps,10.,20.,60.,20.),(Ping,150.,20.,70.,20.)],&[],&[]).0;
    assert_eq!(snap(92.),90.);
    assert_eq!(snap(302.),300.);
}
#[test]
fn cps_keeps_every_press_including_frames_with_both_buttons() {
    let mut rt=OverlayRuntime::default();
    rt.record_frame_clicks(3,2,1.0);
    rt.record_frame_clicks(0,0,1.1);
    rt.record_frame_clicks(1,3,1.4);
    assert_eq!(rt.prune_clicks(1.9),(4,5));
    assert_eq!(rt.prune_clicks(2.1),(1,3));
    assert_eq!(rt.prune_clicks(2.5),(0,0));
}

#[test]
fn pivot_keyboard_nudge_missing_parent_and_cyclic_import() {
    let (mut rt,mut ui)=setup();
    pick(&mut rt,&mut ui,Fps,false);
    button(&mut rt,&mut ui,HitAction::Hud(HudAction::PivotX));
    let before=center(&rt,Fps);
    rt.store.profile_mut().get_mut(Fps).stretch[0]=1.7;
    draw(&mut rt,&mut ui);
    assert!((center(&rt,Fps).0-before.0).abs()<0.6);
    for shift_down in [true,false] {
        let start=center(&rt,Fps).0;
        input(&mut rt,&ui,OverlayInput{last_pressed_key:Some("ArrowRight"),shift_down,..Default::default()});
        draw(&mut rt,&mut ui);
        assert!((center(&rt,Fps).0-start-if shift_down{10.}else{1.}).abs()<0.6);
    }
    use crate::overlay_state::config::HudPin;
    let profile=rt.store.profile_mut();
    let mut boxes=vec![(Fps,10.,20.,30.,20.),(Ping,80.,20.,30.,20.)];
    let original=boxes.clone();
    for target in [Clock,Ping] {
        profile.get_mut(Fps).pin=Some(HudPin{parent:Some(target),..Default::default()});
        profile.get_mut(Ping).pin=Some(HudPin{parent:Some(Fps),..Default::default()});
        links::resolve(&mut boxes,profile,[320.,240.],1.);
        assert_eq!(boxes,original);
    }
}

#[test]
fn timer_snaps_to_board_before_remote_guides_and_preserves_a_visible_gap() {
    let rt=OverlayRuntime::default();
    for (width,height) in [(854.,480.),(1280.,720.),(2560.,1440.),(3840.,2160.)] {
        let dp=overlay_ui_scale(width as u32,height as u32);
        let gap=snap::outline(dp)*2.+(6.*dp).round();
        let top=height*0.31;
        let board=(ScoreboardTweaks,width-190.*dp,top,188.*dp,236.*dp);
        let (w,h)=(214.6875*dp,33.75*dp);
        let raw_x=board.1+board.3-w-6.*dp;
        let ghosts=[("TITLE",raw_x,20.,w,10.)];
        for separation in [0.,5.,8.,12.,16.,20.] {
            let raw_y=top-h-separation*dp;
            let (x,y,guides)=snap::solve(SessionTime,[raw_x,raw_y,w,h],[width,height],&[board],&ghosts,&[]);
            assert!((top-y-h-gap).abs()<0.1,"gap {width} {separation} {y}");
            let r=(SessionTime,x,y,w,h);
            let pin=snap::stack(rt.store.profile(),r,&[board],dp,&guides).unwrap_or_else(||panic!("width {width}, separation {separation}, {r:?}, {guides:?}"));
            let mut profile=rt.store.profile().clone();
            profile.get_mut(SessionTime).pin=Some(pin);
            let mut positioned=[r,board];
            links::resolve(&mut positioned,&profile,[width,height],dp);
            let (_,x,y,w,h)=positioned[0];
            assert!((x-board.1).abs()<=0.6 && (w-board.3).abs()<0.1);
            assert!((top-y-h-gap).abs()<0.6);
            assert!(snap::stack(&profile,r,&[board],dp,&[]).is_none());
        }
    }
}

#[test]
fn final_pointer_on_release_uses_same_snap_and_shift_can_bypass_it() {
    for shift_down in [true,false] {
        let (mut rt,mut ui)=setup();
        rt.store.prefs.snapping=true;
        let (x,y)=center(&rt,Fps);
        input(&mut rt,&ui,OverlayInput{mouse_x:x,mouse_y:y,left_pressed:true,left_down:true,..Default::default()});
        let (_,_,_,w,h)=rt.hud_rects.iter().copied().find(|r|r.0==Fps).unwrap();
        let (_,l,t,_,_)=rt.hud_rects.iter().copied().find(|r|r.0==Ping).unwrap();
        input(&mut rt,&ui,OverlayInput{mouse_x:l+w*0.5+3.,mouse_y:t-h*0.5-8.,left_released:true,shift_down,..Default::default()});
        draw(&mut rt,&mut ui);
        let (_,_,ny,_,nh)=rt.hud_rects.iter().copied().find(|r|r.0==Fps).unwrap();
        assert!((t-ny-nh-if shift_down{8.}else{16.}).abs()<1.);
        assert!(rt.dragging_hud.is_none() && rt.active_guides.is_empty());
    }
}

#[path = "../../../../tools/fuzz_seed.rs"]
mod fuzz_seed;

#[test]
fn fuzz_scoreboard_stack_after_drops_resizes_and_parent_changes() {
    let mut random = fuzz_seed::generator(0x1895_7ac4);
    let rt = OverlayRuntime::default();
    let mut profile = rt.store.profile().clone();
    for case in 0..4096 {
        let sw = (640 + random() % 3457) as f32;
        let sh = (480 + random() % 1825) as f32;
        let dp = overlay_ui_scale(sw as u32, sh as u32);
        let gap = snap::outline(dp) * 2. + (6. * dp).round();
        let pw = (120. + (random() % 120) as f32) * dp;
        let ph = (100. + (random() % 100) as f32) * dp;
        let w = pw * (0.90 + (random() % 201) as f32 / 1000.);
        let h = (24. + (random() % 52) as f32) * dp;
        let top = (sh - ph) * 0.5;
        let right = sw - (random() % 33) as f32;
        let board = (ScoreboardTweaks, right - pw, top, pw, ph);
        let above = case % 2 == 0;
        let separation = (random() % 21) as f32 * dp;
        let y = if above { top - h - separation } else { top + ph + separation };
        let raw = [right - w, y, w, h];
        let (x, y, guides) = snap::solve(SessionTime, raw, [sw, sh], &[board], &[], &[]);
        let timer = (SessionTime, x, y, w, h);
        let pin = snap::stack(&profile, timer, &[board], dp, &guides)
            .unwrap_or_else(|| panic!("case {case}: {raw:?}, {board:?}, {timer:?}, {guides:?}"));
        profile.get_mut(SessionTime).pin = Some(pin);
        let mut rects = [timer, board];
        links::resolve(&mut rects, &profile, [sw, sh], dp);
        let (_, x, y, width, height) = rects[0];
        let distance = if above { top - y - height } else { y - top - ph };
        assert!((distance - gap).abs() <= 0.51, "case {case}: {rects:?}, gap {gap}");
        assert!((x + width - right).abs() <= 0.51, "case {case}: {rects:?}");
        assert!((width - pw).abs() < 0.001);

        // A server change can resize the board while the timer stays pinned.
        let next = [sw * 0.8, sh * 0.8];
        let dp2 = overlay_ui_scale(next[0] as u32, next[1] as u32);
        let new_width = pw * 1.05;
        let board2 = (ScoreboardTweaks, next[0] - new_width, (next[1] - ph) * 0.5, new_width, ph);
        let mut resized = [board2, timer];
        links::resolve(&mut resized, &profile, next, dp2);
        let (_, x, y, width, height) = resized[1];
        assert!((0.0..=next[0]-width).contains(&x) && (0.0..=next[1]-height).contains(&y));
        let mut reversed = [timer, board2];
        links::resolve(&mut reversed, &profile, next, dp2);
        assert_eq!(resized[1], reversed[0], "case {case}");
        profile.get_mut(SessionTime).pin = None;
    }
}

#[test]
fn saved_sidebar_stack_survives_editor_close_no_sidebar_and_sidebar_return() {
    use crate::overlay_state::config::HudPin;
    let (mut rt, mut ui) = setup();
    let ids = [SessionTime, Keystrokes, FrameTime];
    let mut game = GameplayHud::default();
    let mut tel = OverlayTelemetry { elapsed_secs: 193., fps: 240., ..Default::default() };
    tel.readings.connected = true;
    tel.readings.singleplayer = true;
    for id in ModId::ALL {
        let c = rt.store.profile_mut().get_mut(id);
        c.enabled = ids.contains(&id) || matches!(id, TabList | ScoreboardTweaks);
        c.style.modern_font = false;
    }
    let board = rt.store.profile_mut().get_mut(ScoreboardTweaks);
    board.x = 0.921;
    board.y = 0.6267;
    for (id, parent) in [(FrameTime, ScoreboardTweaks), (Keystrokes, FrameTime), (SessionTime, Keystrokes)] {
        rt.store.profile_mut().get_mut(id).pin = Some(HudPin {
            parent: Some(parent), stack: true, own: [2,2], target: [2,0], offset: [0.,-16.],
        });
    }
    let layout = |rt: &OverlayRuntime| ids.map(|id| {
        rt.hud_rects.iter().copied().find(|r| r.0 == id).unwrap()
    });
    for (w, h) in [(2560,1385), (2559,1315), (1280,720), (854,480)] {
        let res = ScaledResolution::new(w, h, 2, false);
        rt.enter_editor();
        build_overlay_full_batches(&mut rt, &mut ui, &tel, res, -1., -1., None);
        let expected = layout(&rt);
        for pair in expected.windows(2) {
            assert!(pair[0].2 + pair[0].4 < pair[1].2, "{expected:?}");
        }
        let done = ui.hits.iter().find(|r| r.action == HitAction::ExitEditor).unwrap();
        assert!(done.y >= 0. && done.y + done.h <= h as f32);
        if w == 2560 {
            let tab = rt.hud_rects.iter().find(|r| r.0 == TabList).unwrap();
            let strip = ui.hits.iter().find(|r| r.action == HitAction::ModalConsume).unwrap();
            assert!((strip.y - (done.y - strip.y)).abs() <= 0.51);
            assert!(strip.x + strip.w <= tab.1 || strip.x >= tab.1 + tab.3 || strip.y >= tab.2 + tab.4);
        }
        let saved = serde_json::to_string(&rt.store).unwrap();
        rt.close();
        rt.store = serde_json::from_str(&saved).unwrap();
        for _ in 0..2 {
            let batches = game.build(&mut rt, &tel, res, None);
            assert!(!batches.batches.is_empty());
            assert_eq!(layout(&rt), expected);
            assert!(rt.hud_rects.iter().all(|r| r.0 != ScoreboardTweaks));
        }
        tel.sidebar_rect = Some([w as f32 - 200., h as f32 * 0.83, 180., 50.]);
        game.build(&mut rt, &tel, res, None);
        let frame = layout(&rt)[2];
        assert!((frame.1 + frame.3 - (w as f32 - 20.)).abs() <= 1.);
        tel.sidebar_rect = None;
        game.build(&mut rt, &tel, res, None);
        assert_eq!(layout(&rt), expected);
    }
}
