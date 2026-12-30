use super::*;
use crate::overlay_state::OverlayStore;

#[test]
fn gallery_russian_setting_search_and_keyboard_favorite() {
    let mut rt = OverlayRuntime::default();
    rt.open_menu();
    let mut ui = OverlayUiState::default();
    let res = ScaledResolution::new(1920, 1080, 0, false);
    let render = |rt: &mut OverlayRuntime, ui: &mut OverlayUiState| {
        build_overlay_full_batches(rt, ui, &Default::default(), res, -1., -1., None);
    };
    render(&mut rt, &mut ui);
    let key = |rt: &mut OverlayRuntime, ui: &OverlayUiState, key| {
        handle_overlay_input(
            rt,
            ui,
            &OverlayInput {
                last_pressed_key: Some(key),
                ctrl_down: key == "KeyK",
                enter_pressed: key == "Enter",
                ..Default::default()
            },
            "",
        );
    };
    key(&mut rt, &ui, "ArrowRight");
    key(&mut rt, &ui, "ArrowDown");
    assert_eq!(rt.keyboard_mod, Some(ModId::ItemPhysics));
    key(&mut rt, &ui, "KeyF");
    assert!(rt.store.prefs.favorites.contains(&ModId::ItemPhysics));
    key(&mut rt, &ui, "KeyK");
    let typed = "ЗАЗОР".chars().collect::<Vec<_>>();
    handle_overlay_input(
        &mut rt,
        &ui,
        &OverlayInput {
            typed_chars: &typed,
            ..Default::default()
        },
        "",
    );
    render(&mut rt, &mut ui);
    assert_eq!(menu::visible_match(&rt, ModId::Crosshair), Some("Gap"));
    key(&mut rt, &ui, "Enter");
    assert_eq!(rt.active_mod_settings, Some(ModId::Crosshair));
    assert!(!rt.search_focused);
    assert_eq!(
        menu::setting_match(ModId::Crosshair, "crosshair gap"),
        Some("Gap")
    );
}

#[test]
fn filtered_option_search_preserves_folds_and_switches_are_independent() {
    let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
    let mut rt = OverlayRuntime::default();
    rt.open_menu();
    let mut ui = OverlayUiState::default();
    let render = |rt: &mut OverlayRuntime, ui: &mut OverlayUiState| {
        build_overlay_full_batches(
            rt,
            ui,
            &OverlayTelemetry {
                elapsed_secs: 2.,
                ..Default::default()
            },
            ScaledResolution::new(1440, 840, 0, false),
            -1.,
            -1.,
            Some(&font),
        );
    };
    let click = |rt: &mut OverlayRuntime, ui: &OverlayUiState, check: fn(&HitAction) -> bool| {
        let hit = ui.hits.iter().find(|h| check(&h.action)).unwrap();
        handle_overlay_input(
            rt,
            ui,
            &OverlayInput {
                mouse_x: hit.x + hit.w * 0.5,
                mouse_y: hit.y + hit.h * 0.5,
                left_pressed: true,
                ..Default::default()
            },
            "",
        );
    };
    render(&mut rt, &mut ui);
    render(&mut rt, &mut ui);
    let on = rt.store.profile().get(ModId::Crosshair).enabled;
    click(&mut rt, &ui, |a| {
        matches!(a, HitAction::ToggleMod(ModId::Crosshair))
    });
    assert_ne!(on, rt.store.profile().get(ModId::Crosshair).enabled);
    assert_eq!(rt.active_mod_settings, None);
    click(&mut rt, &ui, |a| {
        matches!(a, HitAction::OpenModSettings(ModId::Crosshair))
    });
    render(&mut rt, &mut ui);
    let gap = |ui: &OverlayUiState| {
        ui.hits.iter().any(|r| {
            matches!(
                r.action,
                HitAction::DragSlider(_, crate::overlay_state::SliderTarget::CrosshairGap, _, _)
            )
        })
    };
    assert!(gap(&ui));
    click(
        &mut rt,
        &ui,
        |a| matches!(a,HitAction::FoldSection(_,s) if s=="RETICLE"),
    );
    render(&mut rt, &mut ui);
    assert!(!gap(&ui));
    click(&mut rt, &ui, |a| matches!(a, HitAction::FilterOptions));
    handle_overlay_input(
        &mut rt,
        &ui,
        &OverlayInput {
            paste_text: Some("зазор"),
            ..Default::default()
        },
        "",
    );
    render(&mut rt, &mut ui);
    assert!(gap(&ui));
    assert_eq!(
        ui.hits
            .iter()
            .filter(|r| matches!(r.action, HitAction::DragSlider(..)))
            .count(),
        1
    );
    handle_overlay_input(
        &mut rt,
        &ui,
        &OverlayInput {
            escape_pressed: true,
            ..Default::default()
        },
        "",
    );
    render(&mut rt, &mut ui);
    assert_eq!(rt.active_mod_settings, Some(ModId::Crosshair));
    assert!(!gap(&ui));
}

#[test]
fn rose_settings_all_sizes() {
    let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
    for (w, h) in [
        (854, 480),
        (1280, 720),
        (1366, 768),
        (1440, 840),
        (1792, 868),
        (1920, 1080),
        (2560, 1440),
        (3840, 2160),
    ] {
        let mut overflow = vec![];
        for id in ModId::ALL {
            let mut rt = OverlayRuntime::default();
            rt.open_menu();
            rt.active_mod_settings = Some(id);
            let mut ui = OverlayUiState::default();
            let frame = build_overlay_full_batches(
                &mut rt,
                &mut ui,
                &OverlayTelemetry {
                    elapsed_secs: 2.,
                    ..Default::default()
                },
                ScaledResolution::new(w, h, 0, false),
                -1.,
                -1.,
                Some(&font),
            );
            assert!(frame.batches.iter().all(|(_, d)| {
                d.vertices
                    .iter()
                    .all(|v| v.pos.iter().all(|c| c.is_finite()))
            }));
            if ui.max_scroll_y > ui.scroll_area.unwrap()[3] * 0.01 {
                overflow.push(id);
            }
        }
        assert!(overflow.len() <= 7, "{w}x{h}: {overflow:?}");
        println!("{w} {h} {} {:?}", overflow.len(), overflow);
    }
}

#[test]
fn centered_labels_use_visible_ink_in_both_languages() {
    use crate::modern_font::ModernFontAtlas;
    let font = ModernFontAtlas::try_load_bundled().unwrap();
    for size in [11., 14.1, 16., 19.5, 26., 34.] {
        for name in [
            "FPS",
            "Toggle Sprint",
            "Keystrokes",
            "Ping",
            "Прицел",
            "Шрифт",
            "Ёжик",
        ] {
            let mut canvas = canvas::Canvas::new(Some(&font));
            canvas.modern_menu = true;
            canvas.text_centered_in(
                23.25, 8.75, 327.5, 62., size, false, true, name, WHITE, false,
            );
            let vertices = &canvas.batches.batches[0].1.vertices;
            for (dim, target) in [(0, 187.), (1, 39.75)] {
                let lo = vertices
                    .iter()
                    .map(|v| v.pos[dim])
                    .fold(f32::INFINITY, f32::min);
                let hi = vertices
                    .iter()
                    .map(|v| v.pos[dim])
                    .fold(f32::NEG_INFINITY, f32::max);
                assert!(
                    ((lo + hi) * 0.5 - target).abs() <= 0.501,
                    "{name} / {size} / {dim}"
                );
            }
        }
    }
}

#[test]
fn wordmark_is_centered_on_the_whole_rail() {
    let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
    for (w, h) in [
        (854, 480),
        (1280, 720),
        (1366, 768),
        (1440, 840),
        (1920, 1080),
        (2052, 1025),
        (2560, 1440),
        (3840, 2160),
    ] {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        let mut ui = OverlayUiState::default();
        let batch = build_overlay_full_batches(
            &mut rt,
            &mut ui,
            &OverlayTelemetry {
                elapsed_secs: 2.,
                ..Default::default()
            },
            ScaledResolution::new(w, h, 0, false),
            -1.,
            -1.,
            Some(&font),
        );
        let frame = ui
            .hits
            .iter()
            .find(|r| matches!(r.action, HitAction::ModalConsume))
            .unwrap();
        let search = ui
            .hits
            .iter()
            .find(|r| matches!(r.action, HitAction::FocusSearch))
            .unwrap();
        let area = ui.scroll_area.unwrap();
        let inset = frame.x + frame.w - area[0] - area[2];
        let cx = (frame.x + area[0] - inset) * 0.5;
        let cy = search.y + search.h * 0.5;
        let quad = batch
            .batches
            .iter()
            .flat_map(|(_, b)| b.vertices.chunks_exact(4))
            .find(|q| {
                q[0].uv[0] >= 0.
                    && q[0].pos[0] < cx
                    && q[2].pos[0] > cx
                    && q[0].pos[1] < cy
                    && q[2].pos[1] > cy
                    && q[0].color[3] > 0.95
                    && (q[2].pos[0] - q[0].pos[0]) > 50.
            })
            .unwrap();
        // Include the wing and the gap in the optical center of the lockup.
        let actual = quad[0].pos[0] + (quad[2].pos[0] - quad[0].pos[0]) * 0.5
            - (quad[2].pos[1] - quad[0].pos[1])*0.73;
        assert!(
            (actual - cx).abs() < 0.6 && ((quad[0].pos[1] + quad[2].pos[1]) * 0.5 - cy).abs() < 0.6,
            "{w}x{h}"
        );
    }
}

#[test]
fn settings_feedback_is_continuous_and_respects_reduced_motion() {
    use super::detail::Part;
    let mut m = motion::Motion::default();
    let mut rt = OverlayRuntime::default();
    rt.open_menu();
    let advance = |m: &mut motion::Motion, rt: &OverlayRuntime, t| {
        m.advance(
            rt,
            &OverlayTelemetry {
                elapsed_secs: t,
                ..Default::default()
            },
        )
    };
    advance(&mut m, &rt, 1.);
    for part in [
        Part::Reset(2),
        Part::Heading(1),
        Part::Header(0),
        Part::Selection(100),
        Part::FilterFocus,
        Part::Swatch(0, 2),
    ] {
        assert_eq!(m.over(part, false), 0.);
    }
    advance(&mut m, &rt, 1.016);
    for part in [
        Part::Reset(2),
        Part::Heading(1),
        Part::Header(0),
        Part::Selection(100),
        Part::FilterFocus,
        Part::Swatch(0, 2),
    ] {
        let p = m.over(part, true);
        assert!(p > 0. && p < 1.);
    }
    rt.store.prefs.reduce_motion = true;
    advance(&mut m, &rt, 1.033);
    assert_eq!(m.over(Part::Reset(2), true), 1.);
    assert_eq!(m.over(Part::Header(0), false), 0.);
    assert_eq!(m.weather_clock(true), 0.);
}

#[test]
fn clock_toolbar_and_advanced_section_stay_independent_of_text() {
    let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
    for (w, h) in [
        (854, 480),
        (1280, 720),
        (1440, 840),
        (1920, 1080),
        (2560, 1440),
    ] {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        rt.active_mod_settings = Some(ModId::Clock);
        assert!(rt.folded.contains(&(ModId::Clock, "TEXT".into())));
        let mut ui = OverlayUiState::default();
        let render = |ui: &mut OverlayUiState, rt: &mut OverlayRuntime, t| {
            build_overlay_full_batches(
                rt,
                ui,
                &OverlayTelemetry {
                    elapsed_secs: t,
                    ..Default::default()
                },
                ScaledResolution::new(w, h, 0, false),
                -1.,
                -1.,
                Some(&font),
            );
        };
        render(&mut ui, &mut rt, 1.);
        let mut controls = ui
            .hits
            .iter()
            .filter(|h| {
                matches!(
                    h.action,
                    HitAction::FilterOptions
                        | HitAction::StartRebind(_)
                        | HitAction::ResetMod(_)
                        | HitAction::JumpToModInEditor(_)
                        | HitAction::ToggleMod(_)
                )
            })
            .collect::<Vec<_>>();
        controls.sort_by(|a, b| a.x.total_cmp(&b.x));
        assert_eq!(controls.len(), 5);
        for pair in controls.windows(2) {
            assert!(pair[0].x + pair[0].w <= pair[1].x + 0.01);
            assert!((pair[0].y + pair[0].h * 0.5 - pair[1].y - pair[1].h * 0.5).abs() < 0.1);
        }
        let adv = ui
            .hits
            .iter()
            .find(|r| matches!(r.action, HitAction::Studio(StudioAction::Advanced)))
            .unwrap();
        handle_overlay_input(
            &mut rt,
            &ui,
            &OverlayInput {
                left_pressed: true,
                mouse_x: adv.x + adv.w * 0.5,
                mouse_y: adv.y + adv.h * 0.5,
                ..Default::default()
            },
            "",
        );
        for i in 1..=24 {
            render(&mut ui, &mut rt, 1. + i as f64 / 40.);
        }
        assert_eq!(rt.studio.advanced, Some(ModId::Clock));
        assert!((ui.max_scroll_y - rt.scroll_y).abs() < 0.5);
        assert!(ui.hits.iter().any(|r| matches!(
            r.action,
            HitAction::DragSlider(
                _,
                crate::overlay_state::SliderTarget::Fine(crate::details::Field::Blur),
                ..
            )
        )));
        assert!(
            !ui.hits
                .iter()
                .any(|r| matches!(r.action, HitAction::SetSegment(_, SegField::Font, _)))
        );
    }
}

#[test]
fn legacy_profiles_always_open_gallery_with_live_controls() {
    let store: OverlayStore =
        serde_json::from_str(r#"{"prefs":{"glass_menu":true,"catalog_list":true,"gallery_cards":false,"native_pin":false,"native_preview":false,"head_3d":false,"sidebar_search":true}}"#).unwrap();
    let mut rt = OverlayRuntime::new(store);
    rt.open_menu();
    let mut ui = OverlayUiState::default();
    let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
    let render = |rt: &mut OverlayRuntime, ui: &mut OverlayUiState| {
        build_overlay_full_batches(
            rt,
            ui,
            &OverlayTelemetry {
                elapsed_secs: 2.,
                ..Default::default()
            },
            ScaledResolution::new(1920, 1080, 0, false),
            -2.,
            -2.,
            Some(&font),
        );
    };
    rt.store.prefs.favorites.insert(ModId::Zoom);
    render(&mut rt,&mut ui);
    assert_eq!(ui.catalog_columns,4);
    let first=ui.hits.iter().find(|r| matches!(r.action,HitAction::OpenModSettings(_))).unwrap();
    assert_eq!(first.action,HitAction::OpenModSettings(ModId::Zoom));
    rt.page=OverlayPage::Preferences;
    render(&mut rt,&mut ui);
    assert!(ui.hits.iter().any(|r|r.action==HitAction::TogglePref(PrefField::SidebarSearch)));
    let data=serde_json::to_string(&rt.store).unwrap();
    for retired in ["catalog_list","gallery_cards","native_pin","native_preview","head_3d"] {
        assert!(!data.contains(retired));
    }
    let mut loaded = OverlayRuntime::new(serde_json::from_str(&data).unwrap());
    loaded.open_menu();
    loaded.active_mod_settings = Some(ModId::Clock);
    render(&mut loaded, &mut ui);
    assert!(ui.hits.iter().any(|r| matches!(r.action, HitAction::FilterOptions)));
    assert!(ui.hits.iter().any(|r| matches!(r.action, HitAction::FoldSection(..))));
}

#[test]
fn gallery_hit_regions_stay_in_view_at_every_menu_scale() {
    let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
    for (w, h) in [
        (640, 480),
        (1280, 720),
        (1366, 768),
        (1920, 1080),
        (3440, 1440),
    ] {
        for scale in crate::overlay_state::INTERFACE_SCALES {
            for glass in [false, true] {
                let mut rt = OverlayRuntime::default();
                rt.open_menu();
                rt.store.prefs.glass_menu = glass;
                rt.store.prefs.interface_scale = scale;
                let mut ui = OverlayUiState::default();
                let draw = |rt: &mut OverlayRuntime, ui: &mut OverlayUiState| {
                    build_overlay_full_batches(
                        rt,
                        ui,
                        &OverlayTelemetry {
                            elapsed_secs: 2.,
                            ..Default::default()
                        },
                        ScaledResolution::new(w, h, 0, false),
                        -1.,
                        -1.,
                        Some(&font),
                    );
                };
                draw(&mut rt, &mut ui);
                let [left, top, width, height] = ui.scroll_area.unwrap();
                let cols = ui.catalog_columns;
                assert!(matches!(cols, 3 | 4));
                let cards: Vec<_> = ui
                    .hits
                    .iter()
                    .filter(|h| matches!(h.action, HitAction::OpenModSettings(_)))
                    .collect();
                // The gallery reveals the beginning of the next row. Hit boxes are clipped.
                assert!(cards.len() >= 2 * cols);
                assert_eq!(cards.len() % cols, 0);
                for card in cards {
                    let HitAction::OpenModSettings(id) = card.action else {
                        unreachable!()
                    };
                    assert!(card.y >= top - 0.1 && card.y + card.h <= top + height + 0.1);
                    // A partial row can show the check without revealing the caption yet.
                    let toggles = || ui.hits.iter().filter(|r| matches!(r.action,HitAction::ToggleMod(m) if m==id));
                    let badge = toggles().find(|r| r.w < card.w * 0.5).unwrap();
                    assert!(badge.x >= card.x + 0.5 * card.w && badge.x + badge.w <= card.x + card.w + 0.1);
                    assert!(badge.y >= top - 0.1 && badge.y + badge.h <= top + height + 0.1);
                    let Some(bar) = toggles().find(|r| r.w >= 0.5 * card.w) else {
                        assert!(card.h < ui.catalog_height && card.y + card.h >= top + height - 0.1);
                        continue;
                    };
                    let star = ui
                        .hits
                        .iter()
                        .find(|r| matches!(r.action,HitAction::ToggleFavorite(m) if m==id))
                        .unwrap();
                    assert!(
                        bar.x >= left - 0.1
                            && bar.x + bar.w <= left + width + 0.1
                            && star.y >= top
                            && star.y + star.h < bar.y
                    );
                    assert!(bar.y + bar.h <= top + height + 0.1);
                    let inset=bar.x-card.x;
                    let opposite=card.x+card.w-(bar.x+bar.w);
                    assert!(inset>=2.4 && opposite>=2.4 && (inset-opposite).abs()<=1.01);
                    assert!(bar.w>0.85*card.w);
                }
                rt.scroll_y = ui.max_scroll_y;
                draw(&mut rt, &mut ui);
                assert!(
                    ui.hits
                        .iter()
                        .any(|hit| matches!(hit.action, HitAction::ToggleMod(ModId::ItemCounter)))
                );
            }
        }
    }
}

#[test]
fn gallery_caption_uses_its_own_surface_and_wordmark_follows_the_palette() {
    use crate::menus::TitleTheme;
    let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
    let mut marks = Vec::new();
    for palette in [TitleTheme::Violet, TitleTheme::Light] {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
    rt.category=ModCategory::Hud;
        rt.set_menu_palette(Some(palette), 0.);
        rt.store.profile_mut().get_mut(ModId::Keystrokes).enabled = true;
        let mut ui = OverlayUiState::default();
        let out = build_overlay_full_batches(
            &mut rt,
            &mut ui,
            &OverlayTelemetry {
                elapsed_secs: 2.,
                ..Default::default()
            },
            ScaledResolution::new(1440, 840, 0, false),
            -2.,
            -2.,
            Some(&font),
        );
        let strip = ui
            .hits
            .iter()
            .find(|h| matches!(h.action, HitAction::ToggleMod(ModId::Keystrokes)))
            .unwrap();
        let atlas = out
            .batches
            .iter()
            .filter(|(tex, _)| matches!(tex, ScreenTexture::DynamicUiIcon(_)));
        let glyph = atlas
            .clone()
            .flat_map(|(_, d)| &d.vertices)
            .find(|v| v.uv[0] >= 0. && strip.contains(v.pos[0], v.pos[1]))
            .unwrap();
        // Modern menus batch solid panels and glyphs into the same atlas.
        // The inset button keeps its painted and interactive bounds together.
        let body=ui.hits.iter().find(|r| r.action==HitAction::OpenModSettings(ModId::Keystrokes)).unwrap();
        assert!(strip.x>body.x && strip.x+strip.w<body.x+body.w && strip.y+strip.h<body.y+body.h);
        let x = strip.x + strip.w * 0.5;
        let y = strip.y + strip.h;
        let quad = out.batches.iter()
            .flat_map(|(_, d)| d.vertices.chunks_exact(4))
            .filter(|q| q[0].uv == crate::quad::SOLID_UV && q[0].color[3] > 0.99)
            .find(|q| q[0].pos[0] >= strip.x-0.01 && q[2].pos[0] <= strip.x + strip.w+0.01 &&
                q[0].pos[0] <= x && q[2].pos[0] >= x &&
                q[0].pos[1] >= strip.y-0.01 && (q[2].pos[1]-y).abs()<0.01)
            .expect("caption must be flush with the bottom edge");
        let center = motion::mix(quad[0].color, quad[2].color, 0.5);
        assert_eq!(glyph.color, catalog::on_fill(center));
        let ink = catalog::luminance(glyph.color);
        for vertex in quad {
            let bg = catalog::luminance(vertex.color);
            assert!((ink.max(bg) + 0.05) / (ink.min(bg) + 0.05) >= 4.5);
        }
        let hits: Vec<_> = ui.hits.iter().filter(|h|
            matches!(h.action, HitAction::ToggleMod(ModId::Keystrokes))).collect();
        assert_eq!(hits.len(), 2);
        let badge = hits[1];
        assert!(badge.y + badge.h < strip.y && badge.x > strip.x + strip.w * 0.5);
        let logo = atlas
            .flat_map(|(_, d)| d.vertices.chunks_exact(4))
            .find(|q| {
                q[0].uv[0] > 0.
                    && q[0].pos[0] < strip.x
                    && q[0].pos[1] < strip.y
                    && q[0].color[3] > 0.95
                    && q[1].pos[0] - q[0].pos[0] > 70.
            })
            .unwrap();
        marks.push(logo[0].color);
    }
    assert_ne!(marks[0], marks[1]);
}

#[test]
fn legacy_dusk_snapshot_round_trips_without_replacing_other_preferences() {
    let mut rt = OverlayRuntime::default();
    rt.open_menu();
    rt.store.prefs.native_menu = true;
    rt.store.prefs.glass_menu = false;
    rt.store.prefs.sidebar_layout = crate::overlay_state::SidebarLayout::Compact;
    rt.store.prefs.menu_density = -1;
    rt.store.prefs.menu_corners = -1;
    rt.store.prefs.custom_accent = Some([34, 96, 142]);
    rt.store.prefs.menu_background = [12, 21, 42];
    let mut original = rt.store.clone();
    rt.store.prefs.toggle_dusk();
    assert!(rt.store.prefs.catalog_layout() && rt.store.prefs.wide_sidebar());
    assert_eq!(rt.store.accent_rgb(), [240,156,169]);
    rt.store.prefs.reduce_motion = true;
    original.prefs.reduce_motion = true;
    let serialized = serde_json::to_string(&rt.store).unwrap();
    let mut loaded=OverlayRuntime::new(serde_json::from_str(&serialized).unwrap());
    loaded.open_menu();
    loaded.page=OverlayPage::Preferences;
    loaded.store.prefs.toggle_dusk();
    assert_eq!(loaded.store, original);
}

#[test]
fn exact_accent_and_surface_colors_survive_rendering() {
    let mut rt=OverlayRuntime::default();
    rt.open_menu();
    for rgb in [[124,92,255],[255,0,0],[0,0,0],[255,255,255],[38,44,62]] {
        ColorTarget::Accent.apply(&mut rt,rgb,0.);
        ColorTarget::CardBackground.apply(&mut rt,rgb,0.);
        ColorTarget::MenuBackground.apply(&mut rt,rgb,0.);
        let expected=crate::overlay_state::rgb_u8(rgb,1.);
        assert_eq!(catalog::accent(&rt),expected);
        let theme=native::Theme::new(&rt);
        assert_eq!(theme.base,expected);
        assert_eq!(theme.card,expected);
        if rgb==[255,255,255] {assert!(rt.store.prefs.light_menu());}
    }
}

#[test]
fn dusk_density_and_last_row_track_keyboard_and_wheel() {
    let mut rt=OverlayRuntime::default();
    rt.open_menu();
    rt.store.prefs.toggle_dusk();
    rt.store.prefs.reduce_motion=true;
    let mut ui=OverlayUiState::default();
    for (w,h) in [(854,480),(1280,720),(1920,1080),(2560,1385)] {
        let res=ScaledResolution::new(w,h,0,false);
        let mut previous=0.;
        let draw=|rt:&mut OverlayRuntime,ui:&mut OverlayUiState| {
            build_overlay_full_batches(rt,ui,&Default::default(),res,-1.,-1.,None);
        };
        for density in [-1,0,1] {
            rt.store.prefs.menu_density=density;
            rt.scroll_y=0.;
            rt.keyboard_mod=None;
            draw(&mut rt,&mut ui);
            assert!(ui.catalog_pitch>previous);
            previous=ui.catalog_pitch;
            let [x,y,_,h]=ui.scroll_area.unwrap();
            let step=ui.catalog_pitch;
            handle_overlay_input(&mut rt,&ui,&OverlayInput {mouse_x:x+10.,mouse_y:y+10.,scroll_delta:-1,..Default::default()},"");
            assert!((rt.scroll_y-step).abs()<0.1);
            for _ in ModId::ALL {
                handle_overlay_input(&mut rt,&ui,&OverlayInput {last_pressed_key:Some("ArrowRight"),..Default::default()},"");
                draw(&mut rt,&mut ui);
            }
            let last=*ModId::ALL.last().unwrap();
            assert_eq!(rt.keyboard_mod,Some(last));
            let hit=ui.hits.iter().find(|r| r.action==HitAction::OpenModSettings(last)).unwrap();
            assert!((hit.h-ui.catalog_height).abs()<0.1 && hit.y+hit.h<=y+h+0.1);
        }
    }
}


#[test]
fn wide_sidebar_styles_remain_independent_of_card_view_and_surface() {
    use crate::overlay_state::SidebarLayout;
    let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
    let mut rt = OverlayRuntime::default();
    rt.open_menu();
    rt.store.prefs.toggle_dusk();
    rt.store.prefs.reduce_motion = true;
    let mut ui = OverlayUiState::default();
    for (width, height) in [(640, 480), (854, 480), (1440, 840), (2560, 1385)] {
        for scale in crate::overlay_state::INTERFACE_SCALES {
            let draw = |rt: &mut OverlayRuntime, ui: &mut OverlayUiState| {
                build_overlay_full_batches(rt, ui, &Default::default(),
                    ScaledResolution::new(width, height, 0, false), -1., -1., Some(&font));
            };
            for (native, glass) in [(false, true), (false, false), (true, false)] {
                rt.store.prefs.native_menu = native;
                rt.store.prefs.glass_menu = glass;
                rt.store.prefs.interface_scale = scale;
                for categories in [true, false] {
                    rt.page = OverlayPage::Preferences;
                    draw(&mut rt, &mut ui);
                    let hit = ui.hits.iter().find(|h| h.action == HitAction::SetSidebarCategories(categories)).unwrap();
                    let before = rt.store.prefs.clone();
                    handle_overlay_input(&mut rt, &ui, &OverlayInput {
                        mouse_x: hit.x + hit.w * 0.5,
                        mouse_y: hit.y + hit.h * 0.5,
                        left_pressed: true,
                        ..Default::default()
                    }, "");
                    let mut expected = before;
                    expected.sidebar_categories = Some(categories);
                    assert_eq!(rt.store.prefs, expected);
                    assert!(rt.dirty_save);
                    rt.page = OverlayPage::Mods;
                    for density in [-1,0,1] {
                        rt.store.prefs.menu_density=density;
                        draw(&mut rt, &mut ui);
                        let [left,top,..] = ui.scroll_area.unwrap();
                        let tabs: Vec<_> = ui.hits.iter().filter(|h| matches!(h.action,HitAction::SelectCategory(_))).collect();
                        assert_eq!(tabs.len(), ModCategory::ALL.len());
                        for tab in tabs {
                            if categories {
                                assert!(tab.x + tab.w < left);
                            } else {
                                assert!(tab.y + tab.h <= top && tab.x >= left - 0.1);
                            }
                        }
                    }
                    rt.store.prefs.sidebar_layout = SidebarLayout::Compact;
                    draw(&mut rt, &mut ui);
                    assert!(!rt.store.prefs.categories_in_sidebar());
                    rt.store.prefs.sidebar_layout = SidebarLayout::Wide;
                    assert_eq!(rt.store.prefs.categories_in_sidebar(),categories);
                }
            }
        }
    }
}

#[test]
fn sidebar_style_migrates_resets_and_round_trips() {
    use crate::overlay_state::SidebarLayout;
    let mut rt = OverlayRuntime::default();
    rt.store.prefs.sidebar_layout = SidebarLayout::Wide;
    assert!(!rt.store.prefs.categories_in_sidebar());
    rt.store.prefs.sidebar_categories=Some(true);
    assert!(rt.store.prefs.categories_in_sidebar());
    rt.store.prefs.sidebar_categories = Some(true);
    rt.store.prefs.toggle_dusk();
    assert!(!rt.store.prefs.categories_in_sidebar());
    rt.store.prefs.sidebar_categories = Some(true);
    let bytes = serde_json::to_vec(&rt.store).unwrap();
    let mut loaded = OverlayRuntime::new(serde_json::from_slice(&bytes).unwrap());
    assert!(loaded.store.prefs.categories_in_sidebar());
    Setting::SidebarStyle.reset(&mut loaded, 1.);
    assert!(!loaded.store.prefs.categories_in_sidebar());
    loaded.store.prefs.toggle_dusk();
    assert_eq!(loaded.store.prefs.sidebar_categories, Some(true));
}

#[test]
fn gallery_art_keeps_the_mod_symbol_in_every_hover_state() {
    use crate::modern_font::{ModernFontAtlas, PINNED_MODERN_FONT_ATLAS_KEY};
    let font = ModernFontAtlas::try_load_bundled().unwrap();
    let rt = OverlayRuntime::default();
    for id in ModId::ALL {
        let uv = icons::mod_symbol(id).at_size(48.);
        for amount in [0.02, 0.5, 1.] {
            let mut c = canvas::Canvas::overlay(Some(&font), &rt.store.prefs);
            let art = card_art::Art {
                id, ink: INK, accent: catalog::accent(&rt), amount, time: 0.37,
            };
            art.draw(&mut c, [120., 52.], 48.);
            let mut found = false;
            for (texture, batch) in &c.batches.batches {
                for vertex in &batch.vertices {
                    assert!(vertex.pos.iter().all(|n| n.is_finite()));
                    assert!(vertex.color.iter().all(|n| (0. ..=1.).contains(n)), "{id:?}");
                    assert!((0. ..=240.).contains(&vertex.pos[0]), "{id:?}");
                    assert!((0. ..=104.).contains(&vertex.pos[1]), "{id:?}");
                    if *texture == ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY)
                        && vertex.uv == [uv[0],uv[1]] && vertex.color[3]>0.9 {
                        found = true;
                    }
                }
            }
            assert!(found, "lost the original {id:?} icon at {amount}");
        }
    }
}

#[test]
fn every_mod_animates_the_icon_itself_in_small_and_large_views() {
    use crate::modern_font::{ModernFontAtlas, PINNED_MODERN_FONT_ATLAS_KEY};
    let font = ModernFontAtlas::try_load_bundled().unwrap();
    let rt = OverlayRuntime::default();
    for id in ModId::ALL {
        for side in [22., 48.] {
            let frame = |time| {
                let mut c = canvas::Canvas::overlay(Some(&font), &rt.store.prefs);
                let art = card_art::Art { id, ink: INK, accent: INK, amount: 1., time };
                art.draw(&mut c, [60., 52.], side);
                let mut points = Vec::new();
                for (texture, batch) in &c.batches.batches {
                    if *texture == ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY) {
                        for v in &batch.vertices {
                            // The solid shadow shares the atlas batch with Item Physics.
                            if v.uv[0] < 0. || v.uv[1] < 0. { continue; }
                            assert!(v.color[3] > 0.9, "{id:?} faded out");
                            points.push(v.pos);
                        }
                    }
                }
                assert!(!points.is_empty(), "{id:?}");
                points
            };
            assert_ne!(frame(0.10), frame(0.37), "{id:?} at {side}px");
        }
    }
}

#[test]
fn gallery_hover_ignores_fast_passes_and_reverses_without_resetting() {
    let mut rt = OverlayRuntime::default();
    rt.open_menu();
    let mut motion = motion::Motion::default();
    let id = ModId::ItemPhysics;
    let step = |m: &mut motion::Motion, rt: &OverlayRuntime, frame, hot, body| {
        let tel = OverlayTelemetry {elapsed_secs: 1. + frame as f64/60., ..Default::default()};
        m.advance(rt,&tel);
        m.card_hover(id,hot,body)
    };
    step(&mut motion,&rt,0,false,false);
    let (rim,art,_) = step(&mut motion,&rt,1,true,true);
    assert!(rim>0. && art==0.);
    assert_eq!(step(&mut motion,&rt,2,false,false).1,0.);
    for n in 3..25 { step(&mut motion,&rt,n,true,true); }
    let (rim, art, age) = step(&mut motion,&rt,25,true,false);
    assert!(rim>0.99 && (0.5..1.).contains(&art));
    let (_, resumed, next_age) = step(&mut motion,&rt,26,true,true);
    assert!(next_age>age && resumed>0.4);
    for n in 27..50 {step(&mut motion,&rt,n,false,false);}
    assert_eq!(step(&mut motion,&rt,50,false,false),(0.,0.,0.));
    rt.store.prefs.reduce_motion = true;
    assert_eq!(step(&mut motion,&rt,51,true,false),(1.,0.,0.));
}

#[test]
fn label_controls_commit_preview_cancel_and_reload_without_changing_other_widgets() {
    let mut rt = OverlayRuntime::default();
    rt.open_menu();
    rt.active_mod_settings = Some(ModId::Fps);
    let mut ui = OverlayUiState::default();
    let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
    let draw = |rt: &mut OverlayRuntime, ui: &mut OverlayUiState| {
        build_overlay_full_batches(rt, ui, &OverlayTelemetry {fps:240.,elapsed_secs:2.,..Default::default()},
            ScaledResolution::new(1280,720,0,false), -1., -1., Some(&font));
    };
    let click = |rt:&mut OverlayRuntime, ui:&OverlayUiState, action:StudioAction| {
        let h=ui.hits.iter().find(|h|h.action==HitAction::Studio(action)).unwrap();
        handle_overlay_input(rt,ui,&OverlayInput{
            left_pressed:true,mouse_x:h.x+h.w*0.5,mouse_y:h.y+h.h*0.5,..Default::default()
        },"");
    };
    draw(&mut rt,&mut ui);
    click(&mut rt,&ui,StudioAction::Label(false));
    handle_overlay_input(&mut rt,&ui,&OverlayInput{paste_text:Some("Test"),..Default::default()},"");
    draw(&mut rt,&mut ui);
    assert_eq!(rt.store.profile().get(ModId::Fps).hud.affixes,None);
    assert_eq!(ui.preview.as_ref().unwrap().store.profile().get(ModId::Fps).hud.label_parts(ModId::Fps)[0],"Test");
    handle_overlay_input(&mut rt,&ui,&OverlayInput{escape_pressed:true,..Default::default()},"");
    assert_eq!(rt.active_mod_settings, Some(ModId::Fps));
    assert_eq!(rt.store.profile().get(ModId::Fps).hud.affixes,None);
    click(&mut rt,&ui,StudioAction::Label(false));
    handle_overlay_input(&mut rt,&ui,&OverlayInput{backspace_pressed:true,..Default::default()},"");
    click(&mut rt,&ui,StudioAction::Label(true));
    handle_overlay_input(&mut rt,&ui,&OverlayInput{typed_chars:&['F','P','S'],..Default::default()},"");
    handle_overlay_input(&mut rt,&ui,&OverlayInput{enter_pressed:true,..Default::default()},"");
    click(&mut rt,&ui,StudioAction::Brackets);
    let stored:OverlayStore=serde_json::from_slice(&serde_json::to_vec(&rt.store).unwrap()).unwrap();
    assert_eq!(stored.profile().get(ModId::Fps).hud.format_value(ModId::Fps,"240"),"[240 FPS]");
    assert_eq!(stored.profile().get(ModId::Ping).hud.format_value(ModId::Ping,"45"),"Ping 45 ms");
}

#[test]
fn label_defaults_keep_legacy_cps_caption_and_units() {
    use ModId::*;
    for (id, value, expected) in [(Cps,"2 | 4","CPS 2 | 4"), (Fps,"31","FPS 31"),
        (Ping,"27","Ping 27 ms"), (Clock,"22:45","22:45"), (Coordinates,"1 / 2 / 3","XYZ 1 / 2 / 3")] {
        let mut cfg=ModConfig::default_for(id);
        assert_eq!(cfg.hud.format_value(id,value),expected);
        if id==Cps {
            cfg.hud.caption="Clicks".to_owned();
            assert_eq!(cfg.hud.format_value(id,value),"Clicks 2 | 4");
        }
        cfg.hud.affixes=Some(["#".into(),"%".into()]);
        assert_eq!(cfg.hud.format_value(id,value),format!("#{value}%"));
        if id==Ping {
            cfg.hud.show_label=false;
            assert_eq!(cfg.hud.format_value(id,value),"27 ms");
        }
    }
}

#[test]
fn studio_previews_never_draw_cached_terrain_after_leaving_zoom() {
    use crate::overlay_state::ModId::*;
    let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
    let mut rt = OverlayRuntime::default();
    let mut ui = OverlayUiState::default();
    rt.open_menu();
    rt.store.prefs.reduce_motion = true;
    for id in [WavyCapes, SkinLayers, ItemPhysics, BlockHighlight, Crosshair] {
        rt.active_mod_settings = Some(id);
        let batches = build_overlay_full_batches(&mut rt, &mut ui,
            &OverlayTelemetry {elapsed_secs:2., ..Default::default()},
            ScaledResolution::new(1280,720,0,false), -1., -1., Some(&font));
        assert!(batches.batches.iter().all(|(texture,_)|
            !matches!(texture, ScreenTexture::DynamicUiIcon(WEATHER_RAIN | WEATHER_SNOW | ROOM_KEY))), "{id:?}");
        if id == Crosshair {
            assert_eq!(native_preview_scene(&rt), None);
            assert!(!ui.hits.iter().any(|h|h.action == HitAction::Studio(StudioAction::Scene(3))));
        }
    }
}

#[test]
fn mirrored_strokes_are_single_history_entries_and_do_not_leak_between_profiles() {
    let mut tools = pixel_tools::PixelTools::default();
    let mut mask = vec![];
    tools.sync("one",&mask);
    tools.mirror=[true,true];
    tools.start(&mut mask,4,4);
    tools.paint(&mut mask,7,7);
    tools.release();
    assert_eq!(mask[4], (1<<4)|(1<<10));
    assert_eq!(mask[10],mask[4]);
    assert_eq!(mask[5],(1<<5)|(1<<9));
    assert_eq!(mask[7],1<<7);
    let expected=mask.clone();
    assert!(tools.step(&mut mask,false));
    assert!(mask.is_empty());
    assert!(tools.step(&mut mask,true));
    assert_eq!(mask,expected);
    tools.start(&mut mask,7,7);
    assert_eq!(mask[7],0);
    tools.step(&mut mask,false);
    tools.clear(&mut mask);
    assert!(!tools.step(&mut mask,true));
    assert!(tools.step(&mut mask,false));
    assert_eq!(mask,expected);
    tools.sync("two",&mask);
    assert!(!tools.step(&mut mask,false) && !tools.step(&mut mask,true));
}

#[test]
fn reticle_history_shortcuts_preserve_image_and_profile() {
    use StudioAction::*;
    let mut rt=OverlayRuntime::default();
    rt.open_menu();
    rt.active_mod_settings=Some(ModId::Crosshair);
    let cfg=rt.store.profile_mut().get_mut(ModId::Crosshair);
    cfg.reticle.style=CrosshairStyle::Pixels;
    cfg.reticle.png="original".into();
    let ui=OverlayUiState::default();
    for a in [Mirror(0),Pixel(0,0)] {studio::act(&mut rt,a,1.,&mut Default::default());}
    for (key,empty) in [("KeyZ",true),("KeyY",false)] {
        handle_overlay_input(&mut rt,&ui,&OverlayInput{ctrl_down:true,last_pressed_key:Some(key),..Default::default()},"");
        let saved=&rt.store.profile().get(ModId::Crosshair).reticle;
        assert_eq!(saved.pixels.is_empty(),empty);
        if !empty {assert_eq!(saved.pixels[0],16385);}
        assert_eq!(saved.png,"original");
    }
}

#[test]
fn viewmodel_hierarchy_survives_serialization_and_resets_to_parent() {
    use crate::overlay_state::config::HandGroup;
    let mut rt=OverlayRuntime::default();
    rt.open_menu();
    rt.active_mod_settings=Some(ModId::Viewmodel);
    let id=ModId::Viewmodel;
    let base=rt.store.profile().get(id).custom.clone();
    let act=|rt:&mut OverlayRuntime,a|studio::act(rt,a,0.,&mut Default::default());
    act(&mut rt,StudioAction::HandCategory(276));
    rt.store.profile_mut().get_mut(id).hand_pose_mut(276).scale=21;
    act(&mut rt,StudioAction::Hand(276));
    let c=rt.store.profile_mut().get_mut(id);
    assert_eq!(c.hand_pose(276).scale,21);
    c.hand_pose_mut(276).scale=-30;
    assert_eq!(c.hand_pose(267).scale,21);
    assert_eq!(c.hand_pose(278),&base);
    assert_eq!(c.hand_pose(0),&base);
    assert_eq!(HandGroup::of(35),Some(HandGroup::Blocks));
    let state:OverlayStore=serde_json::from_slice(&serde_json::to_vec(&rt.store).unwrap()).unwrap();
    assert_eq!(state.profile().get(id).hand_pose(276).scale,-30);
    act(&mut rt,StudioAction::Hand(276));
    assert_eq!(rt.store.profile().get(id).hand_pose(276).scale,21);
    act(&mut rt,StudioAction::HandCategory(276));
    assert_eq!(rt.store.profile().get(id).hand_pose(276),&base);
}

#[test]
fn key_labels_are_independent_from_bindings_and_widths_fit() {
    let id=ModId::Keystrokes;
    let mut rt=OverlayRuntime::default();
    rt.open_menu();
    rt.active_mod_settings=Some(id);
    rt.store.profile_mut().get_mut(id).keystrokes.keys=vec!["KeyR".into(),"KeyF".into()];
    let act=|rt:&mut OverlayRuntime,a|studio::act(rt,a,0.,&mut Default::default());
    act(&mut rt,StudioAction::NameCap(8));
    let ui=OverlayUiState::default();
    for input in [OverlayInput{paste_text:Some("Forward123"),..Default::default()},
        OverlayInput{enter_pressed:true,..Default::default()}] {
        handle_overlay_input(&mut rt,&ui,&input,"");
    }
    act(&mut rt,StudioAction::WidenCap(8));
    let c=&rt.store.profile().get(id).keystrokes;
    assert_eq!(c.caption(8,""),"Forward1");
    assert_eq!(c.keys[1],"KeyF");
    let (a,w)=c.key_span(7,2,7,140.,3.);
    let (b,z)=c.key_span(7,2,8,140.,3.);
    assert!(z>w && a==0. && (w+3.-b).abs()<0.001 && (b+z-140.).abs()<0.001);
    act(&mut rt,StudioAction::RemoveKey(0));
    let c=&rt.store.profile().get(id).keystrokes;
    assert_eq!(c.caption(7,""),"Forward1");
    assert!(c.wide(7));
    assert_eq!(c.keys,["KeyF"]);
    let state:OverlayStore=serde_json::from_slice(&serde_json::to_vec(&rt.store).unwrap()).unwrap();
    assert_eq!(&state.profile().get(id).keystrokes,c);
}

#[test]
fn split_colors_measure_and_render_three_runs_with_both_fonts() {
    use crate::details::Field;
    let font=ModernFontAtlas::try_load_bundled().unwrap();
    for modern in [false,true] {
        let mut rt=OverlayRuntime::default();
        for id in ModId::ALL {rt.store.profile_mut().get_mut(id).enabled=false;}
        let cfg=rt.store.profile_mut().get_mut(ModId::Fps);
        cfg.enabled=true;
        cfg.style.modern_font=modern;
        cfg.style.text_shadow=false;
        cfg.style.show_bg=false;
        cfg.hud.affixes=Some(["#".into(),"FPS".into()]);
        cfg.hud.brackets=true;
        cfg.set(Field::SplitColors,1);
        cfg.style.prefix_color=Some([255,0,0]);
        cfg.style.text_color=[0,255,0];
        cfg.style.suffix_color=Some([0,0,255]);
        let line=cfg.hud.format_value(ModId::Fps,"240");
        assert_eq!(cfg.hud.spans(ModId::Fps,&line),["[#","240 ","FPS]"]);
        let batches=build_overlay_hud_batches(&mut rt,&OverlayTelemetry{fps:240.,..Default::default()},
            ScaledResolution::new(1280,720,0,false),Some(&font));
        for col in [[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]] {
            assert!(batches.batches.iter().any(|(_,b)|b.vertices.iter().any(|v|v.color[..3]==col)));
        }
        assert_eq!(rt.hud_rects.len(),1);
    }
}

#[test]
fn particle_search_does_not_select_density_or_paint_a_full_row() {
    let font = ModernFontAtlas::try_load_bundled().unwrap();
    let mut rt = OverlayRuntime::default();
    rt.open_menu();
    rt.active_mod_settings = Some(ModId::Particles);
    rt.store.prefs.reduce_motion = true;
    rt.store.prefs.custom_accent = Some([194,176,255]);
    rt.search_query = "particle".to_owned();
    assert_eq!(menu::visible_match(&rt, ModId::Particles), None);
    rt.search_query = "density".to_owned();
    assert_eq!(menu::visible_match(&rt, ModId::Particles), Some("Particle density"));
    let mut ui = OverlayUiState::default();
    let res = ScaledResolution::new(1280,720,0,false);
    let render = |rt:&mut OverlayRuntime,ui:&mut OverlayUiState| {
        let batches = build_overlay_full_batches(rt,ui,&OverlayTelemetry::default(),res,-1.,-1.,Some(&font));
        let density = ui.hits.iter().find(|h|matches!(h.action,
            HitAction::DragSlider(ModId::Particles, SliderTarget::EffectStrength, _, _))).unwrap();
        // Search can expand the section and remove its chevron. Compare only
        // geometry in the label area of the actual density row.
        let [left, ..] = ui.scroll_area.unwrap();
        let row:Vec<_> = batches.batches.iter().flat_map(|(_,b)| &b.vertices)
            .filter(|v| v.pos[0] >= left && v.pos[0] < density.x && v.pos[1] > density.y && v.pos[1] < density.y+density.h)
            .map(|v|v.pos).collect();
        assert!(!row.is_empty());
        row
    };
    let targeted = render(&mut rt,&mut ui);
    rt.search_query.clear();
    assert_eq!(targeted,render(&mut rt,&mut ui));
}

#[test]
fn viewmodel_dividers_are_only_between_rows() {
    let font=ModernFontAtlas::try_load_bundled().unwrap();
    for held_id in [0,276] {
        let mut rt=OverlayRuntime::default();
        rt.open_menu();
        rt.store.prefs.reduce_motion=true;
        rt.active_mod_settings=Some(ModId::Viewmodel);
        let mut ui=OverlayUiState::default();
        let tel=OverlayTelemetry{held_id,elapsed_secs:2.,..Default::default()};
        let out=build_overlay_full_batches(&mut rt,&mut ui,&tel,
            ScaledResolution::new(1920,1080,0,false),-1.,-1.,Some(&font));
        let separators=out.batches.iter().flat_map(|(_,b)|b.vertices.chunks_exact(4)).filter(|q|{
            q[1].pos[0]-q[0].pos[0]>600. && (q[0].color[3]-0.083).abs()<0.0001
        }).count();
        assert_eq!(separators,if held_id==0 {6}else{7});
    }
}

#[test]
fn finishers_preview_replays_without_enabling_or_changing_gameplay() {
    let id=ModId::KillEffects;
    let font=ModernFontAtlas::try_load_bundled().unwrap();
    let mut rt=OverlayRuntime::default();
    rt.open_menu();
    rt.active_mod_settings=Some(id);
    assert!(!rt.store.profile().get(id).enabled);
    let mut ui=OverlayUiState::default();
    for (w,h) in [(640,480),(1280,720),(1920,1080)] {
        let draw=|rt:&mut OverlayRuntime,ui:&mut OverlayUiState| {
            build_overlay_full_batches(rt,ui,&OverlayTelemetry{elapsed_secs:1.,..Default::default()},
                ScaledResolution::new(w,h,0,false),-1.,-1.,Some(&font));
        };
        draw(&mut rt,&mut ui);
        let click=|rt:&mut OverlayRuntime,ui:&OverlayUiState,a| {
            let hit=ui.hits.iter().find(|r|r.action==a).unwrap();
            let mut input=OverlayInput {mouse_x:hit.x+hit.w*0.5,mouse_y:hit.y+hit.h*0.5,
                left_pressed:true,left_down:true,now_secs:1.,..Default::default()};
            handle_overlay_input(rt,ui,&input,"");
            input.left_pressed=false;
            input.left_down=false;
            input.left_released=true;
            handle_overlay_input(rt,ui,&input,"");
        };
        for mode in 0..4 {
            click(&mut rt,&ui,HitAction::SetSegment(id,SegField::Mode,mode));
            let original=rt.store.clone();
            draw(&mut rt,&mut ui);
            assert_eq!(avatar_request(&mut rt,1.).unwrap().finisher.unwrap().kind,mode);
            click(&mut rt,&ui,HitAction::Studio(StudioAction::Avatar(AvatarAction::Hit)));
            assert_eq!(avatar_request(&mut rt,1.).unwrap().time,0.);
            let active=avatar_request(&mut rt,1.1).unwrap();
            assert!(active.time>0.);
            click(&mut rt,&ui,HitAction::Studio(StudioAction::Avatar(AvatarAction::Pause)));
            assert_eq!(avatar_request(&mut rt,1.4).unwrap().time,active.time);
            click(&mut rt,&ui,HitAction::Studio(StudioAction::Avatar(AvatarAction::Orbit)));
            assert_eq!(avatar_request(&mut rt,1.4).unwrap().time,0.);
            assert_eq!(rt.store,original);
        }
    }
}

#[test]
fn effect_list_scroll_filter_stars_and_timeline_are_independent() {
    use crate::details::Field;
    let font=ModernFontAtlas::try_load_bundled().unwrap();
    let mut rt=OverlayRuntime::default();
    let id=ModId::KillEffects;
    rt.open_menu();
    rt.active_mod_settings=Some(id);
    let mut ui=OverlayUiState::default();
    let draw=|rt:&mut OverlayRuntime,ui:&mut OverlayUiState| {
        build_overlay_full_batches(rt,ui,&OverlayTelemetry{elapsed_secs:3.,..Default::default()},
            ScaledResolution::new(640,480,0,false),-2.,-2.,Some(&font));
    };
    let click=|rt:&mut OverlayRuntime,ui:&OverlayUiState,a| {
        let b=ui.hits.iter().find(|r|r.action==a).unwrap();
        let mut i=OverlayInput {mouse_x:b.x+b.w*0.5,mouse_y:b.y+b.h*0.5,
            left_pressed:true,left_down:true,now_secs:3.,..Default::default()};
        handle_overlay_input(rt,ui,&i,"");
        i.left_pressed=false;i.left_down=false;i.left_released=true;
        handle_overlay_input(rt,ui,&i,"");
    };
    draw(&mut rt,&mut ui);
    // The full library fits without scrolling. Verify scrolling on the
    // longer Controls page, then check switching back clears the offset.
    assert_eq!(ui.hits.iter().filter(|r| matches!(r.action,
        HitAction::SetSegment(ModId::KillEffects, SegField::Mode, _))).count(), 13);
    click(&mut rt,&ui,HitAction::Studio(StudioAction::EffectTab(2)));
    draw(&mut rt,&mut ui);
    assert!(ui.max_scroll_y > 0.);
    rt.scroll_y = ui.max_scroll_y;
    draw(&mut rt,&mut ui);
    click(&mut rt,&ui,HitAction::Studio(StudioAction::EffectTab(0)));
    assert_eq!(rt.scroll_y,0.);
    draw(&mut rt,&mut ui);
    click(&mut rt,&ui,HitAction::Studio(StudioAction::StarEffect(28)));
    assert_eq!(rt.store.profile().get(id).mode,0);
    click(&mut rt,&ui,HitAction::Studio(StudioAction::EffectTab(1)));
    assert_eq!(rt.scroll_y,0.);
    draw(&mut rt,&mut ui);
    let card=|r:&&HitRegion| matches!(r.action,HitAction::SetSegment(ModId::KillEffects,SegField::Mode,_));
    assert_eq!(ui.hits.iter().filter(card).count(),1);
    click(&mut rt,&ui,HitAction::SetSegment(id,SegField::Mode,28));
    draw(&mut rt,&mut ui);
    assert_eq!(rt.store.profile().get(id).finisher().kind,28);
    click(&mut rt,&ui,HitAction::Studio(StudioAction::Avatar(AvatarAction::Scrub)));
    let frozen=avatar_request(&mut rt,3.2).unwrap();
    assert!((frozen.time-0.5).abs()<0.01);
    assert_eq!(frozen.time,avatar_request(&mut rt,3.5).unwrap().time);
    click(&mut rt,&ui,HitAction::Studio(StudioAction::EffectTab(0)));
    rt.option_search="fishing".to_owned();
    draw(&mut rt,&mut ui);
    assert_eq!(ui.hits.iter().filter(card).count(),1);
    click(&mut rt,&ui,HitAction::SetSegment(id,SegField::Mode,10));
    let before=rt.store.clone();
    let mut stored:OverlayStore=serde_json::from_slice(&serde_json::to_vec(&before).unwrap()).unwrap();
    let c=stored.profile_mut().get_mut(id);
    assert_eq!(c.mode,10);
    assert_eq!(c.effect_favorites,1<<28);
    c.details.insert(Field::KillDuration,2600);
    stored.sanitize();
    assert_eq!(stored.profile().get(id).finisher().duration_ms,1000);
}

#[test]
fn retired_effects_do_not_change_other_profile_slots() {
    use crate::{details::Field, overlay_state::config::Finisher};
    assert_eq!(Finisher::MASK.count_ones(), 13);
    for old in [4, 6, 7, 8, 13, 14, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 29] {
        let mut store = OverlayRuntime::default().store;
        let cfg = store.profile_mut().get_mut(ModId::KillEffects);
        cfg.mode = old;
        cfg.effect_favorites = (1 << old) | (1 << 10) | (1 << 28);
        cfg.set(Field::KillSword, old as i16 + 1);
        cfg.set(Field::KillBow, 11);
        cfg.set(Field::KillAnimalStyle, 29);
        assert_eq!(cfg.finisher().kind, 0);
        store.sanitize();
        let cfg = store.profile().get(ModId::KillEffects);
        assert_eq!(cfg.mode, 0);
        assert_eq!(cfg.effect_favorites, (1 << 10) | (1 << 28));
        assert_eq!(cfg.val(Field::KillSword), 0);
        assert_eq!(cfg.val(Field::KillBow), 11);
        assert_eq!(cfg.val(Field::KillAnimalStyle), 29);
    }
}

#[test]
fn slider_hover_is_local_and_drag_keeps_focus_without_moving_hitboxes() {
    let font = ModernFontAtlas::try_load_bundled().unwrap();
    let mut rt = OverlayRuntime::default();
    rt.open_menu();
    rt.active_mod_settings = Some(ModId::HurtCam);
    rt.store.prefs.reduce_motion = true;
    rt.store.prefs.glass_menu = false;
    let mut ui = OverlayUiState::default();
    let res = ScaledResolution::new(1280, 720, 0, false);
    let mut render = |rt: &mut OverlayRuntime, mouse: [f32; 2]| {
        let out = build_overlay_full_batches(
            rt, &mut ui, &OverlayTelemetry::default(), res, mouse[0], mouse[1], Some(&font),
        );
        let hit = ui.hits.iter().find(|r| matches!(r.action,
            HitAction::DragSlider(ModId::HurtCam, SliderTarget::EffectStrength, _, _)
        )).unwrap();
        let [left, ..] = ui.scroll_area.unwrap();
        let mut zones = [Vec::new(), Vec::new(), Vec::new()];
        for v in out.batches.iter().flat_map(|(_, batch)| &batch.vertices) {
            if v.pos[0] < left || v.pos[1] < hit.y || v.pos[1] >= hit.y + hit.h {
                continue;
            }
            let zone = if v.pos[0] < hit.x { 0 } else if v.pos[0] < hit.x + hit.w { 1 } else { 2 };
            zones[zone].push((v.pos, v.color));
        }
        ([hit.x, hit.y, hit.w, hit.h], zones)
    };
    let (area, idle) = render(&mut rt, [-1., -1.]);
    let [x, y, w, h] = area;
    let mid = y + h * 0.5;
    assert!(idle.iter().all(|z| !z.is_empty()));
    let (_, label) = render(&mut rt, [x - 30., mid]);
    assert!(idle == label);
    let (hot_area, hover) = render(&mut rt, [x + w * 0.6, mid]);
    assert_eq!(area, hot_area);
    assert!(idle[0] == hover[0] && idle[1] != hover[1] && idle[2] == hover[2]);
    rt.dragging_slider = Some((ModId::HurtCam, SliderTarget::EffectStrength));
    let (drag_area, drag) = render(&mut rt, [-1., -1.]);
    assert_eq!(area, drag_area);
    assert!(idle[0] == drag[0] && idle[1] != drag[1] && idle[2] != drag[2]);
    rt.dragging_slider = None;
    assert!(idle == render(&mut rt, [-1., -1.]).1);
}

#[test]
fn palette_slots_share_only_colors_and_reject_malformed_input() {
    let mut rt = OverlayRuntime::default();
    rt.open_menu();
    rt.page = OverlayPage::Preferences;
    let ui = OverlayUiState::default();
    let mut output = OverlayActionOutput::default();
    let first = color::palette_code(&rt);
    actions::apply(HitAction::PaletteSlot(0), &mut rt, &Default::default(), "", &mut output);
    actions::apply(HitAction::CopyPalette, &mut rt, &Default::default(), "", &mut output);
    assert_eq!(output.copy_to_clipboard.as_deref(), Some(first.as_str()));
    let paste = |rt: &mut OverlayRuntime, text: &str| {
        handle_overlay_input(rt, &ui, &OverlayInput { paste_text: Some(text), ..Default::default() }, "");
    };
    let code = "VALK-COLORS-1-2B4BFF131621191B28212333";
    paste(&mut rt, code);
    assert_eq!(color::palette_code(&rt), code);
    let imported = rt.store.clone();
    paste(&mut rt, "VALK-COLORS-1-not-hex");
    assert_eq!(rt.store, imported);
    color::slot(&mut rt, 0, false, 1.);
    assert_eq!(color::palette_code(&rt), first);
    assert_eq!(rt.store.profiles, imported.profiles);
    let saved = serde_json::to_string(&rt.store).unwrap();
    let restored: OverlayStore = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.prefs.saved_palettes, rt.store.prefs.saved_palettes);
}
