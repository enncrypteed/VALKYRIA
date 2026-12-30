use super::*;
const ITEM: ModId = ModId::ItemPhysics;

fn render(rt: &mut OverlayRuntime, ui: &mut OverlayUiState, time: f64, point: [f32; 2]) {
    let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
    build_overlay_full_batches(
        rt,
        ui,
        &OverlayTelemetry {
            elapsed_secs: time,
            ..Default::default()
        },
        ScaledResolution::new(1366, 768, 0, false),
        point[0],
        point[1],
        Some(&font),
    );
}

fn at(ui: &OverlayUiState, matches: impl Fn(&HitAction) -> bool) -> [f32; 2] {
    let h = ui
        .hits
        .iter()
        .find(|r| matches(&r.action))
        .expect("control is visible");
    [h.x + h.w * 0.5, h.y + h.h * 0.5]
}

fn click(rt: &mut OverlayRuntime, ui: &OverlayUiState, p: [f32; 2], now_secs: f64) {
    handle_overlay_input(
        rt,
        ui,
        &OverlayInput {
            left_pressed: true,
            mouse_x: p[0],
            mouse_y: p[1],
            now_secs,
            ..Default::default()
        },
        "",
    );
}

fn setup() -> (OverlayRuntime, OverlayUiState) {
    let mut rt = OverlayRuntime::default();
    rt.open_menu();
    rt.store.prefs.reduce_motion = true;
    rt.active_mod_settings = Some(ITEM);
    let cfg = rt.store.profile_mut().get_mut(ITEM);
    cfg.items.spin_speed = 200;
    cfg.items.item_land_ticks = 7;
    cfg.items.item_reverse = true;
    (rt, OverlayUiState::default())
}

#[test]
fn reset_dot_restores_one_value_and_undo_recovers_it() {
    let (mut rt, mut ui) = setup();
    render(&mut rt, &mut ui, 1., [0.; 2]);
    let h = ui
        .hits
        .iter()
        .find(|h| {
            matches!(
                h.action,
                HitAction::DragSlider(_, SliderTarget::ItemSpinSpeed, ..)
            )
        })
        .unwrap();
    let pointer = [h.x - 80., h.y + h.h * 0.5];
    render(&mut rt, &mut ui, 1.1, pointer);
    let dot = at(&ui, |a| {
        *a == HitAction::Restore(ITEM, Restore::Slider(SliderTarget::ItemSpinSpeed))
    });
    click(&mut rt, &ui, dot, 1.2);
    assert_eq!(rt.store.profile().get(ITEM).items.spin_speed, 100);
    assert!(rt.store.profile().get(ITEM).items.item_reverse);
    render(&mut rt, &mut ui, 1.6, [0.; 2]);
    let undo = at(&ui, |a| *a == HitAction::UndoReset);
    click(&mut rt, &ui, undo, 1.7);
    assert_eq!(rt.store.profile().get(ITEM).items.spin_speed, 200);
    assert_eq!(rt.store.profile().get(ITEM).items.item_land_ticks, 7);
}

#[test]
fn resetting_a_folded_group_skips_other_groups_and_prevents_stale_undo() {
    let (mut rt, mut ui) = setup();
    rt.folded.insert((ITEM, "ROTATION".to_string()));
    render(&mut rt, &mut ui, 1., [0.; 2]);
    let heading = at(
        &ui,
        |a| matches!(a,HitAction::FoldSection(_,s) if s=="ROTATION"),
    );
    render(&mut rt, &mut ui, 1.1, heading);
    let reset = at(
        &ui,
        |a| matches!(a,HitAction::RestoreGroup(_,values) if values.len()==2),
    );
    click(&mut rt, &ui, reset, 1.2);
    let item = &rt.store.profile().get(ITEM).items;
    assert!(!item.item_reverse);
    assert_eq!((item.spin_speed, item.item_land_ticks), (100, 7));
    assert!(rt.folded.contains(&(ITEM, "ROTATION".to_string())));
    rt.store.profile_mut().get_mut(ITEM).items.spin_speed = 182;
    rt.mark_changed(1.3);
    rt.undo_reset(1.5);
    assert_eq!(rt.store.profile().get(ITEM).items.spin_speed, 182);
}

#[test]
fn mod_undo_reinstates_binding_and_preserves_enabled_state() {
    let (mut rt, mut ui) = setup();
    rt.store
        .bindings_mut()
        .mod_toggles
        .insert(ITEM, "KeyY".into());
    rt.store.profile_mut().get_mut(ITEM).enabled = true;
    render(&mut rt, &mut ui, 1., [0.; 2]);
    let reset = at(&ui, |a| *a == HitAction::ResetMod(ITEM));
    click(&mut rt, &ui, reset, 1.1);
    assert!(rt.store.profile().get(ITEM).enabled);
    assert!(!rt.store.bindings().mod_toggles.contains_key(&ITEM));
    handle_overlay_input(
        &mut rt,
        &ui,
        &OverlayInput {
            ctrl_down: true,
            last_pressed_key: Some("KeyZ"),
            now_secs: 1.3,
            ..Default::default()
        },
        "",
    );
    assert_eq!(rt.store.bindings().mod_toggles[&ITEM], "KeyY");
    assert_eq!(rt.store.profile().get(ITEM).items.spin_speed, 200);
    click(&mut rt, &ui, reset, 2.);
    rt.undo_reset(7.1);
    assert_eq!(rt.store.profile().get(ITEM).items.spin_speed, 100);
}

#[test]
fn drafts_only_commit_valid_calculations_and_allow_keyboard_steps() {
    let (mut rt, ui) = setup();
    let t = SliderTarget::ItemSpinSpeed;
    rt.studio.value_edit = Some((t, String::new()));
    let input = |r: &mut OverlayRuntime, i: OverlayInput<'_>| handle_overlay_input(r, &ui, &i, "");
    input(
        &mut rt,
        OverlayInput {
            paste_text: Some("75+50"),
            ..Default::default()
        },
    );
    assert_eq!(rt.store.profile().get(ITEM).items.spin_speed, 200);
    input(
        &mut rt,
        OverlayInput {
            shift_down: true,
            last_pressed_key: Some("ArrowUp"),
            ..Default::default()
        },
    );
    input(
        &mut rt,
        OverlayInput {
            enter_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(rt.store.profile().get(ITEM).items.spin_speed, 135);
    rt.studio.value_edit = Some((t, "1/0".into()));
    input(
        &mut rt,
        OverlayInput {
            enter_pressed: true,
            ..Default::default()
        },
    );
    assert!(rt.studio.value_edit.is_some());
    input(
        &mut rt,
        OverlayInput {
            escape_pressed: true,
            ..Default::default()
        },
    );
    assert!(rt.studio.value_edit.is_none());
    assert_eq!(rt.store.profile().get(ITEM).items.spin_speed, 135);
}

#[test]
fn shortcuts_never_pass_a_click_to_the_underlying_card() {
    let (mut rt, mut ui) = setup();
    rt.active_mod_settings = None;
    render(&mut rt, &mut ui, 1., [0.; 2]);
    let id = ModId::Zoom;
    let [x, y] = at(&ui, |a| *a == HitAction::OpenModSettings(id));
    let right = OverlayInput {
        right_pressed: true,
        mouse_x: x,
        mouse_y: y,
        now_secs: 1.1,
        ..Default::default()
    };
    handle_overlay_input(&mut rt, &ui, &right, "");
    render(&mut rt, &mut ui, 1.2, [x, y]);
    assert_eq!(ui.shortcut_owner, Some(id));
    let fav = at(&ui, |a| *a == HitAction::ToggleFavorite(id));
    let old = rt.store.prefs.favorites.contains(&id);
    click(&mut rt, &ui, fav, 1.3);
    assert_ne!(rt.store.prefs.favorites.contains(&id), old);
    assert!(rt.active_mod_settings.is_none());
    assert!(rt.studio.shortcuts.is_none());
    render(&mut rt, &mut ui, 1.4, [x, y]);
    handle_overlay_input(&mut rt, &ui, &right, "");
    render(&mut rt, &mut ui, 1.5, [x, y]);
    click(&mut rt, &ui, [0., 0.], 1.6);
    assert!(rt.is_open() && rt.active_mod_settings.is_none() && rt.studio.shortcuts.is_none());
}

#[test]
fn crosshair_reset_only_appears_when_needed_and_isolated_from_switches() {
    use crate::details::Field;
    let (mut rt, mut ui) = setup();
    let id = ModId::Crosshair;
    rt.active_mod_settings = Some(id);
    let cfg = rt.store.profile_mut().get_mut(id);
    cfg.set(Field::Opacity, 72);
    cfg.set(Field::Center, 1);
    cfg.reticle.size = 18;
    cfg.reticle.gap = 3;
    cfg.reticle.color = [10, 20, 30];
    cfg.style.edge_color = [100, 110, 120];
    let fine = |f| Restore::Slider(SliderTarget::Fine(f));
    let defaults = ModConfig::default_for(id);
    render(&mut rt, &mut ui, 1., [0.; 2]);
    assert!(
        !ui.hits
            .iter()
            .any(|h| matches!(h.action, HitAction::Restore(..)))
    );
    let point = at(
        &ui,
        |a| matches!(a,HitAction::FoldSection(_,s) if s=="RETICLE"),
    );
    render(&mut rt, &mut ui, 1.1, point);
    let group = ui
        .hits
        .iter()
        .find_map(|h| match &h.action {
            HitAction::RestoreGroup(_, fields) => Some(fields),
            _ => None,
        })
        .unwrap();
    for field in [
        fine(Field::Opacity),
        fine(Field::Center),
        Restore::Slider(SliderTarget::CrosshairSize),
        Restore::Slider(SliderTarget::CrosshairGap),
        Restore::Color(ColorField::CrosshairColor),
        Restore::Color(ColorField::Edge),
    ] {
        assert!(group.contains(&field), "{field:?}");
    }
    let track = ui
        .hits
        .iter()
        .find(|h| {
            matches!(
                h.action,
                HitAction::DragSlider(_, SliderTarget::Fine(Field::Opacity), ..)
            )
        })
        .unwrap();
    let point = [track.x - 64., track.y + track.h * 0.5];
    render(&mut rt, &mut ui, 1.3, point);
    let reset = at(&ui, |a| *a == HitAction::Restore(id, fine(Field::Opacity)));
    click(&mut rt, &ui, reset, 1.4);
    let c = rt.store.profile().get(id);
    assert_eq!(c.val(Field::Opacity), defaults.val(Field::Opacity));
    assert_eq!(c.reticle.size, 18);
    assert_eq!(c.val(Field::Center), 1);
    render(&mut rt, &mut ui, 1.5, point);
    assert!(
        !ui.hits
            .iter()
            .any(|h| h.action == HitAction::Restore(id, fine(Field::Opacity)))
    );
    let h = ui
        .hits
        .iter()
        .find(|h| h.action == HitAction::Studio(StudioAction::Toggle(Field::Center)))
        .unwrap();
    let point = [h.x + 40., h.y + h.h * 0.5];
    render(&mut rt, &mut ui, 1.6, point);
    let reset = at(&ui, |a| *a == HitAction::Restore(id, fine(Field::Center)));
    click(&mut rt, &ui, reset, 1.7);
    assert_eq!(rt.store.profile().get(id).val(Field::Center), 0);
    assert!(rt.toast.as_ref().is_some_and(|t| t.undo.is_some()));
}

#[test]
fn crosshair_shape_tabs_align_and_import_stays_contextual() {
    use crate::overlay_state::CrosshairStyle;
    let (mut rt, mut ui) = setup();
    let id = ModId::Crosshair;
    rt.active_mod_settings = Some(id);
    let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
    for (w, h) in [
        (854, 480),
        (1024, 760),
        (1440, 810),
        (1920, 960),
        (2560, 1440),
    ] {
        for zoom in [70, 100, 115, 150] {
            rt.store.prefs.interface_scale = zoom;
            build_overlay_full_batches(
                &mut rt,
                &mut ui,
                &OverlayTelemetry::default(),
                ScaledResolution::new(w, h, 0, false),
                -1.,
                -1.,
                Some(&font),
            );
            let cells: Vec<_> = ui
                .hits
                .iter()
                .filter(|h| {
                    matches!(
                        h.action,
                        HitAction::SetSegment(_, SegField::CrosshairStyle, _)
                    )
                })
                .collect();
            assert_eq!(cells.len(), 5);
            for pair in cells.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                assert!((a.x + a.w - b.x).abs() < 0.01 && (a.w - b.w).abs() < 0.01);
                assert_eq!((a.y, a.h), (b.y, b.h));
            }
            let size = ui
                .hits
                .iter()
                .find(|h| {
                    matches!(
                        h.action,
                        HitAction::DragSlider(_, SliderTarget::CrosshairSize, ..)
                    )
                })
                .unwrap();
            assert!((size.x - cells[0].x).abs() < 0.02);
        }
    }
    rt.store.prefs.interface_scale = 100;
    for shape in [
        CrosshairStyle::Plus,
        CrosshairStyle::Dot,
        CrosshairStyle::Circle,
        CrosshairStyle::Png,
        CrosshairStyle::Pixels,
    ] {
        rt.store.profile_mut().get_mut(id).reticle.style = shape;
        render(&mut rt, &mut ui, 2., [0.; 2]);
        let imports = ui
            .hits
            .iter()
            .filter(|h| h.action == HitAction::Studio(StudioAction::Import))
            .count();
        assert_eq!(
            imports,
            usize::from(matches!(
                shape,
                CrosshairStyle::Png | CrosshairStyle::Pixels
            ))
        );
    }
}

#[test]
fn unbind_clears_only_the_current_shortcut_and_leaves_the_key_field_available() {
    let (mut rt, mut ui) = setup();
    let slot = KeybindSlot::Freelook;
    rt.active_mod_settings = Some(ModId::Freelook);
    let global = rt.keybind_value(slot).to_owned();
    rt.change_binding_scope(0.);
    assert!(rt.set_keybind_value(KeybindSlot::LookBack, String::new(), 0.1));
    assert!(rt.set_keybind_value(slot, "KeyV".into(), 0.2));
    let before = rt.store.profile().get(ModId::Freelook).clone();
    render(&mut rt, &mut ui, 1., [0.; 2]);
    let clear = at(&ui, |a| *a == HitAction::Unbind(slot));
    let field = at(&ui, |a| *a == HitAction::StartRebind(slot));
    assert!(clear[0] < field[0] && (clear[1] - field[1]).abs() < 0.01);
    click(&mut rt, &ui, clear, 1.1);
    assert!(rt.keybind_value(slot).is_empty());
    assert_eq!(rt.store.profile().get(ModId::Freelook), &before);
    assert!(rt.capturing_keybind.is_none());
    assert!(rt.dirty_save);
    let data = serde_json::to_vec(&rt.store).unwrap();
    let loaded = OverlayRuntime::new(serde_json::from_slice(&data).unwrap());
    assert!(loaded.keybind_value(slot).is_empty());
    render(&mut rt, &mut ui, 1.2, [0.; 2]);
    assert!(!ui.hits.iter().any(|h| h.action == HitAction::Unbind(slot)));
    assert_eq!(at(&ui, |a| *a == HitAction::StartRebind(slot)), field);
    click(&mut rt, &ui, field, 1.3);
    assert_eq!(rt.capturing_keybind, Some(slot));
    handle_overlay_input(
        &mut rt,
        &ui,
        &OverlayInput {
            now_secs: 1.4,
            last_pressed_key: Some("KeyV"),
            ..Default::default()
        },
        "",
    );
    assert_eq!(rt.keybind_value(slot), "KeyV");
    rt.change_binding_scope(1.5);
    assert_eq!(rt.keybind_value(slot), global);
}

#[test]
fn unbind_handles_default_keys_without_leaving_the_menu_unreachable() {
    let (mut rt, mut ui) = setup();
    rt.active_mod_settings = None;
    rt.page = OverlayPage::Keybinds;
    render(&mut rt, &mut ui, 1., [0.; 2]);
    let menu = rt.keybind_value(KeybindSlot::OpenMenu).to_owned();
    assert!(
        !ui.hits
            .iter()
            .any(|h| h.action == HitAction::Unbind(KeybindSlot::OpenMenu))
    );
    let clear = at(&ui, |a| *a == HitAction::Unbind(KeybindSlot::Zoom));
    click(&mut rt, &ui, clear, 1.1);
    assert_eq!(rt.keybind_value(KeybindSlot::Zoom), "");
    assert_eq!(rt.keybind_value(KeybindSlot::OpenMenu), menu);
    render(&mut rt, &mut ui, 1.2, [0.; 2]);
    let reset = at(&ui, |a| *a == HitAction::ResetKeybind(KeybindSlot::Zoom));
    click(&mut rt, &ui, reset, 1.3);
    assert_eq!(
        rt.keybind_value(KeybindSlot::Zoom),
        KeybindSlot::Zoom.default_key()
    );
}

#[test]
fn fullbright_supports_numeric_editing_and_individual_reset() {
    use crate::details::Field;
    let (mut rt, mut ui) = setup();
    let id = ModId::Fullbright;
    rt.active_mod_settings = Some(id);
    rt.store.profile_mut().get_mut(id).enabled = true;
    rt.store
        .profile_mut()
        .get_mut(id)
        .set(Field::LightFade, 450);
    render(&mut rt, &mut ui, 2., [0.; 2]);
    let target = SliderTarget::Fine(Field::Brightness);
    let pos = at(&ui, |a| *a == HitAction::EditValue(target));
    click(&mut rt, &ui, pos, 2.1);
    handle_overlay_input(
        &mut rt,
        &ui,
        &OverlayInput {
            now_secs: 2.2,
            enter_pressed: true,
            paste_text: Some("50+15"),
            ..Default::default()
        },
        "",
    );
    assert_eq!(rt.store.profile().get(id).val(Field::Brightness), 65);
    let track = ui
        .hits
        .iter()
        .find(|r| matches!(r.action,HitAction::DragSlider(_,t,..) if t==target))
        .unwrap();
    let mouse = [track.x - 70., track.y + track.h * 0.5];
    render(&mut rt, &mut ui, 2.3, mouse);
    let reset = at(&ui, |a| {
        *a == HitAction::Restore(id, Restore::Slider(target))
    });
    click(&mut rt, &ui, reset, 2.4);
    let cfg = rt.store.profile().get(id);
    assert_eq!(cfg.val(Field::Brightness), 100);
    assert!(cfg.enabled);
    assert_eq!(cfg.val(Field::LightFade), 450);
}

#[test]
fn new_huds_are_findable_editable_and_survive_profile_sharing() {
    use crate::details::Field;
    let (mut rt, mut ui) = setup();
    for id in ModId::ALL.into_iter().filter(|id| id.is_readout()) {
        assert!(menu::matches_query(id, &id.meta().name.to_lowercase()));
        rt.active_mod_settings = Some(id);
        rt.option_search.clear();
        render(&mut rt, &mut ui, 4., [0.; 2]);
        let scale = ui.hits.iter().any(
            |r| matches!(r.action,HitAction::DragSlider(owner,SliderTarget::Scale,..) if owner==id),
        );
        assert!(scale, "{id:?} missing scale");
        rt.option_search = "Hide with F3".into();
        render(&mut rt, &mut ui, 4.5, [0.; 2]);
        let control = at(&ui, |a| {
            *a == HitAction::Studio(StudioAction::Toggle(Field::HideOnDebug))
        });
        click(&mut rt, &ui, control, 4.6);
        assert_eq!(rt.store.profile().get(id).val(Field::HideOnDebug), 1);
    }
    let code = rt.export_active_profile_share_code().unwrap();
    let mut dst = OverlayRuntime::default();
    dst.import_profile_share_code(&code, 4.8).unwrap();
    for id in ModId::ALL.into_iter().filter(|id| id.is_readout()) {
        assert_eq!(dst.store.profile().get(id).val(Field::HideOnDebug), 1);
    }
}
