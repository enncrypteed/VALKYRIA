//! Chat formatting, debug overlays, menus and player feedback.
use super::*;
#[test]
fn editable_draft_clipboard_word_selection_and_undo_never_submit() {
    use valkyria_render::{FrameInput,CameraState,LiveKeyBindings};
    let (mut game,_tx,rx,_connected)=make_test_session();
    let mut world=ClientWorld::new();
    let mut state=crate::SessionInputState::default();
    let camera=CameraState{pos:[0.,65.,0.],yaw_rad:0.,pitch_rad:0.};
    game.spawned=true;
    game.set_screen(SessionScreen::ChatInput);
    game.chat_input.open_with("hello мир");
    let mut tick=|g:&mut GameSession,mut i:FrameInput|{
        i.display_width=1280;i.display_height=720;
        g.update_with_app_state(&mut world,&camera,&i,0.016,100.,&mut state,
            &LiveKeyBindings::default(),false,false,false,8,false)
    };
    tick(&mut game,FrameInput{ctrl_down:true,shift_down:true,arrow_left_pressed:true,..Default::default()});
    assert_eq!(game.chat_input.selected_text(),Some("мир"));
    let copy=tick(&mut game,FrameInput{ctrl_down:true,copy_pressed:true,..Default::default()});
    assert_eq!(copy.set_clipboard.as_deref(),Some("мир"));
    let cut=tick(&mut game,FrameInput{ctrl_down:true,cut_pressed:true,..Default::default()});
    assert_eq!(cut.set_clipboard,copy.set_clipboard);
    assert_eq!(game.chat_input.text,"hello ");
    tick(&mut game,FrameInput{paste_text:Some("世界".into()),ctrl_down:true,..Default::default()});
    assert_eq!(game.chat_input.text,"hello 世界");
    let key=|s:&str|FrameInput{ctrl_down:true,last_pressed_key_name:Some(s.into()),..Default::default()};
    tick(&mut game,key("KeyZ"));
    assert_eq!(game.chat_input.text,"hello ");
    tick(&mut game,key("KeyY"));
    assert_eq!(game.chat_input.text,"hello 世界");
    tick(&mut game,FrameInput{ctrl_down:true,select_all_pressed:true,..Default::default()});
    assert_eq!(game.chat_input.selected_text(),Some("hello 世界"));
    tick(&mut game,FrameInput{typed_chars:"new".chars().collect(),..Default::default()});
    assert_eq!(game.chat_input.text,"new");
    tick(&mut game,FrameInput{ctrl_down:true,backspace_pressed:true,..Default::default()});
    assert_eq!(game.chat_input.text,"");
    tick(&mut game,FrameInput{paste_text:Some("hello\r\nagain".into()),..Default::default()});
    assert_eq!(game.chat_input.text,"hello again");
    assert!(!rx.try_iter().any(|p|matches!(p,ClientPacket::ChatMessage(_))));
    tick(&mut game,FrameInput{enter_pressed:true,..Default::default()});
    assert_eq!(rx.try_iter().filter(|p|matches!(p,ClientPacket::ChatMessage(text) if text=="hello again")).count(),1);
}
#[test]
fn polish_identity_cache_visibility_and_f3() {
    let (mut game,_tx,_rx,_connected)=make_test_session();
    let world=ClientWorld::new();
    game.spawned=true;
    game.username="Willow".into();
    game.physics.set_position(2.,65.,3.);
    let res=valkyria_ui::ScaledResolution::new(1280,720,2,false);
    let render=|game:&GameSession|game.build_gpu_nametag_frame(&world,res,[2.,66.5,-1.],None,1.);
    game.extras.chat_tools.own_tag=true;
    game.camera_fx.third_person_mode=0;
    assert!(render(&game).is_none());
    game.camera_fx.third_person_mode=1;
    let first=render(&game).unwrap();
    assert_eq!(first.anchors.len(),1);
    assert!(!first.verts.is_empty());
    let has_icon=|frame:&valkyria_render::GpuNametagFrame|frame.cmds.iter()
        .any(|cmd|cmd.texture==valkyria_ui::ScreenTexture::TabWing);
    assert!(has_icon(&first));
    assert!((first.anchors[0][1]-67.08).abs()<0.01);
    game.physics.set_position(3.,65.,3.);
    let second=render(&game).unwrap();
    assert_eq!(first.mesh_version,second.mesh_version);
    assert!(second.verts.is_empty());
    assert!((second.anchors[0][0]-3.).abs()<0.01);
    game.camera_fx.third_person_mode=0;
    assert!(render(&game).is_none());
    game.camera_fx.third_person_mode=2;
    assert!(render(&game).is_some());
    game.pause_layout=valkyria_ui::screens::PauseLayout::PrivateCompact;
    let private=render(&game).unwrap();
    assert!(!has_icon(&private) && !private.verts.is_empty());
    game.pause_layout=valkyria_ui::screens::PauseLayout::Compact;
    assert!(has_icon(&render(&game).unwrap()));
    game.sleeping=true;
    assert!(render(&game).is_none());
    game.sleeping=false;
    game.gamemode=3;
    assert!(render(&game).is_none());
    let lines=|game:&GameSession|game.format_f3_debug_lines(&world,res,60.,0.,0.,None,false).0;
    assert_eq!(lines(&game)[1],"Player: Willow");
    game.server_reduced_debug=true;
    assert!(!lines(&game).iter().any(|s|s.contains("Willow")));
}

#[test]
fn polish_chat_draft_peek_smooth_scroll_and_crop() {
    use valkyria_render::FrameInput;
    use valkyria_ui::ScaledResolution;
    let (mut g,tx,_rx,_connected)=make_test_session();
    let mut world=ClientWorld::new();
    let res=ScaledResolution::new(1280,720,2,false);
    g.username="Nova".into();
    g.spawned=true;
    g.extras.chat_tools.heads=1;
    g.extras.chat_tools.arrival_ms=240;
    g.extras.chat_tools.scroll_ms=140;
    g.elapsed_secs=1.;
    let key=super::super::render_items::TAB_HEAD_STEVE_ICON_KEY;
    g.uploaded_ui_icon_keys.insert(key);
    g.self_slim_arms=false;
    tx.send(ServerPacket::Chat{position:0,json:r#"{"text":"<Nova> Example message"}"#.into()}).unwrap();
    g.pump_packets(&mut world);
    let sample=|game:&GameSession|game.build_vanilla_hud_state_cached(valkyria_ui::ScaledResolution::new(1280,720,2,false), None,0.,false,false,None,None);
    let (_,a)=sample(&g);
    assert_eq!(a.chat_heads.last().copied().flatten(),Some(key));
    assert_eq!(a.chat_enter,0.);
    g.elapsed_secs+=0.12;
    let (_,b)=sample(&g);
    assert!((b.chat_enter-0.9375).abs()<0.001);
    g.elapsed_secs+=0.15;
    let (version,c)=sample(&g);
    assert_eq!(c.chat_enter,1.);
    g.elapsed_secs+=0.1;
    assert_eq!(sample(&g).0,version);
    g.extras.chat_tools.heads=0;
    assert!(sample(&g).1.chat_heads.is_empty());
    g.extras.chat_tools.heads=1;
    g.extras.chat_tools.arrival_ms=0;
    assert_eq!(g.extras.chat_tools.arrival(1.05,g.chat.version()),(1.,0));
    for i in 0..40 {g.chat.push_legacy(&format!("message {i}"),0);}
    let wheel=FrameInput{scroll_delta:1,..Default::default()};
    g.chat_navigation(&wheel,res,true);
    assert!(sample(&g).1.chat_open);
    assert_eq!(g.chat.scroll_pos(),3);
    g.elapsed_secs+=0.07;
    assert!(sample(&g).1.chat_scroll_fraction>0.);
    g.chat_navigation(&FrameInput::default(),res,false);
    assert_eq!(g.chat.scroll_pos(),0);
    g.set_screen(SessionScreen::ChatInput);
    g.chat_input.open_with("/draft");
    assert!(g.chat_navigation(&FrameInput{ctrl_down:true,last_pressed_key_name:Some("KeyF".into()),..Default::default()},res,false));
    assert!(g.chat_navigation(&FrameInput{typed_chars:"example".chars().collect(),..Default::default()},res,false));
    assert!(g.chat_navigation(&FrameInput{enter_pressed:true,..Default::default()},res,false));
    assert_eq!(g.chat_input.text,"/draft");
    assert_eq!(g.extras.chat_tools.matched,Some(40));
    let [x,y,w,h]=g.chat_crop(res).unwrap();
    assert!(x+w<=1280 && y+h<=720 && w>0 && h>0);
    assert!(g.chat_navigation(&FrameInput{escape_pressed:true,..Default::default()},res,false));
    assert!(g.extras.chat_tools.search.is_none());
    assert_eq!(g.chat_input.text,"/draft");
}


#[test]
fn held_tab_reuses_roster_and_tracks_live_changes() {
    let (mut game, server, _client, _connected) = make_test_session();
    game.is_singleplayer = false;
    let res = valkyria_ui::vanilla_hud::calc_gui_scale(1280, 720, 0);
    let mut world = ClientWorld::new();
    let uuid = [42; 16];
    game.tab_players.insert(uuid, TabPlayerEntry {
        name: "Player".into(),
        display_name: None,
        ping_ms: 10,
        gamemode: 0,
        score: None,
        team_name: String::new(),
    });
    let kind = game.entities.spawn_player(512, uuid, "Player".into(), 0, 0, 0, 0, 0).kind.clone();
    game.extended_entities.register_entity(512, kind);
    let draw = |game: &GameSession| game.build_overlay_batches_cached(res, true, false, 0.).unwrap();
    let (initial, first) = draw(&game);
    for _ in 0..100 {
        let (version, mesh) = draw(&game);
        assert_eq!(version, initial);
        assert!(Arc::ptr_eq(&mesh, &first));
    }
    game.tab_header = Some("Lobby".into());
    let header = draw(&game).0;
    assert_ne!(header, initial);
    assert_eq!(game.caches.overlay_batches.borrow().tab.scans, 1);

    // Same-size roster changes must invalidate within this tick, before the next draw.
    let update = |action, ping, display_name| {
        server.send(ServerPacket::PlayerListUpdate {
            action,
            entries: vec![valkyria_protocol::PlayerListEntry {
                uuid, ping, display_name, ..Default::default()
            }],
        }).unwrap();
    };
    update(2, Some(995), None);
    game.pump_packets(&mut world);
    let ping = draw(&game).0;
    assert_ne!(ping, header);
    game.scoreboard.create_team("Blue", TeamInfo::default(), ["Player"]);
    let team = draw(&game).0;
    assert_ne!(team, ping);
    game.uploaded_ui_icon_keys.insert(tab_head_ui_icon_key(uuid));
    let skin = draw(&game).0;
    assert_ne!(skin, team);
    game.extended_entities.apply_metadata(512, &[MetadataEntry::new(10, MetadataValue::Byte(0x40))]);
    let hat = draw(&game).0;
    assert_ne!(hat, skin);
    assert_eq!(game.caches.overlay_batches.borrow().tab.skin_parts[&uuid], 0x40);

    update(3, None, Some(r#"{"text":"§kTest"}"#.into()));
    game.pump_packets(&mut world);
    let name = draw(&game).0;
    assert_ne!(name, hat);
    assert!(game.caches.overlay_batches.borrow().tab.obfuscated);
    update(4, None, None);
    game.pump_packets(&mut world);
    assert_ne!(draw(&game).0, name);
    assert!(!game.caches.overlay_batches.borrow().tab.obfuscated);
}

#[test]
fn phosphor_tracks_moving_objects_at_rest_and_preserves_color_correction() {
    use crate::app_controller::SessionInputState;
    use valkyria_render::{CameraState, FrameInput, LiveKeyBindings};
    use valkyria_ui::overlay_state::ModId;

    let (mut game, _server, _client, _connected) = make_test_session();
    game.spawned = true;
    game.set_screen(SessionScreen::None);
    let mut world = ClientWorld::new();
    let camera = CameraState { pos: [0., 65., 0.], yaw_rad: 0., pitch_rad: 0. };
    let mut state = SessionInputState { overlay_enabled_for_app: true, ..Default::default() };
    let profile = state.overlay.store.profile_mut();
    let blur = profile.get_mut(ModId::MotionBlur);
    blur.enabled = true;
    blur.mode = 0;
    blur.effects.strength = 12;
    let grade = profile.get_mut(ModId::ColorCorrection);
    grade.enabled = true;
    grade.custom.saturation = 3;
    let mut step = |yaw_rad| {
        let input = FrameInput {
            display_width: 2560, display_height: 1385, yaw_rad, ..Default::default()
        };
        game.update_with_app_state(
            &mut world, &camera, &input, 0.001, 1000., &mut state, &LiveKeyBindings::default(),
            false, false, false, 8, false,
        )
    };
    assert_eq!(step(0.).motion_retention, Some(0.));
    let remaining: f32 = (0..100).map(|_| step(0.1).motion_retention.unwrap()).product();
    assert!((remaining - 0.72_f32.powf(14.4)).abs() < 0.0001);
    let mut still = step(0.1);
    still.set_world_fxaa(false);
    assert!(still.motion_retention.is_some());
    assert_ne!(valkyria_render::post_process::grade_only(still.world_blur), 0);
    assert!(step(0.2).motion_retention.unwrap() > 0.);
    assert!(step(0.3).motion_retention.unwrap() > 0.);
}

#[test]
fn shortcut_toggles_a_mod_only_on_gameplay_key_presses() {
    use crate::app_controller::SessionInputState;
    use valkyria_render::{CameraState, FrameInput, LiveKeyBindings};
    use valkyria_ui::overlay_state::{KeybindSlot, ModId};

    let (mut game, _server, _client, _connected) = make_test_session();
    game.spawned = true;
    let mut world = ClientWorld::new();
    let camera = CameraState { pos: [0., 65., 0.], yaw_rad: 0., pitch_rad: 0. };
    let mut state = SessionInputState { overlay_enabled_for_app: true, ..Default::default() };
    let id = ModId::Fullbright;
    assert!(state.overlay.set_keybind_value(KeybindSlot::ModToggle(id), "KeyV".into(), 0.));
    let before = state.overlay.store.profile().get(id).enabled;
    let mut frame = |screen, pressed: bool| {
        game.set_screen(screen);
        let input = FrameInput {
            display_width: 1280, display_height: 720,
            held_key_names: vec!["KeyV".into()],
            last_pressed_key_name: pressed.then(|| "KeyV".into()),
            ..Default::default()
        };
        game.update_with_app_state(
            &mut world, &camera, &input, 0.001, 1000., &mut state, &LiveKeyBindings::default(),
            false, false, false, 8, false,
        );
        game.overlay_fullbright
    };
    assert_eq!(frame(SessionScreen::ChatInput, true), before);
    assert_eq!(frame(SessionScreen::PauseMenu, true), before);
    assert_eq!(frame(SessionScreen::None, true), !before);
    assert_eq!(frame(SessionScreen::None, false), !before);
    assert_eq!(frame(SessionScreen::None, true), before);
}

#[test]
fn chat_type_text_json_renders_clean_angle_brackets() {
    // Exact vanilla 1.8.9 `NetHandlerPlayServer.processChatMessage` JSON shapes
    let obj_json = r#"{"translate":"chat.type.text","with":[{"text":"Steve"},"Hello 1.8.9!"]}"#;
    let obj_spans = valkyria_chat::parse_chat_json(obj_json);
    assert_eq!(spans_to_plain_text(&obj_spans), "<Steve> Hello 1.8.9!");
    assert_eq!(spans_to_legacy_formatted(&obj_spans), "<Steve> Hello 1.8.9!");

    let str_json = r#"{"translate":"chat.type.text","with":["Alex","gg"]}"#;
    let str_spans = valkyria_chat::parse_chat_json(str_json);
    assert_eq!(spans_to_plain_text(&str_spans), "<Alex> gg");

    let mut history = ChatHistory::new();
    history.push_wrapped_json(obj_json, 10, 320);
    assert_eq!(history.len(), 1);
    assert_eq!(history.messages()[0].plain_text, "<Steve> Hello 1.8.9!");
}

#[test]
fn wave6c2_written_book_json_open_change_page_and_hardcore_death_rect() {
    let res = ScaledResolution::new(854, 480, 2, false);
    let s = res.scale_factor as f32;

    // 1. Written book JSON `change_page` click jumps to page 2 (0-based index 1)
    let pages = vec![
        r#"{"text":"Jump to page 2","clickEvent":{"action":"change_page","value":"2"}}"#
            .to_owned(),
        r#"{"text":"Second page!"}"#.to_owned(),
    ];
    let mut book = BookScreenState::open_written_json("Guide", "Notch", &pages);
    assert_eq!(book.curr_page, 0);
    let book_left = ((res.scaled_width as i32) - 192) / 2;
    let click_x = ((book_left + 44) as f32) * s;
    let click_y = ((2 + 32 + 4) as f32) * s;
    assert_eq!(
        book_click_action_at(res, &mut book, click_x, click_y),
        Some(BookJsonClick::ChangePage(1))
    );
    assert_eq!(book.curr_page, 1);

    // 2. Hardcore death button uses `(sw/2 - 100, sh/4 + 96, 200, 20)` & 20-tick cooldown
    let sw = res.scaled_width as i32;
    let sh = res.scaled_height as i32;
    let hc_x = ((sw / 2) as f32) * s;
    let hc_y = ((sh / 4 + 96 + 10) as f32) * s;
    let respawn_y = ((sh / 4 + 72 + 10) as f32) * s;
    assert_eq!(death_hardcore_action_at(res, 19, hc_x, hc_y), None);
    assert_eq!(death_hardcore_action_at(res, 20, hc_x, respawn_y), None);
    assert_eq!(
        death_hardcore_action_at(res, 20, hc_x, hc_y),
        Some(DeathAction::TitleScreen)
    );
}

#[test]
fn wave6c2_end_credits_loads_full_vanilla_texts_when_jar_present() {
    let jar = crate::test_assets::client_jar();
    if jar.is_file() {
        let credits = GameSession::load_vanilla_end_credits("ValkPlayer", jar);
        assert!(
            credits.lines.len() > 100,
            "expected full vanilla End Poem + Credits (>100 lines), got {}",
            credits.lines.len()
        );
        assert!(
            credits.lines.iter().any(|l| l.contains("ValkPlayer")),
            "expected PLAYERNAME substituted with username"
        );
    }
}

#[test]
fn wave8_f3_blockstate_properties_decode_authentic_189_properties() {
    let mut world = ClientWorld::new();

    // Oak Stairs (`53`, meta 7 => top half, facing north)
    let stairs = decode_blockstate_properties_189(&world, 0, 64, 0, 53, 7);
    assert!(stairs.contains(&("facing".to_owned(), "north".to_owned())));
    assert!(stairs.contains(&("half".to_owned(), "top".to_owned())));
    assert!(!stairs.iter().any(|(k, _)| k == "meta"));

    // Wooden Door (`64`): lower half facing east + open (`meta = 4`), upper half right hinge + powered (`meta = 8 | 1 | 2 = 11`)
    world.apply_block_change(2, 64, 2, (64 << 4) | 4);
    world.apply_block_change(2, 65, 2, (64 << 4) | 11);
    let door_lower = decode_blockstate_properties_189(&world, 2, 64, 2, 64, 4);
    assert!(door_lower.contains(&("facing".to_owned(), "east".to_owned())));
    assert!(door_lower.contains(&("half".to_owned(), "lower".to_owned())));
    assert!(door_lower.contains(&("open".to_owned(), "true".to_owned())));
    assert!(door_lower.contains(&("hinge".to_owned(), "right".to_owned())));
    assert!(door_lower.contains(&("powered".to_owned(), "true".to_owned())));

    // Redstone Wire (`55`), Wheat (`59`), Water (`9`), Log (`17`), Lit Furnace (`62`),
    // End Portal Frame (`120`), Wool (`35`), Snow Layer (`78`), Farmland (`60`), Sapling (`6`)
    assert_eq!(
        decode_blockstate_properties_189(&world, 0, 64, 0, 55, 13),
        vec![("power".to_owned(), "13".to_owned())]
    );
    assert_eq!(
        decode_blockstate_properties_189(&world, 0, 64, 0, 59, 7),
        vec![("age".to_owned(), "7".to_owned())]
    );
    assert_eq!(
        decode_blockstate_properties_189(&world, 0, 64, 0, 9, 4),
        vec![("level".to_owned(), "4".to_owned())]
    );
    let log_x = decode_blockstate_properties_189(&world, 0, 64, 0, 17, 4 | 1);
    assert!(log_x.contains(&("axis".to_owned(), "x".to_owned())));
    assert!(log_x.contains(&("variant".to_owned(), "spruce".to_owned())));

    let lit_furnace = decode_blockstate_properties_189(&world, 0, 64, 0, 62, 5);
    assert!(lit_furnace.contains(&("facing".to_owned(), "east".to_owned())));
    assert!(lit_furnace.contains(&("lit".to_owned(), "true".to_owned())));

    let epf = decode_blockstate_properties_189(&world, 0, 64, 0, 120, 4 | 2);
    assert!(epf.contains(&("eye".to_owned(), "true".to_owned())));
    assert!(epf.contains(&("facing".to_owned(), "north".to_owned())));

    assert_eq!(
        decode_blockstate_properties_189(&world, 0, 64, 0, 35, 14),
        vec![("color".to_owned(), "red".to_owned())]
    );
    assert_eq!(
        decode_blockstate_properties_189(&world, 0, 64, 0, 78, 3),
        vec![("layers".to_owned(), "4".to_owned())]
    );
    assert_eq!(
        decode_blockstate_properties_189(&world, 0, 64, 0, 60, 7),
        vec![("moisture".to_owned(), "7".to_owned())]
    );
    let sapling = decode_blockstate_properties_189(&world, 0, 64, 0, 6, 8 | 2);
    assert!(sapling.contains(&("stage".to_owned(), "1".to_owned())));
    assert!(sapling.contains(&("type".to_owned(), "birch".to_owned())));
}

#[test]
fn wave8_chat_hover_tooltips_parse_show_item_entity_and_achievement() {
    // 1. `show_item` with 1.8.9 Mojangson SNBT (custom Name, Lore, ench, indexed lists)
    let sword_snbt = r#"{id:"minecraft:diamond_sword",Count:1b,Damage:0s,tag:{display:{Name:"§6Excalibur",Lore:[0:"Forged in fire",1:"Mythic blade"]},ench:[0:{id:16s,lvl:5s},1:{id:20s,lvl:2s}]}}"#;
    let item_lines = format_chat_show_item_tooltip(sword_snbt, true);
    assert!(
        item_lines[0].contains("Excalibur") && item_lines[0].contains("#0276"),
        "unexpected item title: {:?}",
        item_lines
    );
    assert!(item_lines.iter().any(|l| l.contains("Sharpness V")));
    assert!(item_lines.iter().any(|l| l.contains("Fire Aspect II")));
    assert!(item_lines.iter().any(|l| l.contains("Forged in fire")));
    assert!(item_lines.iter().any(|l| l.contains("Mythic blade")));
    assert!(item_lines.iter().any(|l| l.contains("minecraft:diamond_sword")));
    assert_eq!(
        format_chat_show_item_tooltip("not-valid-snbt", false),
        vec!["§cInvalid Item!".to_owned()]
    );

    // 2. `show_entity` (`name`, `type` with vanilla EntityList ID, `id`)
    let ent_snbt = r#"{name:"Dinnerbone",type:"Zombie",id:"12345678-1234-1234-1234-1234567890ab"}"#;
    let ent_lines = format_chat_show_entity_tooltip(ent_snbt);
    assert_eq!(
        ent_lines,
        vec![
            "Dinnerbone".to_owned(),
            "Type: Zombie (54)".to_owned(),
            "12345678-1234-1234-1234-1234567890ab".to_owned(),
        ]
    );
    assert_eq!(
        format_chat_show_entity_tooltip("broken"),
        vec!["§cInvalid Entity!".to_owned()]
    );

    // 3. `show_achievement` (normal green, special purple, invalid red)
    let wood_lines = format_chat_show_achievement_tooltip("achievement.mineWood");
    assert!(wood_lines[0].starts_with("§a") && wood_lines[0].contains("Getting Wood"));
    assert_eq!(wood_lines[1], "§f§oAchievement");
    assert!(wood_lines.len() >= 3);

    let overkill_lines = format_chat_show_achievement_tooltip("achievement.overkill");
    assert!(overkill_lines[0].starts_with("§5") && overkill_lines[0].contains("Overkill"));

    assert_eq!(
        format_chat_show_achievement_tooltip("not.an.achievement"),
        vec!["§cInvalid statistic/achievement!".to_owned()]
    );
}

#[test]
fn wave8_tab_complete_replaces_previous_suggestion_and_spider_climbing_drives_legs() {
    // Repeated tab-complete suggestion pushes with `line_id = 1` must NOT duplicate lines
    let mut chat = ChatHistory::new();
    chat.push_wrapped_spans(
        &[valkyria_chat::StyledSpan::plain("Alice, Bob, Charlie")],
        10,
        320,
        1,
        true,
        20,
    );
    chat.push_wrapped_spans(
        &[valkyria_chat::StyledSpan::plain("Alice, Bob, Charlie")],
        11,
        320,
        1,
        true,
        20,
    );
    chat.push_wrapped_spans(
        &[valkyria_chat::StyledSpan::plain("Alice, Bob, Charlie")],
        12,
        320,
        1,
        true,
        20,
    );
    let suggestion_count = chat.messages().iter().filter(|m| m.line_id == 1).count();
    assert_eq!(suggestion_count, 1);

    // Spider climbing cadence drives leg scramble when `climbing == true` and horizontal walk speed ~ 0
    let mut anim = PlayerAnimState {
        limb_swing: 0.0,
        limb_swing_amount: 0.02,
        age_in_ticks: 20.0,
        ..PlayerAnimState::default()
    };
    apply_spider_climbing_cadence(&mut anim, false);
    assert!((anim.limb_swing_amount - 0.02).abs() < 1e-6);

    apply_spider_climbing_cadence(&mut anim, true);
    assert!(anim.limb_swing > 10.0);
    assert!(anim.limb_swing_amount >= 0.35);
}

#[test]
fn settled_vignette_skips_only_invisible_draws_and_preserves_warning_priority() {
    let (mut sess, _tx, _rx, _connection) = make_test_session();
    let res = ScaledResolution::new(1280, 720, 0, false);
    let overlay = |s: &GameSession, light, t| s.build_pre_hud_batches_with_eye_brightness(res, light, t);
    sess.fancy_clouds = true;
    sess.prev_vignette_brightness = 1.0 / 255.0;
    assert!(overlay(&sess, 1., 0.).is_none());
    assert!(overlay(&sess, 0., 1.).is_some());
    sess.prev_vignette_brightness = 0.00401;
    assert!(overlay(&sess, 1., 0.).is_some());
    sess.prev_vignette_brightness = 0.0;
    sess.prev_time_in_portal = 0.5;
    sess.time_in_portal = 0.5;
    let portal = overlay(&sess, 1., 0.).unwrap();
    assert_eq!(portal.batches.len(), 1);
    assert_ne!(portal.batches[0].0, valkyria_ui::ScreenTexture::Vignette);
    sess.prev_time_in_portal = 0.0;
    sess.time_in_portal = 0.0;
    sess.prev_vignette_brightness = 0.8;
    sess.world_border.apply(valkyria_protocol::WorldBorderEvent::Initialize {
        x: 0., z: 0., old_diameter: 200., new_diameter: 200., speed: 0,
        warning_time: 0, warning_blocks: 10, portal_boundary: 29_999_984,
    }, 0.);
    sess.physics.pos_z = 0.;
    sess.physics.pos_x = 90.01;
    assert!(sess.compute_world_border_warning() > 0.);
    assert!(overlay(&sess, 1., 0.).is_none());
    sess.physics.pos_x = 95.;
    let warning = overlay(&sess, 1., 0.).unwrap();
    assert_eq!(warning.batches[0].1.vertices[0].color, [1., 0., 0., 0.5]);
    sess.physics.pos_x = 80.;
    let shadow = overlay(&sess, 1., 0.).unwrap();
    assert_eq!(shadow.batches[0].1.vertices[0].color, [0., 0., 0., 0.8]);
}

#[test]
fn pass7_gui_ingame_crosshair_nausea_portal_held_tooltip_and_chat_scroll_parity() {
    let (mut sess, s2c_tx, _c2s_rx, _connected) = make_test_session();
    let mut world = ClientWorld::new();
    world.set_block(4, 4, 4, 54 << 4); // Chest (IInventory)
    world.set_block(5, 4, 4, 1 << 4); // Stone (not IInventory)
    sess.self_entity_id = 1;
    sess.spawned = true;

    // 1. Crosshair rules (`GuiIngame.showCrosshair`, :401-420):
    // F3 hides crosshair unless reduced_debug; Spectator shows crosshair ONLY on entity or IInventory block!
    let hud_f3 = sess.build_vanilla_hud_state_ex(Some(&world), 0.0, true, false, None, None);
    assert!(!hud_f3.show_crosshair, "Full F3 debug must hide 2D crosshair");
    let hud_f3_red = sess.build_vanilla_hud_state_ex(Some(&world), 0.0, true, true, None, None);
    assert!(hud_f3_red.show_crosshair, "Reduced F3 debug keeps 2D crosshair");

    sess.gamemode = 3; // Spectator
    assert!(
        !sess.build_vanilla_hud_state_ex(Some(&world), 0.0, false, false, None, Some(BlockPos::new(5, 4, 4))).show_crosshair,
        "Spectator looking at stone must hide crosshair"
    );
    assert!(
        sess.build_vanilla_hud_state_ex(Some(&world), 0.0, false, false, None, Some(BlockPos::new(4, 4, 4))).show_crosshair,
        "Spectator looking at Chest (IInventory) must show crosshair"
    );
    assert!(
        sess.build_vanilla_hud_state_ex(Some(&world), 0.0, false, false, Some(99), None).show_crosshair,
        "Spectator looking at an entity must show crosshair"
    );
    sess.gamemode = 0;

    // 2. Nausea (`Potion.confusion`, ID 9) suppresses Nether portal overlay (`GuiIngame.java:109`)
    sess.time_in_portal = 0.8;
    sess.prev_time_in_portal = 0.8;
    let res = ScaledResolution::new(1280, 720, 0, false);
    let pre_normal = sess.build_pre_hud_batches(&world, res, [0.5, 5.62, 0.5], 0.0);
    assert!(pre_normal.is_some(), "Portal overlay renders without Nausea");
    sess.potions.add_effect(ActivePotionEffect::new(9, 0, 200, false));
    sess.fancy_clouds = false;
    let pre_nausea = sess.build_pre_hud_batches(&world, res, [0.5, 5.62, 0.5], 0.0);
    assert!(pre_nausea.is_none(), "Nausea must hide Nether portal overlay");

    // 3. Held-item tooltip (`GuiIngame.updateTick`, :845-861):
    // S2F pickup triggers 40 ticks; durability damage on pickaxe does NOT reset tooltip!
    let _ = s2c_tx.send(ServerPacket::SetSlot {
        window_id: 0,
        slot: 36,
        item: Some(ItemStack::new(278, 1, 0)), // Diamond Pickaxe
    });
    sess.pump_packets(&mut world);
    sess.tick_20tps(&mut world, PlayerInput::default(), 0.0, 0.0, None, false, false);
    assert_eq!(sess.titles.held_item_ticks_left, 40, "S2F item into held slot must start 40-tick highlight");
    sess.tick_20tps(&mut world, PlayerInput::default(), 0.0, 0.0, None, false, false);
    assert_eq!(sess.titles.held_item_ticks_left, 39);
    // Durability changes from 0 -> 5: must NOT re-trigger to 40!
    sess.inventory.slots[36] = Some(ItemStack::new(278, 1, 5));
    sess.tick_20tps(&mut world, PlayerInput::default(), 0.0, 0.0, None, false, false);
    assert_eq!(sess.titles.held_item_ticks_left, 38, "Durability damage must NOT re-trigger held-item highlight");

    // 4. Open-chat scroll pinning & `has_unread_while_scrolled` (`GuiNewChat.java:122-125`)
    for i in 0..30 {
        sess.chat.push_legacy(&format!("Msg {i}"), i as u64);
    }
    sess.set_screen(SessionScreen::ChatInput);
    sess.chat.scroll_up(3);
    assert!(!sess.chat.has_unread_while_scrolled(), "Simply scrolling up must keep blue scrollbar");
    let _ = s2c_tx.send(ServerPacket::Chat {
        json: r#"{"text":"New incoming message"}"#.to_string(),
        position: 0,
    });
    sess.pump_packets(&mut world);
    assert_eq!(sess.chat.scroll_pos(), 4, "Incoming message while open & scrolled must advance scroll_pos by 1");
    assert!(sess.chat.has_unread_while_scrolled(), "Incoming message while open & scrolled must flip scrollbar red");
}

#[test]
fn pass34_active_render_info_fluid_and_localized_chat_screenshot() {
    let (mut sess, _s2c_tx, _c2s_rx, _connected) = make_test_session();
    let mut world = ClientWorld::new();

    // 1. `ActiveRenderInfo.getBlockAtEntityViewpoint` (`ActiveRenderInfo.java:57-75`):
    // Flowing water (`level=1`, surface at `64 + 8/9 ≈ 64.8889`) with air above -> air at y=64.95.
    world.set_block(0, 64, 0, (8 << 4) | 1);
    world.set_block(0, 65, 0, 0);
    assert_eq!(sess.eye_fluid_state(&world, [0.5, 64.5, 0.5]), (true, false));
    assert_eq!(sess.eye_fluid_state(&world, [0.5, 64.95, 0.5]), (false, false));

    // With water directly above (`y=65`), y=64.95 (`>= surface_y`) inspects `pos.up()` -> STILL water!
    world.set_block(0, 65, 0, 9 << 4);
    assert_eq!(sess.eye_fluid_state(&world, [0.5, 64.95, 0.5]), (true, false));

    // 2. `ScreenShotHelper` `screenshot.success` + `screenshot.failure` & live scoreboard `"score"` resolution
    sess.scoreboard
        .create_objective("kills", "Kills", RenderType::Integer);
    sess.scoreboard.update_score("Steve", "kills", 42);
    let score_spans = sess.parse_chat_json_localized(
        r#"{"score":{"name":"Steve","objective":"kills"}}"#,
    );
    assert_eq!(spans_to_plain_text(&score_spans), "42");

    let shot_spans = sess.parse_chat_json_localized(
        r#"{"translate":"screenshot.success","with":[{"text":"2026-12-09_13.15.00.png","underlined":true}]}"#,
    );
    assert_eq!(
        spans_to_plain_text(&shot_spans),
        "Saved screenshot as 2026-12-09_13.15.00.png"
    );
    assert!(
        shot_spans
            .iter()
            .any(|s| s.text == "2026-12-09_13.15.00.png" && s.style.underlined),
        "Screenshot filename span must be underlined (`ScreenShotHelper.java:83`)"
    );
    let fail_spans = sess.parse_chat_json_localized(
        r#"{"translate":"screenshot.failure","with":["disk full"]}"#,
    );
    assert_eq!(
        spans_to_plain_text(&fail_spans),
        "Couldn't save screenshot: disk full"
    );
}

#[test]
fn pass35_spectator_menu_and_f3_local_difficulty_1to1() {
    let (mut sess, _s2c_tx, c2s_rx, _connected) = make_test_session();
    let world = ClientWorld::new();
    let res = valkyria_ui::vanilla_hud::calc_gui_scale(1280, 720, 0);

    // 1. Spectator menu excludes Spectator players (`gamemode == 3`), sorts by UUID,
    //    supports `TeleportToTeam` -> filtered `TeleportToPlayer`, and auto-fades after 5s!
    let uuid_a = [0x01; 16];
    let uuid_b = [0x02; 16];
    let uuid_spec = [0x00; 16];
    sess.tab_players.insert(
        uuid_spec,
        TabPlayerEntry {
            name: "SpecPlayer".to_owned(),
            display_name: None,
            ping_ms: 10,
            gamemode: 3, // Spectator — must be excluded!
            score: None,
            team_name: String::new(),
        },
    );
    sess.tab_players.insert(
        uuid_b,
        TabPlayerEntry {
            name: "Bob".to_owned(),
            display_name: None,
            ping_ms: 10,
            gamemode: 0,
            score: None,
            team_name: "Blue".to_owned(),
        },
    );
    sess.tab_players.insert(
        uuid_a,
        TabPlayerEntry {
            name: "Alice".to_owned(),
            display_name: None,
            ping_ms: 10,
            gamemode: 0,
            score: None,
            team_name: "Red".to_owned(),
        },
    );
    sess.scoreboard
        .create_team("Red", TeamInfo::default(), ["Alice"]);
    sess.scoreboard
        .create_team("Blue", TeamInfo::default(), ["Bob"]);

    sess.elapsed_secs = 10.0;
    sess.open_spectator_root();
    assert!(sess.spectator.hud.open);
    assert!(sess.spectator.hud.slots[0].as_ref().unwrap().enabled);
    assert!(sess.spectator.hud.slots[1].as_ref().unwrap().enabled);

    // Select TeleportToPlayer -> sorted by UUID (`Alice` before `Bob`), `SpecPlayer` excluded!
    sess.activate_spectator_slot(0);
    assert_eq!(sess.spectator.hud.slots[0].as_ref().unwrap().name, "Alice");
    assert_eq!(sess.spectator.hud.slots[1].as_ref().unwrap().name, "Bob");
    assert!(sess.spectator.hud.slots[2].is_none());

    // Select TeleportToTeam -> Red & Blue -> selecting Red shows only Alice -> sends C18 Spectate(uuid_a)
    sess.open_spectator_root();
    sess.activate_spectator_slot(1);
    assert_eq!(
        sess.spectator.hud.category,
        valkyria_ui::extra_menus::SpectatorMenuCategory::TeleportToTeam
    );
    assert_eq!(sess.spectator.hud.slots[0].as_ref().unwrap().name, "Blue");
    assert_eq!(sess.spectator.hud.slots[1].as_ref().unwrap().name, "Red");
    sess.activate_spectator_slot(1); // Red team
    assert_eq!(sess.spectator.hud.slots[0].as_ref().unwrap().name, "Alice");
    assert!(sess.spectator.hud.slots[1].is_none());
    sess.activate_spectator_slot(0); // Teleport to Alice
    assert!(!sess.spectator.hud.open);
    let mut saw_spectate_alice = false;
    while let Ok(pkt) = c2s_rx.try_recv() {
        if matches!(pkt, ClientPacket::Spectate(u) if u == uuid_a) {
            saw_spectate_alice = true;
        }
    }
    assert!(saw_spectate_alice, "Selecting spectator player must emit C18 Spectate(uuid)");

    // 5-second auto-fade (`GuiSpectator.java:34-44`)
    sess.elapsed_secs = 20.0;
    sess.open_spectator_root();
    sess.elapsed_secs = 24.0; // 1s remaining -> alpha = 0.5
    sess.tick_spectator_hud_fade();
    assert!(sess.spectator.hud.open);
    assert!((sess.spectator.hud.alpha - 0.5).abs() < 1e-4);
    sess.elapsed_secs = 25.1; // past 5s -> closed
    sess.tick_spectator_hud_fade();
    assert!(!sess.spectator.hud.open);

    // 2. F3 `GuiOverlayDebug` brand (`vanilla`) & live `Local Difficulty`
    sess.difficulty = 0; // Peaceful -> 0.00
    let (left_p, _) = sess.format_f3_debug_lines(&world, res, 60.0, 0.0, 0.0, None, false);
    assert_eq!(left_p[0], "Minecraft 1.8.9 (1.8.9/Muninn)");
    assert!(left_p.iter().any(|l| l.starts_with("Local Difficulty: 0.00")));
    sess.difficulty = 3; // Hard at day 0 -> 3 * 0.75 = 2.25
    sess.time_of_day = 0;
    let (left_h, _) = sess.format_f3_debug_lines(&world, res, 60.0, 0.0, 0.0, None, false);
    assert!(left_h.iter().any(|l| l == "Local Difficulty: 2.25 (Day 0)"));
}

#[test]
fn chat_drag_both_directions_unicode_and_right_click_preserve_draft() {
    use valkyria_render::FrameInput;
    use valkyria_ui::ScaledResolution;
    let (mut game,_,_,_) = make_test_session();
    let res = ScaledResolution::new(1280,720,2,false);
    game.chat_colors = true;
    game.chat_scale = 0.5;
    game.chat_width = 1.;
    game.chat_input.open_with("draft");
    game.chat.push_legacy("§lПривет", 1);
    game.chat.push_legacy("§aABC", 2);
    let bottom = (res.scaled_height-28) as f32 * 2.;
    let start = 4. + valkyria_ui::quad::measure_unicode_text(1.,"§lПри");
    let end = 4. + valkyria_ui::quad::measure_unicode_text(1.,"AB");
    let a = (start,bottom-13.);
    let b = (end,bottom-4.);
    for ((x,y),(tx,ty)) in [(a,b),(b,a)] {
        let mut input = FrameInput { left_click_pressed:true,left_mouse_down:true,
            mouse_x_px:x,mouse_y_px:y,..Default::default() };
        game.select_chat(res,&input,10,false);
        input.left_click_pressed=false;
        input.mouse_x_px=tx;
        input.mouse_y_px=ty;
        game.select_chat(res,&input,10,false);
        input.left_mouse_down=false;
        input.copy_pressed=true;
        game.select_chat(res,&input,10,false);
        assert_eq!(game.pending_set_clipboard.take().as_deref(),Some("вет\nAB"));
        assert_eq!(game.extras.selection.highlights(&game.chat,true).len(),2);
    }
    let right = FrameInput { right_click_pressed:true, mouse_x_px:b.0,mouse_y_px:b.1,..Default::default() };
    game.select_chat(res,&right,10,false);
    assert_eq!(game.pending_set_clipboard.take().as_deref(),Some("ABC"));
    game.chat.push_legacy("next", 3);
    game.select_chat(res,&FrameInput { copy_pressed:true, ..Default::default() },10,false);
    assert_eq!(game.pending_set_clipboard.take().as_deref(),Some("ABC"));
    assert_eq!(game.chat_input.text,"draft");
}

#[test]
fn native_right_shift_updates_real_mod_settings_and_gameplay() {
    use crate::app_controller::SessionInputState;
    use valkyria_render::{CameraState,FrameInput,LiveKeyBindings};
    use valkyria_ui::{overlay_ui::{HitAction,NativeAction},overlay_state::{ModId,SliderTarget}};
    let (mut game,_tx,_rx,_connected)=make_test_session();
    game.spawned=true;
    game.set_screen(SessionScreen::None);
    let mut world=ClientWorld::new();
    let mut state=SessionInputState{overlay_enabled_for_app:true,
        modern_font:Some(std::sync::Arc::new(valkyria_ui::modern_font::ModernFontAtlas::try_load_bundled().unwrap())),..Default::default()};
    state.overlay.store.prefs.native_menu=true;
    let cam=CameraState{pos:[0.,65.,0.],yaw_rad:0.,pitch_rad:0.};
    let mut tick=|s:&mut SessionInputState,mut f:FrameInput|{
        f.display_width=1440;f.display_height=900;
        game.update_with_app_state(&mut world,&cam,&f,0.016,100.,s,&LiveKeyBindings::default(),false,false,false,8,false);
        game.overlay_fullbright
    };
    let press=|name:&str|FrameInput{last_pressed_key_name:Some(name.into()),enter_pressed:name=="Enter",..Default::default()};
    tick(&mut state,press("ShiftRight"));
    assert!(state.overlay.is_open());
    assert!(state.overlay_ui.hits.iter().any(|h|matches!(h.action,HitAction::Native(NativeAction::Choose(ModId::Keystrokes)))));
    let slider=state.overlay_ui.hits.iter().find(|h|matches!(h.action,HitAction::DragSlider(ModId::Keystrokes,SliderTarget::Scale,_,_))).unwrap().clone();
    tick(&mut state,FrameInput{left_click_pressed:true,left_mouse_down:true,mouse_x_px:slider.x+slider.w/2.,mouse_y_px:slider.y+slider.h/2.,..Default::default()});
    assert!((state.overlay.store.profile().get(ModId::Keystrokes).scale-2.2).abs()<0.01);
    tick(&mut state,FrameInput{ctrl_down:true,..press("KeyK")});
    tick(&mut state,FrameInput{typed_chars:"fullbright".chars().collect(),..Default::default()});
    assert_eq!(state.overlay.native_selected,ModId::Fullbright);
    let before=state.overlay.store.profile().get(ModId::Fullbright).enabled;
    tick(&mut state,press("Enter"));
    tick(&mut state,press("Enter"));
    assert_eq!(tick(&mut state,press("ShiftRight")),!before);
    assert!(!state.overlay.is_open());
    tick(&mut state,FrameInput{ctrl_down:true,..press("KeyK")});
    assert!(state.overlay.is_open());
    tick(&mut state,FrameInput{typed_chars:"raven".chars().collect(),..Default::default()});
    tick(&mut state,press("Enter"));
    assert_eq!(state.overlay.page,valkyria_ui::overlay_state::OverlayPage::Wardrobe);
    assert_eq!(state.overlay.store.profile().get(ModId::Fullbright).enabled,!before);
}

#[test]
fn f2_waits_for_each_renderer_reply_before_reporting_to_chat() {
    use crate::app_controller::SessionInputState;
    use valkyria_render::{CameraState, FrameInput, LiveKeyBindings};
    use valkyria_chat::interactive_chat::ClickEvent;
    let (mut game, _server, _client, _connected) = make_test_session();
    game.spawned = true;
    let mut world = ClientWorld::new();
    let mut state = SessionInputState::default();
    let mut frame = |game: &mut GameSession, f2_pressed: bool| {
        let input = FrameInput {
            display_width: 1280, display_height: 720, f2_pressed, ..Default::default()
        };
        let camera = CameraState { pos: [0.,65.,0.], yaw_rad: 0., pitch_rad: 0. };
        game.update_with_app_state(&mut world, &camera, &input, 0.001, 1000.,
            &mut state, &LiveKeyBindings::default(), false, false, false, 8, false)
    };
    let initial = game.chat.len();
    let first = frame(&mut game,true);
    let second = frame(&mut game,true);
    assert!(first.take_screenshot && second.take_screenshot);
    for _ in 0..10 { frame(&mut game,false); }
    assert_eq!(game.chat.len(),initial);
    let path = std::env::temp_dir().join("test-snapshot.png");
    first.screenshot_reply.as_ref().unwrap().send(Ok(path)).unwrap();
    frame(&mut game,false);
    assert!(game.chat.messages().iter().flat_map(|m| &m.interactive_spans).any(|s| {
        matches!(&s.click_event, Some(ClickEvent::OpenFile(p)) if p.ends_with("test-snapshot.png"))
    }));
    second.screenshot_reply.as_ref().unwrap().send(Err("disk full".into())).unwrap();
    frame(&mut game,false);
    assert!(game.chat.messages().iter().any(|m| m.plain_text.contains("disk full")));
    let done = game.chat.len();
    frame(&mut game,false);
    assert_eq!(game.chat.len(),done);
}

#[cfg(windows)]
#[test]
fn f3_reports_live_windows_ram_limit_after_changes() {
    use valkyria_launcher::ram::Limit;
    // Isolate both the working-set change and the RAM cache from other tests.
    const CHILD: &str = "VALK_F3_RAM_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("f3_reports_live_windows_ram_limit_after_changes").env(CHILD,"1").status().unwrap();
        assert!(status.success());
        return;
    }
    let (game, _server, _client, _connected) = make_test_session();
    let world = ClientWorld::new();
    let res = valkyria_ui::ScaledResolution::new(1280,720,2,false);
    for (input,gb,mib) in [("2","2",2048), ("1.5","1.5",1536), ("1","1",1024)] {
        Limit::parse(input).unwrap().apply_to_game().unwrap();
        for reduced in [false,true] {
            let (_,right) = game.format_f3_debug_lines(&world,res,60.,0.,0.,None,reduced);
            assert!(right.iter().any(|s| s == &format!("RAM limit: {gb} GB")));
            assert!(right.iter().any(|s| s.starts_with("Mem:") && s.ends_with(&format!("/{mib}MB"))));
        }
    }
    Limit::default().apply_to_game().unwrap();
    let (_,right) = game.format_f3_debug_lines(&world,res,60.,0.,0.,None,false);
    assert!(right.iter().any(|s| s == "RAM limit: Auto"));
}

#[test]
#[ignore = "local gameplay frame benchmark"]
fn overlay_gameplay_costs() {
    use crate::app_controller::SessionInputState;
    use valkyria_render::{CameraState,FrameInput,LiveKeyBindings};
    use valkyria_ui::overlay_state::ModId;
    let (mut game,_tx,_rx,_connected)=make_test_session();
    game.spawned=true;
    game.set_screen(SessionScreen::None);
    let mut world=ClientWorld::new();
    let mut state=SessionInputState{overlay_enabled_for_app:true,
        modern_font:Some(std::sync::Arc::new(valkyria_ui::modern_font::ModernFontAtlas::try_load_bundled().unwrap())),..Default::default()};
    let cam=CameraState{pos:[0.,65.,0.],yaw_rad:0.,pitch_rad:0.};
    let f=FrameInput{display_width:1920,display_height:1080,..Default::default()};
    let keys=LiveKeyBindings::default();
    for mode in ["default","all","open"] {
        if mode=="all" {
            for id in ModId::ALL {state.overlay.store.profile_mut().get_mut(id).enabled=true;}
            state.overlay.state_version+=1;
        }
        if mode=="open" {
            state.overlay.open_menu();
            for _ in 0..90 {
                game.update_with_app_state(&mut world,&cam,&f,0.016,100.,&mut state,&keys,false,false,false,8,false);
            }
        }
        let mut runs=Vec::new();
        for _ in 0..6 {
            let start=std::time::Instant::now();
            for _ in 0..500 {
                let frame=game.update_with_app_state(&mut world,&cam,&f,0.0005,2000.,&mut state,&keys,false,false,false,8,false);
                std::hint::black_box(frame);
            }
            runs.push(start.elapsed().as_secs_f64()*2000.);
        }
        runs[1..].sort_by(f64::total_cmp);
        eprintln!("gameplay {mode} {:.2} us/frame",runs[3]);
    }
}

#[test]
fn look_back_renders_a_temporary_view_and_preserves_f5() {
    use crate::app_controller::SessionInputState;
    use valkyria_render::{CameraState, FrameInput, LiveKeyBindings};
    use valkyria_ui::overlay_state::ModId;

    let (mut game, _server, _client, _connected) = make_test_session();
    game.spawned = true;
    game.set_screen(SessionScreen::None);
    let mut world = ClientWorld::new();
    let mut state = SessionInputState { overlay_enabled_for_app: true, ..Default::default() };
    state.overlay.suggest_camera_key();
    state.overlay.store.profile_mut().get_mut(ModId::LookBack).enabled = true;
    let cam = CameraState { pos: [0., 65., 0.], yaw_rad: 0., pitch_rad: 0. };
    let mut frame = |down: bool, press: bool, f5: bool| {
        let input = FrameInput {
            display_width: 1280, display_height: 720,
            held_key_names: if down { vec!["KeyV".into()] } else { Vec::new() },
            last_pressed_key_name: press.then(|| "KeyV".into()),
            cycle_camera_pressed: f5,
            ..Default::default()
        };
        let out = game.update_with_app_state(&mut world, &cam, &input, 0.016, 60.,
            &mut state, &LiveKeyBindings::default(), false, false, false, 8, false);
        (game.camera_fx.third_person_mode, state.shortcuts.perspective, out.render_camera_override)
    };
    let (_, _, normal) = frame(false, false, false);
    let (saved, temporary, rear) = frame(true, true, false);
    assert_eq!((saved, temporary), (0, Some(2)));
    assert!(rear.is_some() && rear != normal);
    let (saved, temporary, restored) = frame(false, false, false);
    assert_eq!((saved, temporary, restored), (0, None, normal));
    frame(true, true, false);
    let (saved, temporary, chase) = frame(true, false, true);
    assert_eq!((saved, temporary), (1, None));
    assert_ne!(chase, rear);
    assert_eq!(frame(true, false, false).1, None);
    assert_eq!(frame(false, false, false).0, 1);
    assert_eq!(frame(true, true, false).1, Some(2));
    assert_eq!(frame(false, false, false).0, 1);
}

#[test]
fn overlay_capture_handles_chords_modifier_release_and_conflicts() {
    use crate::app_controller::SessionInputState;
    use valkyria_render::FrameInput;
    use valkyria_ui::overlay_state::{KeybindSlot as K, OverlayPage};
    let mut state = SessionInputState { overlay_enabled_for_app: true, ..Default::default() };
    state.overlay.suggest_camera_key();
    state.overlay.open_menu();
    state.overlay.page = OverlayPage::Keybinds;
    let input = |key: Option<&str>, held: &[&str]| FrameInput {
        display_width: 1280, display_height: 720,
        held_key_names: held.iter().map(|name| name.to_string()).collect(),
        ctrl_down: held.contains(&"ControlLeft"),
        last_pressed_key_name: key.map(str::to_string),
        ..Default::default()
    };
    state.overlay.capturing_keybind = Some(K::MediaPause);
    state.menu_input(&input(Some("ControlLeft"), &["ControlLeft"]), &[], 1., "");
    assert_eq!(state.overlay.capturing_keybind, Some(K::MediaPause));
    state.menu_input(&input(Some("Mouse5"), &["ControlLeft", "Mouse5"]), &[], 1.1, "");
    assert_eq!(state.overlay.keybind_value(K::MediaPause), "Ctrl+Mouse5");
    assert_eq!(state.overlay.capturing_keybind, None);

    state.overlay.capturing_keybind = Some(K::MediaNext);
    state.menu_input(&input(Some("AltRight"), &["AltRight"]), &[], 1.2, "");
    state.menu_input(&input(None, &[]), &[], 1.3, "");
    assert_eq!(state.overlay.keybind_value(K::MediaNext), "AltRight");
    state.overlay.capturing_keybind = Some(K::MediaNext);
    state.menu_input(&input(Some("KeyV"), &["KeyV"]), &[], 1.4, "");
    assert_eq!(state.overlay.bind_conflict.as_ref().unwrap().other, Some(K::LookBack));
    state.menu_input(&FrameInput { escape_pressed: true, ..input(Some("Escape"), &[]) }, &[], 1.5, "");
    assert!(state.overlay.bind_conflict.is_none() && state.overlay.is_open());
    assert_eq!(state.overlay.keybind_value(K::MediaNext), "AltRight");
    state.overlay.capturing_keybind = Some(K::MediaNext);
    state.menu_input(&FrameInput { focus_lost: true, ..input(None, &[]) }, &[], 1.6, "");
    assert_eq!(state.overlay.capturing_keybind, None);
    assert_eq!(state.overlay.keybind_value(K::MediaNext), "AltRight");
}

#[test]
fn ping_fallback_distinguishes_local_missing_masked_and_measured_values() {
    let (mut game, _server, _client, _connected) = make_test_session();
    game.is_singleplayer = true;
    assert_eq!(game.local_ping_ms(), 0);
    game.is_singleplayer = false;
    assert_eq!(game.local_ping_ms(), -1);
    let id = [42; 16];
    game.tab_players.insert(id, TabPlayerEntry {
        name: game.username.clone(), display_name: None, ping_ms: 0,
        gamemode: 0, score: None, team_name: String::new(),
    });
    for (sample, expected) in [(0,-1), (1,-1), (-1,-1), (57,57)] {
        game.tab_players.get_mut(&id).unwrap().ping_ms = sample;
        assert_eq!(game.local_ping_ms(), expected);
    }
}

#[test]
fn chat_wing_matches_sender_only_and_never_changes_text_or_links() {
    use valkyria_ui::{ScaledResolution,screens::PauseLayout};
    let (mut game, server, _client, _connected) = make_test_session();
    let mut world = ClientWorld::new();
    game.spawned=true;
    game.username="Nova".into();
    game.set_screen(SessionScreen::ChatInput);
    game.chat_scale=1.;
    game.chat_width=1.;
    let res=ScaledResolution::new(1280,720,2,false);
    for (json,position,marked) in [
        (r#"{"text":"<Willow> Nova: hi"}"#,0,false),
        (r#"{"text":"Nova joined the game"}"#,0,false),
        (r#"{"text":"Nova: system notice"}"#,1,false),
        (r#"{"text":"<Nova> Hello"}"#,0,true),
        (r#"{"text":"§b[VIP] §fNova » hi"}"#,0,true),
        (r#"{"text":"Nova: hello","clickEvent":{"action":"suggest_command","value":"/reply"},"hoverEvent":{"action":"show_text","value":"Info"}}"#,0,true)
    ] {
        server.send(ServerPacket::Chat {json:json.into(),position}).unwrap();
        game.pump_packets(&mut world);
        assert_eq!(game.chat.messages()[0].client_wing,marked,"{json}: {:?} / {:?}", game.chat.messages()[0].plain_text, game.parse_chat_json_localized(json));
    }
    assert_eq!(game.chat.messages()[0].plain_text,"Nova: hello");
    let (x,y)=game.chat_origin(res);
    game.handle_chat_click(res,(x+3.)*2.,(y-3.)*2.,false);
    assert_eq!(game.chat_input.text,"");
    game.handle_chat_click(res,(x+12.)*2.,(y-3.)*2.,false);
    assert_eq!(game.chat_input.text,"/reply");
    let mut tip=valkyria_ui::ScreenDrawBatches::new();
    game.push_chat_hover_tooltip(&mut tip,res,(x+3.)*2.,(y-3.)*2.);
    assert!(tip.batches.is_empty());
    game.push_chat_hover_tooltip(&mut tip,res,(x+12.)*2.,(y-3.)*2.);
    assert!(!tip.batches.is_empty());
    let hud=|s:&GameSession|s.build_vanilla_hud_state_cached(valkyria_ui::ScaledResolution::new(1280,720,2,false), None,0.,false,false,None,None).1;
    assert_eq!(hud(&game).chat_wings.iter().filter(|v|**v).count(),3);
    game.pause_layout=PauseLayout::PrivateStandard;
    assert!(!hud(&game).chat_wings.iter().any(|v|*v));
    game.chat_input.open_with("");
    game.handle_chat_click(res,(x+3.)*2.,(y-3.)*2.,false);
    assert_eq!(game.chat_input.text,"/reply");
    game.pause_layout=PauseLayout::Standard;
    game.chat_width=0.;
    let old_len=game.chat.messages().len();
    server.send(ServerPacket::Chat{json:r#"{"text":"<Nova> long text with many wrapped lines and more words"}"#.into(),position:0}).unwrap();
    game.pump_packets(&mut world);
    let count=game.chat.messages().len()-old_len;
    assert!(count>1);
    assert_eq!(game.chat.messages().iter().take(count).filter(|m|m.client_wing).count(),1);
    assert!(game.chat.messages()[count-1].client_wing);
}

#[test]
fn moved_chat_click_hover_and_insert_use_the_drawn_origin() {
    use valkyria_ui::{overlay_state::{ModId,ModConfig}, details::Field, game_hud::ChatLayout};
    let (mut game, _server, _client, _connected) = make_test_session();
    game.spawned=true;
    game.set_screen(SessionScreen::ChatInput);
    let res=valkyria_ui::ScaledResolution::new(1280,720,2,false);
    let mut cfg=ModConfig::default_for(ModId::ChatTweaks);
    cfg.x=0.37;
    cfg.y=0.4;
    cfg.scale=0.8;
    cfg.set(Field::ChatPanelWidth,40);
    cfg.set(Field::ChatOpenHeight,40);
    cfg.set(Field::ChatClosedHeight,18);
    game.tuning.chat=Some(ChatLayout::from_config(&cfg,[1.,1.,1.,0.44]));
    game.tuning.chat_gap=2;
    game.push_chat_json_vanilla(r#"{"text":"Sample link","clickEvent":{"action":"suggest_command","value":"/sample"},"insertion":"player","hoverEvent":{"action":"show_text","value":"Info"}}"#);
    let (x,y)=game.chat_origin(res);
    let (mx,my)=((x+4.)*2.,(y-3.)*2.);
    game.handle_chat_click(res,10.,(res.scaled_height as f32-31.)*2.,false);
    assert_eq!(game.chat_input.text,"");
    game.handle_chat_click(res,mx,my,false);
    assert_eq!(game.chat_input.text,"/sample");
    game.chat_input.open_with("");
    game.handle_chat_click(res,mx,my,true);
    assert_eq!(game.chat_input.text,"player");
    let mut batches=valkyria_ui::ScreenDrawBatches::new();
    game.push_chat_hover_tooltip(&mut batches,res,mx,my);
    assert!(!batches.batches.is_empty());
}

#[test]
fn tab_badges_show_self_before_network_and_hide_immediately_in_private_mode() {
    use valkyria_ui::{ScreenTexture, ScaledResolution, screens::PauseLayout};
    let (mut game, _server, _client, _connected) = make_test_session();
    game.is_singleplayer = false;
    game.username = "Nova".into();
    game.self_uuid = "01".repeat(16);
    let row = |name:&str| TabPlayerEntry {name:name.into(),display_name:Some("Nova".into()),..Default::default()};
    game.tab_players.insert([1;16],row("Masked"));
    game.tab_players.insert([2;16],row("Nova"));
    let res = ScaledResolution::new(854,480,2,false);
    let count = |s:&GameSession| s.build_overlay_batches_cached(res,true,false,0.).unwrap().1
        .batches.iter().filter(|(t,_)|*t == ScreenTexture::TabWing)
        .map(|(_,b)|b.vertices.len()/4).sum::<usize>();
    assert_eq!(count(&game),1);
    game.pause_layout = PauseLayout::PrivateStandard;
    assert_eq!(count(&game),0);
    game.pause_layout = PauseLayout::Standard;
    assert_eq!(count(&game),1);
    game.tab_players.remove(&[1;16]);
    assert_eq!(count(&game),1);
    game.tab_players.insert([3;16],row("nova"));
    assert_eq!(count(&game),0);
    game.tab_players.clear();
    assert_eq!(count(&game),1);
}

#[test]
fn tab_style_updates_the_real_cached_roster_and_restores_vanilla() {
    use valkyria_ui::{details::Field, game_hud::TabStyle, overlay_state::{ModConfig, ModId}};
    let (mut game, _server, _client, _connected) = make_test_session();
    game.is_singleplayer=false;
    game.tab_header=Some("Server roster".into());
    for i in 1..=21 {
        game.tab_players.insert([i;16],TabPlayerEntry{
            name:format!("player_{i:02}"),ping_ms:42,..Default::default()
        });
    }
    let res=valkyria_ui::ScaledResolution::new(854,480,0,false);
    let draw=|game:&GameSession|game.build_overlay_batches_cached(res,true,false,0.).unwrap();
    let (original,vanilla)=draw(&game);
    let mut cfg=ModConfig::default_for(ModId::TabList);
    cfg.set(Field::TabLimit,8);
    cfg.set(Field::TabPing,2);
    game.tuning.tab=Some(TabStyle::new(&cfg));
    let (configured,first)=draw(&game);
    assert_ne!(original,configured);
    assert!(!Arc::ptr_eq(&vanilla,&first));
    assert!(Arc::ptr_eq(&first,&draw(&game).1));
    cfg.x=0.25;
    cfg.y=0.15;
    game.tuning.tab=Some(TabStyle::new(&cfg));
    let (moved,second)=draw(&game);
    assert_ne!(moved,configured);
    assert!(!Arc::ptr_eq(&first,&second));
    game.tuning.tab=None;
    let (_,restored)=draw(&game);
    assert_eq!(restored.batches.len(),vanilla.batches.len());
    for ((_,a),(_,b)) in restored.batches.iter().zip(&vanilla.batches) {
        assert_eq!(a.vertices.len(),b.vertices.len());
        assert!(a.vertices.iter().zip(&b.vertices).all(|(a,b)|a.pos==b.pos));
    }
}

#[test]
fn hud_animates_only_between_changes_and_respects_reduce_motion() {
    let (mut game, _tx, _rx, _connected) = make_test_session();
    let sample = |g: &GameSession| g.build_vanilla_hud_state_cached(valkyria_ui::ScaledResolution::new(1280,720,2,false), None, 0., false, false, None, None);
    game.elapsed_secs = 1.;
    let (_, first) = sample(&game);
    game.inventory.selected_hotbar = 4;
    let (version, changed) = sample(&game);
    assert_ne!(first.selected_slot, changed.selected_slot);
    assert!(changed.motion.running());
    assert_eq!(version, sample(&game).0);
    game.elapsed_secs += 0.05;
    assert_ne!(version, sample(&game).0);
    game.elapsed_secs += 0.3;
    let (stable, hud) = sample(&game);
    assert!(!hud.motion.running());
    game.elapsed_secs += 0.01;
    assert_eq!(stable, sample(&game).0);
    game.extras.reduce_motion = true;
    game.inventory.selected_hotbar = 2;
    assert!(!sample(&game).1.motion.running());
}

#[test]
fn fullbright_overlay_updates_the_live_lightmap_without_editing_video_settings() {
    use crate::app_controller::SessionInputState;
    use valkyria_render::{CameraState, FrameInput, LiveKeyBindings};
    use valkyria_ui::{details::Field, overlay_state::ModId};
    let (mut game, _tx, _rx, _connected) = make_test_session();
    game.spawned = true;
    game.gamma_setting = 0.37;
    game.set_screen(SessionScreen::None);
    let mut world = ClientWorld::new();
    let mut state = SessionInputState {
        overlay_enabled_for_app: true,
        ..Default::default()
    };
    let c = state.overlay.store.profile_mut().get_mut(ModId::Fullbright);
    c.enabled = true;
    c.set(Field::Brightness, 45);
    let camera = CameraState {
        pos: [0., 65., 0.],
        yaw_rad: 0.,
        pitch_rad: 0.,
    };
    let input = FrameInput {
        display_width: 1280,
        display_height: 720,
        ..Default::default()
    };
    let mut frame = |state: &mut SessionInputState| {
        game.update_with_app_state(
            &mut world,
            &camera,
            &input,
            0.01,
            100.,
            state,
            &LiveKeyBindings::default(),
            false,
            false,
            false,
            8,
            false,
        );
        game.current_lightmap_params()
    };
    let p = frame(&mut state);
    assert!((p.fullbright_strength - 0.45).abs() < 0.0001);
    assert_eq!(p.gamma_setting, 0.37);
    state.overlay.store.profile_mut().get_mut(ModId::Fullbright).enabled = false;
    let off = frame(&mut state);
    assert_eq!(off.fullbright_strength, 0.);
    assert_eq!(off.gamma_setting, 0.37);
    assert_eq!(game.gamma_setting, 0.37);
}


#[test]
fn overlay_cps_preserves_batched_input_and_ignores_menu_clicks() {
    use crate::app_controller::SessionInputState;
    use valkyria_render::{CameraState,FrameInput,LiveKeyBindings};
    let (mut game,_tx,_rx,_connected)=make_test_session();
    game.spawned=true;
    game.set_screen(SessionScreen::None);
    let mut world=ClientWorld::new();
    let mut state=SessionInputState{overlay_enabled_for_app:true,..Default::default()};
    let camera=CameraState{pos:[0.,65.,0.],yaw_rad:0.,pitch_rad:0.};
    for (a,b,grabbed,expected) in [(3,2,true,(3,2)),(0,1,true,(4,3)),(5,3,false,(4,3))] {
        let f=FrameInput{display_width:854,display_height:480,mouse_grabbed:grabbed,
            left_click_pressed:true,left_click_count:a,right_click_pressed:true,right_click_count:b,..Default::default()};
        game.update_with_app_state(&mut world,&camera,&f,0.016,60.,&mut state,&LiveKeyBindings::default(),false,false,false,8,false);
        assert_eq!(state.overlay.prune_clicks(game.elapsed_secs),expected);
    }
}

#[test]
fn live_scoreboard_repositions_anchored_session_timer_when_rows_change() {
    use crate::app_controller::SessionInputState;
    use valkyria_render::{CameraState,FrameInput,LiveKeyBindings};
    use valkyria_ui::overlay_state::{ModId,config::HudPin};
    let (mut game,_tx,_rx,_connected)=make_test_session();
    game.spawned=true;
    game.set_screen(SessionScreen::None);
    let mut world=ClientWorld::new();
    let mut state=SessionInputState{overlay_enabled_for_app:true,..Default::default()};
    let p=state.overlay.store.profile_mut();
    p.get_mut(ModId::ScoreboardTweaks).enabled=true;
    let timer=p.get_mut(ModId::SessionTime);
    timer.enabled=true;
    timer.pin=Some(HudPin{parent:Some(ModId::ScoreboardTweaks),own:[2,2],target:[2,0],
        offset:[0.,-16.],stack:true});
    let camera=CameraState{pos:[0.,65.,0.],yaw_rad:0.,pitch_rad:0.};
    let f=FrameInput{display_width:1280,display_height:720,..Default::default()};
    game.scoreboard.handle_s3b_objective("board",0,Some("Test"),None);
    game.scoreboard.set_display_slot(1,"board");
    let mut previous=1000.;
    for count in [3,6,9] {
        for index in 0..count{game.scoreboard.update_score(format!("Row {index}"),"board",index);}
        game.update_with_app_state(&mut world,&camera,&f,0.016,60.,&mut state,&LiveKeyBindings::default(),false,false,false,8,false);
        let [l,t,w,_]=state.overlay_tel_scratch.sidebar_rect.unwrap();
        let (_,x,y,tw,th)=state.overlay.hud_rects.iter().copied().find(|r|r.0==ModId::SessionTime).unwrap();
        assert!((x+tw-l-w).abs()<1.1 && (y+th+16.-t).abs()<1.1,"{x} {y} {tw} {th}, {l} {t} {w}");
        assert!(y<previous);
        previous=y;
    }
}

#[test]
fn done_commits_recent_hud_drag_and_draws_the_stack_on_the_first_game_frame() {
    use crate::app_controller::SessionInputState;
    use valkyria_render::{CameraState, FrameInput, LiveKeyBindings};
    use valkyria_ui::overlay_state::{ModId, OverlayRuntime, config::HudPin};
    use valkyria_ui::overlay_ui::HitAction;
    use ModId::{Keystrokes, FrameTime, SessionTime, ScoreboardTweaks, TabList};
    let (mut game, _tx, _rx, _connection) = make_test_session();
    game.spawned = true;
    game.is_singleplayer = true;
    game.gui_scale_setting = 2;
    game.set_screen(SessionScreen::None);
    let mut world = ClientWorld::new();
    let dir = std::env::temp_dir().join(format!(
        "valk-hud-{}-{}", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("overlay_profiles.json");
    let mut state = SessionInputState {
        overlay_enabled_for_app: true,
        overlay_path: path.clone(),
        ..Default::default()
    };
    let ids = [SessionTime, Keystrokes, FrameTime];
    let profile = state.overlay.store.profile_mut();
    for id in ModId::ALL {
        profile.get_mut(id).enabled = ids.contains(&id) || matches!(id, ScoreboardTweaks | TabList);
    }
    let board = profile.get_mut(ScoreboardTweaks);
    board.x = 0.921;
    board.y = 0.6267;
    for (id, parent) in [(FrameTime, ScoreboardTweaks), (Keystrokes, FrameTime), (SessionTime, Keystrokes)] {
        profile.get_mut(id).pin = Some(HudPin {
            parent: Some(parent), stack: true, own: [2,2], target: [2,0], offset: [0.,-16.],
        });
    }
    let mut input = FrameInput { display_width:2560, display_height:1385, ..Default::default() };
    let camera = CameraState { pos: [0.,65.,0.], yaw_rad:0., pitch_rad:0. };
    let mut draw = |s: &mut SessionInputState, input: &FrameInput| {
        game.update_with_app_state(&mut world,&camera,input,0.016,60.,s,&LiveKeyBindings::default(),false,false,false,8,false)
    };
    let layout = |rt: &OverlayRuntime| ids.map(|id| {
        rt.hud_rects.iter().copied().find(|r| r.0 == id).unwrap()
    });
    state.overlay.enter_editor();
    draw(&mut state, &input);
    let before = layout(&state.overlay);
    let done = state.overlay_ui.hits.iter().find(|h| h.action == HitAction::ExitEditor).unwrap();
    input.mouse_x_px = done.x + done.w / 2.;
    input.mouse_y_px = done.y + done.h / 2.;
    input.left_click_pressed = true;
    input.left_mouse_down = true;
    state.overlay.mark_changed(0.016);
    for pass in 0..3 {
        let frame = draw(&mut state, &input);
        assert!(!state.overlay.is_open());
        assert!(path.exists() && !state.overlay.dirty_save);
        assert_eq!(layout(&state.overlay), before, "pass {pass}");
        let (_, batches) = frame.overlay_cached.as_ref().expect("game HUD");
        for (id,x,y,w,h) in before {
            assert!(batches.batches.iter().any(|(_,b)| b.vertices.iter().any(|v| {
                (x..=x+w).contains(&v.pos[0]) && (y..=y+h).contains(&v.pos[1]) && v.color[3] > 0.
            })), "no visible geometry for {id:?} on pass {pass}");
        }
        input.left_click_pressed = false;
        input.left_mouse_down = false;
        if pass==1 {
            state.overlay = OverlayRuntime::load(&path);
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}


#[test]
fn xp_tween_keeps_the_same_cached_hud_until_a_bar_pixel_changes() {
    let (mut game, _tx, _rx, _connected) = make_test_session();
    let res = valkyria_ui::ScaledResolution::new(1280, 720, 2, false);
    let sample = |g: &GameSession| g.build_vanilla_hud_state_cached(res, None, 0., false, false, None, None);
    game.gamemode = 0;
    game.elapsed_secs = 1.;
    game.xp_bar = 0.;
    let _ = sample(&game);
    game.xp_bar = 0.1;
    let (version, first) = sample(&game);
    game.elapsed_secs += 0.0001;
    let (same, next) = sample(&game);
    assert_eq!(version, same);
    assert!(Arc::ptr_eq(&first, &next));
    game.elapsed_secs += 0.04;
    assert_ne!(version, sample(&game).0);
}
