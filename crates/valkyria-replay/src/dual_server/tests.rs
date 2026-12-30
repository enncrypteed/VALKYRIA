use super::compare::dedup_consecutive;
use std::collections::{BTreeMap, BTreeSet};
use valkyria_protocol::{write_string, write_varint};
use super::*;

#[test]
fn dual_server_direct_harness_lockstep_self_consistency() {
    let actions = vec![
        LockstepAction::SummonRelative {
            entity: "PrimedTnt".into(),
            dx: 0.0, dy: 1.0, dz: 0.0, nbt: None,
        },
        LockstepAction::StepTicks(90),
    ];
    let a = run_on_direct_harness("LockstepA", &actions);
    let b = run_on_direct_harness("LockstepB", &actions);
    assert!(a.join_game_received);
    assert!(a.explosions >= 1, "expected TNT explosion S2C packet");
    let diff = compare_lockstep_summaries(a, b);
    assert!(diff.is_clean(), "determinism diff: {:?}", diff.mismatches);
}

#[test]
fn dual_server_direct_harness_standard_gameplay_session() {
    let cfg = IntegratedServerConfig {
        seed: 189,
        gamemode: 1,
        difficulty: 0,
        ..IntegratedServerConfig::default()
    };
    let actions = standard_gameplay_lockstep_actions();
    let a = run_on_direct_harness_with_config(cfg.clone(), "PlayerA", &actions);
    let b = run_on_direct_harness_with_config(cfg, "PlayerB", &actions);

    assert!(a.join_game_received);
    assert_eq!(a.join_game_gamemode, Some(1));
    assert_eq!(a.join_game_difficulty, Some(0));
    assert!(a.spawn_pos.is_some());
    assert!(a.chunks_received > 0);
    assert!(
        a.bulk_chunk_packets > 0,
        "expected batched 0x26 MapChunkBulk packets on join"
    );
    assert_eq!(
        a.window_items_count, 1,
        "expected only initial join S30 WindowItems (zero S30 floods on C0E clicks)"
    );
    assert!(a.decode_errors.is_empty(), "decode errors: {:?}", a.decode_errors);
    assert_eq!(a.rubberband_count, 0, "unexpected movement rubberband");
    assert!(
        has_vanilla_chat_type_text(&a.chat_messages, "lockstep_ping_189"),
        "vanilla chat.type.text JSON missing: {:?}",
        a.chat_messages
    );
    assert_eq!(
        a.confirm_transactions.len(),
        17,
        "expected all 17 C0E transactions confirmed"
    );
    assert!(
        a.confirm_transactions.iter().all(|tx| tx.accepted),
        "all C0E transactions must be accepted: {:?}",
        a.confirm_transactions
    );
    // Verify incremental S2F SetSlot captured 2x2 crafting (Oak Planks -> Crafting Table),
    // Mode 1 Shift-Click -> slot 9, Mode 2 Hotbar swap -> slot 37, and Mode 4 Drop -> Stone x7
    assert!(
        a.set_slots.iter().any(|ev| ev.window_id == 0
            && ev.slot == 0
            && ev.item == Some(SlotItemSummary { id: 5, count: 4, damage: 0 })),
        "expected 2x2 crafted 4 Oak Planks in slot 0 via S2F"
    );
    assert!(
        a.set_slots.iter().any(|ev| ev.window_id == 0
            && ev.slot == 0
            && ev.item == Some(SlotItemSummary { id: 58, count: 1, damage: 0 })),
        "expected 2x2 crafted Crafting Table in slot 0 via S2F"
    );
    assert!(
        a.set_slots.iter().any(|ev| ev.window_id == 0
            && ev.slot == 39
            && ev.item == Some(SlotItemSummary { id: 58, count: 1, damage: 0 })),
        "expected Crafting Table placed into slot 39 via S2F"
    );
    assert!(
        a.set_slots.iter().any(|ev| ev.window_id == 0
            && ev.slot == 9
            && ev.item == Some(SlotItemSummary { id: 1, count: 8, damage: 0 })),
        "expected Mode 1 Shift-Click Stone x8 in slot 9 via S2F"
    );
    assert!(
        a.set_slots.iter().any(|ev| ev.window_id == 0
            && ev.slot == 37
            && ev.item == Some(SlotItemSummary { id: 1, count: 7, damage: 0 })),
        "expected Mode 4 Drop leaving Stone x7 in slot 37 via S2F"
    );
    assert!(
        a.dropped_item_spawns >= 1,
        "expected S0E EntityItem spawn from Mode 4 drop / Survival dig"
    );
    assert_eq!(
        a.gamemode_changes,
        vec![0, 1],
        "expected Survival (0) -> Creative (1) gamemode transitions"
    );
    assert_eq!(
        a.relative_block_history.get("0,0,0"),
        Some(&vec![16, 0, 48, 0]),
        "expected Creative Stone place/break (16->0) then Survival Dirt place/dig (48->0): {:?}",
        a.relative_block_history
    );
    assert_eq!(a.slot_checkpoints.len(), 1);
    assert_eq!(
        a.slot_checkpoints[0].slots.get(&37),
        Some(&Some(SlotItemSummary { id: 1, count: 7, damage: 0 }))
    );
    assert_eq!(
        a.slot_checkpoints[0].slots.get(&39),
        Some(&Some(SlotItemSummary { id: 58, count: 1, damage: 0 }))
    );
    let diff = compare_lockstep_summaries(a, b);
    assert!(diff.is_clean(), "determinism diff: {:?}", diff.mismatches);
}

#[test]
fn comparator_diffs_all_scripted_rel_blocks_and_extended_metrics() {
    let mut base = ServerLockstepSummary {
        label: "ref".to_owned(),
        join_game_received: true,
        join_game_gamemode: Some(1),
        join_game_difficulty: Some(0),
        ..Default::default()
    };
    base.scripted_rel_blocks.insert("0,0,0".to_owned());
    base.scripted_rel_blocks.insert("2,0,-1".to_owned());
    base.relative_block_history
        .insert("0,0,0".to_owned(), vec![16, 0]);
    base.relative_block_history
        .insert("2,0,-1".to_owned(), vec![880, 881, 880]);
    base.open_windows.push(OpenWindowEvent {
        window_id: 1,
        window_type: "minecraft:anvil".to_owned(),
        slot_count: 0,
        entity_id_present: false,
    });
    base.window_properties.push(WindowPropertyEvent {
        window_id: 1,
        property: 0,
        value: 1,
    });
    base.entity_status_opcodes.insert(2, 1);
    base.entity_status_opcodes.insert(9, 1);
    base.set_experience_count = 2;
    base.saw_nonzero_experience = true;
    base.block_entity_data_events.push(BlockEntityDataEvent {
        rel_pos: Some("2,0,-1".to_owned()),
        action: 6,
        has_nbt: true,
    });
    base.slot_checkpoints.push(InventoryCheckpoint {
        name: "cp1".to_owned(),
        slots: BTreeMap::from([(
            36,
            Some(SlotItemSummary {
                id: 265,
                count: 1,
                damage: 0,
            }),
        )]),
    });

    // Identical copy (plus an unrelated ambient reference block update) must pass cleanly
    let mut ref_with_ambient = base.clone();
    ref_with_ambient
        .relative_block_history
        .insert("24,-2,19".to_owned(), vec![0]);
    let clean = compare_lockstep_summaries(ref_with_ambient, base.clone());
    assert!(clean.is_clean(), "unexpected mismatches: {:?}", clean.mismatches);
    assert!(!clean.notes.is_empty(), "expected ambient note");

    // Diverge every extended dimension and ensure each triggers a concrete mismatch
    let mut bad = base.clone();
    bad.label = "candidate".to_owned();
    bad.relative_block_history
        .insert("2,0,-1".to_owned(), vec![880]); // missed redstone pulse
    bad.open_windows[0].window_type = "minecraft:chest".to_owned();
    bad.window_properties[0].value = 5;
    bad.entity_status_opcodes.remove(&9);
    bad.saw_nonzero_experience = false;
    bad.block_entity_data_events[0].action = 4;
    bad.slot_checkpoints[0].slots.insert(
        36,
        Some(SlotItemSummary {
            id: 265,
            count: 2,
            damage: 0,
        }),
    );

    let report = compare_lockstep_summaries(base, bad);
    assert!(!report.is_clean());
    assert!(
        report.mismatches.iter().any(|m| m.contains("rel_block@\"2,0,-1\"")),
        "expected non-origin rel_block diff: {:?}",
        report.mismatches
    );
    assert!(
        report.mismatches.iter().any(|m| m.contains("open_windows (S2D)")),
        "expected S2D diff: {:?}",
        report.mismatches
    );
    assert!(
        report.mismatches.iter().any(|m| m.contains("window_property (S31)")),
        "expected S31 diff: {:?}",
        report.mismatches
    );
    assert!(
        report
            .mismatches
            .iter()
            .any(|m| m.contains("entity_status_opcodes (S19)")),
        "expected S19 diff: {:?}",
        report.mismatches
    );
    assert!(
        report.mismatches.iter().any(|m| m.contains("set_experience (S1F)")),
        "expected S1F diff: {:?}",
        report.mismatches
    );
    assert!(
        report
            .mismatches
            .iter()
            .any(|m| m.contains("block_entity_data (S35)")),
        "expected S35 diff: {:?}",
        report.mismatches
    );
    assert!(
        report.mismatches.iter().any(|m| m.contains("slot_checkpoint \"cp1\"")),
        "expected S2F checkpoint diff: {:?}",
        report.mismatches
    );
}

#[test]
fn scenario_enum_parsing_and_multi_report() {
    assert_eq!(LockstepScenario::ALL.len(), 6);
    for sc in LockstepScenario::ALL {
        assert_eq!(LockstepScenario::parse(sc.as_str()), Some(sc));
        assert!(!sc.actions().is_empty());
    }
    assert_eq!(
        LockstepScenario::parse("deep_mechanics"),
        Some(LockstepScenario::DeepMechanics)
    );
    assert_eq!(LockstepScenario::parse("unknown"), None);

    let multi = MultiScenarioLockstepReport::from_results(vec![
        ScenarioRunResult {
            scenario: "standard".to_owned(),
            passed: true,
            diff_count: 0,
            mismatches: vec![],
            notes: vec![],
        },
        ScenarioRunResult {
            scenario: "survival".to_owned(),
            passed: false,
            diff_count: 2,
            mismatches: vec!["a".to_owned(), "b".to_owned()],
            notes: vec![],
        },
    ]);
    assert!(!multi.is_clean());
    assert_eq!(multi.total_scenarios, 2);
    assert_eq!(multi.passed_scenarios, 1);
    assert_eq!(multi.failed_scenarios, 1);
    assert_eq!(multi.total_diffs, 2);
}

#[test]
fn dual_server_direct_harness_survival_scenario() {
    let cfg = IntegratedServerConfig {
        seed: 189,
        gamemode: 1,
        difficulty: 0,
        ..IntegratedServerConfig::default()
    };
    let actions = survival_lockstep_actions();
    let a = run_on_direct_harness_with_config(cfg.clone(), "SurvA", &actions);
    let b = run_on_direct_harness_with_config(cfg, "SurvB", &actions);

    assert!(a.decode_errors.is_empty(), "decode errors: {:?}", a.decode_errors);
    assert_eq!(a.gamemode_changes, vec![0, 1]);
    assert!(a.entity_velocity_count > 0, "expected S12 velocity from combat");
    assert!(
        a.entity_status_opcodes.contains_key(&2),
        "expected S19 hurt status (2): {:?}",
        a.entity_status_opcodes
    );
    assert!(
        a.entity_status_opcodes.contains_key(&3),
        "expected S19 death status (3): {:?}",
        a.entity_status_opcodes
    );
    assert!(
        a.entity_status_opcodes.contains_key(&9),
        "expected S19 finish-eating status (9): {:?}",
        a.entity_status_opcodes
    );
    assert!(a.set_experience_count > 0 && a.saw_nonzero_experience, "expected S1F XP gain from combat");
    assert_eq!(a.respawn_count, 1, "expected S07 Respawn after /kill + C16");
    assert_eq!(a.last_health, Some(20.0), "expected full health after respawn");
    assert_eq!(
        a.slot_checkpoints
            .iter()
            .find(|c| c.name == "survival_after_eat")
            .and_then(|c| c.slots.get(&37)),
        Some(&Some(SlotItemSummary { id: 322, count: 1, damage: 0 })),
        "expected Golden Apple count 2 -> 1 after eating"
    );
    assert_eq!(
        a.slot_checkpoints
            .iter()
            .find(|c| c.name == "survival_after_tool_mine")
            .and_then(|c| c.slots.get(&38)),
        Some(&Some(SlotItemSummary { id: 257, count: 1, damage: 1 })),
        "expected Iron Pickaxe durability damage == 1 after mining Stone"
    );

    let diff = compare_lockstep_summaries(a, b);
    assert!(diff.is_clean(), "survival determinism diff: {:?}", diff.mismatches);
}

#[test]
fn dual_server_direct_harness_containers_scenario() {
    let cfg = IntegratedServerConfig {
        seed: 189,
        gamemode: 1,
        difficulty: 0,
        ..IntegratedServerConfig::default()
    };
    let actions = containers_lockstep_actions();
    let a = run_on_direct_harness_with_config(cfg.clone(), "ContA", &actions);
    let b = run_on_direct_harness_with_config(cfg, "ContB", &actions);

    assert!(a.decode_errors.is_empty(), "decode errors: {:?}", a.decode_errors);
    let open_types: Vec<&str> = a
        .open_windows
        .iter()
        .map(|w| w.window_type.as_str())
        .collect();
    assert_eq!(
        open_types,
        vec![
            "minecraft:chest",
            "minecraft:chest",
            "minecraft:crafting_table",
            "minecraft:furnace",
            "minecraft:anvil",
            "minecraft:enchanting_table",
        ],
        "expected all 6 S2D container opens: {:?}",
        a.open_windows
    );
    assert!(
        a.confirm_transactions.iter().all(|tx| tx.accepted),
        "all container C0E clicks must be accepted: {:?}",
        a.confirm_transactions
    );
    assert!(
        a.window_properties.iter().any(|p| p.property == 2 && p.value > 0),
        "expected Furnace S31 cook_time progress updates"
    );
    // Trapped Chest adjacent Redstone Wire at (-2, 0, 1) must pulse 880 -> 881 -> 880
    let wire_hist = a
        .relative_block_history
        .get("-2,0,1")
        .expect("expected Trapped Chest adjacent wire history at -2,0,1");
    let wire_dedup = dedup_consecutive(wire_hist);
    assert!(
        wire_dedup.windows(3).any(|w| w == [880, 881, 880]),
        "expected Trapped Chest redstone wire pulse [880, 881, 880], got {wire_dedup:?}"
    );
    assert_eq!(
        a.slot_checkpoints
            .iter()
            .find(|c| c.name == "containers_after_3x3_craft")
            .and_then(|c| c.slots.get(&38)),
        Some(&Some(SlotItemSummary { id: 257, count: 1, damage: 0 })),
        "expected 3x3 crafted Iron Pickaxe in slot 38"
    );
    assert_eq!(
        a.slot_checkpoints
            .iter()
            .find(|c| c.name == "containers_after_furnace_smelt")
            .and_then(|c| c.slots.get(&38)),
        Some(&Some(SlotItemSummary { id: 265, count: 1, damage: 0 })),
        "expected smelted Iron Ingot in slot 38"
    );
    assert_eq!(
        a.slot_checkpoints
            .iter()
            .find(|c| c.name == "containers_after_anvil_rename")
            .and_then(|c| c.slots.get(&37)),
        Some(&Some(SlotItemSummary { id: 267, count: 1, damage: 0 })),
        "expected Anvil-renamed Iron Sword in slot 37"
    );

    let diff = compare_lockstep_summaries(a, b);
    assert!(diff.is_clean(), "containers determinism diff: {:?}", diff.mismatches);
}

#[test]
fn dual_server_direct_harness_entities_vehicles_scenario() {
    let cfg = IntegratedServerConfig {
        seed: 189,
        gamemode: 1,
        difficulty: 0,
        ..IntegratedServerConfig::default()
    };
    let actions = entities_vehicles_lockstep_actions();
    let a = run_on_direct_harness_with_config(cfg.clone(), "EntA", &actions);
    let b = run_on_direct_harness_with_config(cfg, "EntB", &actions);

    assert!(a.decode_errors.is_empty(), "decode errors: {:?}", a.decode_errors);
    assert!(a.spawned_mob_types.contains(&100), "expected Horse (100) spawn");
    assert!(a.spawned_mob_types.contains(&90), "expected Pig (90) spawn");
    assert!(
        a.spawned_mob_types.contains(&57),
        "expected Lightning Pig -> PigZombie (57) conversion: {:?}",
        a.spawned_mob_types
    );
    assert!(a.spawned_object_types.contains(&10), "expected Minecart (10) spawn");
    assert!(a.spawned_object_types.contains(&60), "expected Bow Arrow (60) spawn");
    assert!(a.spawned_object_types.contains(&90), "expected FishingHook (90) spawn");
    assert!(a.entity_attach_count >= 4, "expected mount+unmount S1B for Horse and Minecart");
    assert_eq!(a.global_entity_spawns, 1, "expected S2C LightningBolt global entity spawn");

    let diff = compare_lockstep_summaries(a, b);
    assert!(
        diff.is_clean(),
        "entities-vehicles determinism diff: {:?}",
        diff.mismatches
    );
}

#[test]
fn dual_server_direct_harness_redstone_world_scenario() {
    let cfg = IntegratedServerConfig {
        seed: 189,
        gamemode: 1,
        difficulty: 0,
        ..IntegratedServerConfig::default()
    };
    let actions = redstone_world_lockstep_actions();
    let a = run_on_direct_harness_with_config(cfg.clone(), "RedA", &actions);
    let b = run_on_direct_harness_with_config(cfg, "RedB", &actions);

    assert!(a.decode_errors.is_empty(), "decode errors: {:?}", a.decode_errors);
    // Piston head at (4, 0, 0) must extend (block 34) and retract back to Air (0)
    let piston_ext = a
        .relative_block_history
        .get("4,0,0")
        .expect("expected Piston extension history at 4,0,0");
    assert!(
        piston_ext.iter().any(|&st| (st >> 4) == 34),
        "expected Piston Head (block 34) at 4,0,0, got {piston_ext:?}"
    );
    assert_eq!(piston_ext.last().copied(), Some(0), "expected Piston retraction to Air");
    // Oak Door at (1, 0, -1) directly adjacent to Lever(1,0,0) must toggle open bit (meta & 4)
    let door_hist = a
        .relative_block_history
        .get("1,0,-1")
        .expect("expected Oak Door history at 1,0,-1");
    assert!(
        door_hist.iter().any(|&st| (st >> 4) == 64 && (st & 4) != 0),
        "expected Oak Door powered open state at 1,0,-1, got {door_hist:?}"
    );
    // Sign (S36 + S33), S35 Banner (action 6) & Skull (action 4), Item Frame (obj 71), PrimedTnt (obj 50) + Explosion
    assert_eq!(a.sign_editor_opens, 1, "expected S36 SignEditorOpen");
    assert!(
        !a.sign_updates.is_empty(),
        "expected S33 UpdateSign from Sign placement / C12"
    );
    assert!(
        a.sign_updates.last().is_some_and(|u| {
            u.lines_json[0].contains("VALKYRIA") && u.lines_json[3].contains("1.8.9")
        }),
        "expected edited sign lines in last S33 UpdateSign: {:?}",
        a.sign_updates
    );
    let s35_actions: BTreeSet<u8> = a
        .block_entity_data_events
        .iter()
        .map(|e| e.action)
        .collect();
    assert!(
        s35_actions.contains(&6) && s35_actions.contains(&4),
        "expected S35 Banner (6) and Skull (4) actions, got {s35_actions:?}"
    );
    assert!(a.spawned_object_types.contains(&71), "expected Item Frame (71) spawn");
    assert!(a.spawned_object_types.contains(&50), "expected PrimedTnt (50) spawn");
    assert_eq!(a.explosions, 1, "expected TNT S27 Explosion");

    let diff = compare_lockstep_summaries(a, b);
    assert!(
        diff.is_clean(),
        "redstone-world determinism diff: {:?}",
        diff.mismatches
    );
}

fn encode_test_join_game(entity_id: i32) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&entity_id.to_be_bytes());
    buf.push(1); // gamemode Creative
    buf.push(0); // Overworld
    buf.push(0); // Peaceful
    buf.push(20); // max_players
    write_string(&mut buf, "default").unwrap();
    buf.push(0); // reduced_debug_info
    buf
}

fn encode_test_pos_look(x: f64, y: f64, z: f64, yaw: f32, pitch: f32, flags: u8) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&x.to_be_bytes());
    buf.extend_from_slice(&y.to_be_bytes());
    buf.extend_from_slice(&z.to_be_bytes());
    buf.extend_from_slice(&yaw.to_be_bytes());
    buf.extend_from_slice(&pitch.to_be_bytes());
    buf.push(flags);
    buf
}

fn encode_test_spawn_mob(entity_id: i32, mob_type: u8, x: f64, y: f64, z: f64) -> Vec<u8> {
    let mut buf = Vec::new();
    write_varint(&mut buf, entity_id).unwrap();
    buf.push(mob_type);
    buf.extend_from_slice(&((x * 32.0).floor() as i32).to_be_bytes());
    buf.extend_from_slice(&((y * 32.0).floor() as i32).to_be_bytes());
    buf.extend_from_slice(&((z * 32.0).floor() as i32).to_be_bytes());
    buf.extend_from_slice(&[0u8; 3]); // yaw, pitch, head_pitch
    buf.extend_from_slice(&[0u8; 6]); // vx, vy, vz
    buf.push(0x7F); // empty entity metadata terminator
    buf
}

fn encode_test_spawn_object(entity_id: i32, obj_type: u8, x: f64, y: f64, z: f64) -> Vec<u8> {
    let mut buf = Vec::new();
    write_varint(&mut buf, entity_id).unwrap();
    buf.push(obj_type);
    buf.extend_from_slice(&((x * 32.0).floor() as i32).to_be_bytes());
    buf.extend_from_slice(&((y * 32.0).floor() as i32).to_be_bytes());
    buf.extend_from_slice(&((z * 32.0).floor() as i32).to_be_bytes());
    buf.extend_from_slice(&[0u8; 2]); // pitch, yaw
    buf.extend_from_slice(&0i32.to_be_bytes()); // data == 0 (no velocity)
    buf
}

fn encode_test_entity_status(entity_id: i32, status: i8) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&entity_id.to_be_bytes());
    buf.push(status as u8);
    buf
}

fn encode_test_entity_attach(entity_id: i32, vehicle_id: i32, leash: bool) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&entity_id.to_be_bytes());
    buf.extend_from_slice(&vehicle_id.to_be_bytes());
    buf.push(u8::from(leash));
    buf
}

#[test]
fn comparator_filters_ambient_blocks_symmetrically_for_both_servers() {
    let mut ref_sum = ServerLockstepSummary {
        label: "ref".to_owned(),
        join_game_received: true,
        join_game_gamemode: Some(1),
        join_game_difficulty: Some(0),
        ..Default::default()
    };
    ref_sum.scripted_rel_blocks.insert("0,0,0".to_owned());
    ref_sum.scripted_rel_blocks.insert("1,0,0".to_owned());
    ref_sum
        .relative_block_history
        .insert("0,0,0".to_owned(), vec![16, 0]);
    ref_sum
        .relative_block_history
        .insert("1,0,0".to_owned(), vec![320, 0, 16]);
    let mut candidate_sum = ref_sum.clone();
    candidate_sum.label = "candidate".to_owned();

    // Add 7 ambient out-of-scope block updates to BOTH reference AND candidate
    for i in 0..7 {
        ref_sum
            .relative_block_history
            .insert(format!("-10,-5,{}", -18 - i), vec![128, 144]);
        candidate_sum
            .relative_block_history
            .insert(format!("-76,1,{}", -44 - i), vec![48]);
    }

    let clean = compare_lockstep_summaries(ref_sum.clone(), candidate_sum.clone());
    assert!(clean.is_clean(), "ambient updates must not fail: {:?}", clean.mismatches);
    assert!(
        clean
            .notes
            .iter()
            .any(|n| n.contains("extra reference world block update")),
        "expected ambient ref note: {:?}",
        clean.notes
    );
    assert!(
        clean
            .notes
            .iter()
            .any(|n| n.contains("ambient reference world-settling block updates omitted")),
        "expected truncated ref note: {:?}",
        clean.notes
    );
    assert!(
        clean
            .notes
            .iter()
            .any(|n| n.contains("extra candidate world block update")),
        "expected ambient candidate note: {:?}",
        clean.notes
    );
    assert!(
        clean
            .notes
            .iter()
            .any(|n| n.contains("ambient candidate world-settling block updates omitted")),
        "expected truncated candidate note: {:?}",
        clean.notes
    );

    // Diverging a scripted coordinate must still strictly fail
    candidate_sum
        .relative_block_history
        .insert("1,0,0".to_owned(), vec![320, 0]);
    let bad = compare_lockstep_summaries(ref_sum, candidate_sum);
    assert!(!bad.is_clean());
    assert!(
        bad.mismatches.iter().any(|m| m.contains("rel_block@\"1,0,0\"")),
        "expected scripted block mismatch: {:?}",
        bad.mismatches
    );
}

#[test]
fn scoped_entity_status_excludes_ambient_mobs_and_keeps_player_and_scenario_entities() {
    let mut s = ServerLockstepSummary {
        label: "ref".to_owned(),
        ..Default::default()
    };
    s.record_packet(0x01, &encode_test_join_game(10));
    s.record_packet(0x08, &encode_test_pos_look(0.5, 64.0, 0.5, 0.0, 0.0, 0));

    // Pre-scenario ambient mobs (before scenario_actions_started) must be excluded
    s.record_packet(0x0F, &encode_test_spawn_mob(20, 91, 2.0, 64.0, 2.0));
    s.record_packet(0x0F, &encode_test_spawn_mob(21, 94, 30.0, 60.0, -30.0));

    s.scenario_actions_started = true;
    // Scenario-spawned Zombie near spawn (included) + distant Skeleton (excluded) + Minecart near spawn (included)
    s.record_packet(0x0F, &encode_test_spawn_mob(30, 54, 1.0, 64.0, 1.0));
    s.record_packet(0x0F, &encode_test_spawn_mob(31, 51, 30.0, 64.0, 30.0));
    s.record_packet(0x0E, &encode_test_spawn_object(32, 10, 0.5, 64.0, 2.5));

    assert!(s.decode_errors.is_empty(), "decode errors: {:?}", s.decode_errors);
    assert!(s.scenario_entity_ids.contains(&30));
    assert!(s.scenario_entity_ids.contains(&32));
    assert!(!s.scenario_entity_ids.contains(&20));
    assert!(!s.scenario_entity_ids.contains(&21));
    assert!(!s.scenario_entity_ids.contains(&31));

    // Scoped S19 events (player eat finish=9, scenario Zombie hurt=2 & death=3)
    s.record_packet(0x1A, &encode_test_entity_status(10, 9));
    s.record_packet(0x1A, &encode_test_entity_status(30, 2));
    s.record_packet(0x1A, &encode_test_entity_status(30, 3));
    // Ambient S19 events (sheep graze=10, squid=19, distant cave mob hurt=2 & death=3)
    s.record_packet(0x1A, &encode_test_entity_status(20, 10));
    s.record_packet(0x1A, &encode_test_entity_status(21, 19));
    s.record_packet(0x1A, &encode_test_entity_status(31, 2));
    s.record_packet(0x1A, &encode_test_entity_status(31, 3));

    assert_eq!(s.entity_status_opcodes, BTreeMap::from([(2, 1), (3, 1), (9, 1)]));
    assert_eq!(
        s.ambient_entity_status_opcodes,
        BTreeMap::from([(2, 1), (3, 1), (10, 1), (19, 1)])
    );

    let mut other = s.clone();
    other.label = "candidate".to_owned();
    other.ambient_entity_status_opcodes = BTreeMap::from([(10, 4)]);
    let report = compare_lockstep_summaries(s, other);
    assert!(
        report.is_clean(),
        "different ambient S19 opcodes must not fail: {:?}",
        report.mismatches
    );
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("ambient entity_status_opcodes (S19) excluded from diff")),
        "expected ambient S19 note: {:?}",
        report.notes
    );
}

#[test]
fn comparator_anvil_prop0_live_max_is_note_and_final_mismatch_fails() {
    let mut ref_sum = ServerLockstepSummary {
        label: "ref".to_owned(),
        join_game_received: true,
        ..Default::default()
    };
    ref_sum.open_windows.push(OpenWindowEvent {
        window_id: 5,
        window_type: "minecraft:anvil".to_owned(),
        slot_count: 0,
        entity_id_present: false,
    });
    ref_sum.window_properties.push(WindowPropertyEvent {
        window_id: 5,
        property: 0,
        value: 0,
    });

    let mut candidate_sum = ref_sum.clone();
    candidate_sum.label = "candidate".to_owned();
    candidate_sum.window_properties.push(WindowPropertyEvent {
        window_id: 5,
        property: 0,
        value: 1,
    });
    candidate_sum.window_properties.push(WindowPropertyEvent {
        window_id: 5,
        property: 0,
        value: 0,
    });

    let clean = compare_lockstep_summaries(ref_sum.clone(), candidate_sum.clone());
    assert!(clean.is_clean(), "expected clean anvil S31 diff: {:?}", clean.mismatches);
    assert!(
        clean
            .notes
            .iter()
            .any(|n| n.contains("anvil wid=5 prop=0 live max differs")),
        "expected anvil live max note: {:?}",
        clean.notes
    );

    candidate_sum.window_properties.push(WindowPropertyEvent {
        window_id: 5,
        property: 0,
        value: 2,
    });
    let bad = compare_lockstep_summaries(ref_sum, candidate_sum);
    assert!(!bad.is_clean());
    assert!(
        bad.mismatches
            .iter()
            .any(|m| m.contains("anvil wid=5 prop=0 final value")),
        "expected anvil final value mismatch: {:?}",
        bad.mismatches
    );
}

#[test]
fn attach_pos_sync_does_not_count_as_rubberband() {
    let mut s = ServerLockstepSummary::default();
    s.record_packet(0x01, &encode_test_join_game(7));
    // Initial spawn S08
    s.record_packet(0x08, &encode_test_pos_look(0.5, 64.0, 0.5, 0.0, 0.0, 0));
    assert_eq!(s.rubberband_count, 0);
    assert_eq!(s.attach_pos_sync_count, 0);

    // Player mount S1B (leash=false) followed by mandatory vanilla S08 -> attach sync, NOT rubberband
    s.record_packet(0x1B, &encode_test_entity_attach(7, 100, false));
    s.record_packet(0x08, &encode_test_pos_look(2.5, 64.0, 0.5, 0.0, 0.0, 0));
    assert_eq!(s.attach_pos_sync_count, 1);
    assert_eq!(s.rubberband_count, 0);
    assert!(s.pending_s08_confirm.is_some());

    // Vanilla dismount triple: `EntityLivingBase.dismountEntity` S08 -> `S1B(player, -1)` -> `EntityPlayerMP.mountEntity` S08
    s.record_packet(0x08, &encode_test_pos_look(2.5, 65.6, 0.5, 0.0, 0.0, 0));
    s.record_packet(0x1B, &encode_test_entity_attach(7, -1, false));
    s.record_packet(0x08, &encode_test_pos_look(2.5, 65.6, 0.5, 0.0, 0.0, 0));
    assert_eq!(s.attach_pos_sync_count, 3);
    assert_eq!(s.rubberband_count, 0);

    // Unprompted S08 while dismounted -> genuine movement rubberband
    s.record_packet(0x08, &encode_test_pos_look(2.5, 64.0, 0.5, 0.0, 0.0, 0));
    assert_eq!(s.attach_pos_sync_count, 3);
    assert_eq!(s.rubberband_count, 1);

    // Mounted S08 NOT immediately followed by dismount S1B -> stays counted as genuine rubberband
    s.record_packet(0x1B, &encode_test_entity_attach(7, 100, false));
    s.record_packet(0x08, &encode_test_pos_look(2.5, 64.0, 0.5, 0.0, 0.0, 0));
    assert_eq!(s.attach_pos_sync_count, 4);
    assert_eq!(s.rubberband_count, 1);
    s.record_packet(0x08, &encode_test_pos_look(2.5, 64.0, 0.5, 0.0, 0.0, 0));
    s.record_packet(0x1A, &encode_test_entity_status(7, 2)); // intervening packet clears dismount candidate
    s.record_packet(0x1B, &encode_test_entity_attach(7, -1, false));
    s.record_packet(0x08, &encode_test_pos_look(2.5, 65.6, 0.5, 0.0, 0.0, 0));
    assert_eq!(s.attach_pos_sync_count, 5);
    assert_eq!(s.rubberband_count, 2);

    // Leash S1B (leash=true) does NOT suppress rubberband counting
    s.record_packet(0x1B, &encode_test_entity_attach(7, 100, true));
    s.record_packet(0x08, &encode_test_pos_look(2.5, 64.0, 0.5, 0.0, 0.0, 0));
    assert_eq!(s.rubberband_count, 3);
    assert!(s.decode_errors.is_empty(), "decode errors: {:?}", s.decode_errors);
}

#[test]
fn register_scripted_blocks_distinguishes_placing_vs_interacting() {
    let actions = vec![
        LockstepAction::PlaceBlockRelative {
            dx: 0,
            dy: -1,
            dz: 0,
            face: 1,
            held_item: Some(ItemStack::new(1, 8, 0)), // Stone block -> target (0,0,0) only
        },
        LockstepAction::PlaceBlockRelative {
            dx: -2,
            dy: -1,
            dz: 0,
            face: 1,
            held_item: Some(ItemStack::new(323, 1, 0)), // Sign item -> target (-2,0,0) only
        },
        LockstepAction::PlaceBlockRelative {
            dx: 1,
            dy: 0,
            dz: 0,
            face: 1,
            held_item: Some(ItemStack::new(264, 1, 0)), // Non-placeable Diamond -> clicked (1,0,0) only
        },
        LockstepAction::PlaceBlockRelative {
            dx: 2,
            dy: 0,
            dz: 0,
            face: 1,
            held_item: None, // Empty hand -> clicked (2,0,0) only
        },
    ];
    let mut s = ServerLockstepSummary::default();
    register_scripted_blocks(&mut s, &actions);
    assert_eq!(
        s.scripted_rel_blocks,
        BTreeSet::from([
            "0,0,0".to_owned(),
            "-2,0,0".to_owned(),
            "1,0,0".to_owned(),
            "2,0,0".to_owned(),
        ])
    );
}

#[test]
fn dual_server_direct_harness_deep_mechanics_scenario() {
    let cfg = IntegratedServerConfig {
        seed: 189,
        gamemode: 1,
        difficulty: 0,
        ..IntegratedServerConfig::default()
    };
    let actions = deep_mechanics_lockstep_actions();
    let a = run_on_direct_harness_with_config(cfg.clone(), "DeepA", &actions);
    let b = run_on_direct_harness_with_config(cfg, "DeepB", &actions);

    assert!(a.decode_errors.is_empty(), "decode errors: {:?}", a.decode_errors);
    assert_eq!(a.disconnect_reason, None, "must not disconnect");
    assert_eq!(a.rubberband_count, 0, "unexpected movement rubberband");

    // 1. Scoreboards (S3B, S3C, S3D, S3E) + duplicate objective add rejected cleanly
    assert_eq!(
        a.scoreboard_objectives.len(),
        1,
        "expected exactly 1 S3B objective create (duplicate rejected): {:?}",
        a.scoreboard_objectives
    );
    assert_eq!(
        a.scoreboard_objectives[0],
        ScoreboardObjectiveEvent {
            name: "pts".to_owned(),
            mode: 0,
            value: Some("Points".to_owned()),
            render_type: Some("integer".to_owned()),
        }
    );
    assert_eq!(
        a.scoreboard_displays,
        vec![ScoreboardDisplayEvent {
            position: 1,
            score_name: "pts".to_owned(),
        }]
    );
    assert_eq!(
        a.scoreboard_scores,
        vec![ScoreboardScoreEvent {
            item_name: "<SELF>".to_owned(),
            action: 0,
            objective_name: "pts".to_owned(),
            value: 42,
        }]
    );
    assert_eq!(
        a.scoreboard_teams.len(),
        4,
        "expected team create (0), color prefix update (2), color suffix update (2), and player join (3): {:?}",
        a.scoreboard_teams
    );
    assert_eq!(a.scoreboard_teams[0].mode, 0);
    assert_eq!(a.scoreboard_teams[1].mode, 2);
    assert_eq!(a.scoreboard_teams[1].color, 12);
    assert_eq!(a.scoreboard_teams[1].prefix.as_deref(), Some("§c"));
    assert_eq!(a.scoreboard_teams[1].suffix.as_deref(), Some(""));
    assert_eq!(a.scoreboard_teams[2].mode, 2);
    assert_eq!(a.scoreboard_teams[2].color, 12);
    assert_eq!(a.scoreboard_teams[2].prefix.as_deref(), Some("§c"));
    assert_eq!(a.scoreboard_teams[2].suffix.as_deref(), Some("§r"));
    assert_eq!(a.scoreboard_teams[3].mode, 3);
    assert_eq!(a.scoreboard_teams[3].players, vec!["<SELF>".to_owned()]);

    // 2. World Border (S44): Initialize -> SetCenter -> LerpSize(200, 10000ms) -> SetSize(60000000)
    assert!(
        a.world_border_events
            .iter()
            .any(|e| matches!(e, WorldBorderEventSummary::SetCenter { x, z } if (*x - 0.5).abs() < 1e-9 && (*z - 0.5).abs() < 1e-9)),
        "expected S44 SetCenter(0.5, 0.5): {:?}",
        a.world_border_events
    );
    assert!(
        a.world_border_events.iter().any(|e| matches!(
            e,
            WorldBorderEventSummary::LerpSize {
                new_diameter,
                speed: 10_000,
                ..
            } if (*new_diameter - 200.0).abs() < 1e-9
        )),
        "expected S44 LerpSize(->200, 10000ms): {:?}",
        a.world_border_events
    );
    assert!(
        a.world_border_events.iter().any(|e| matches!(
            e,
            WorldBorderEventSummary::SetSize { diameter } if (*diameter - 60_000_000.0).abs() < 1e-9
        )),
        "expected S44 SetSize(60000000): {:?}",
        a.world_border_events
    );

    // 3. Potions (S1D, S1E) + S20 generic.movementSpeed updates
    assert!(
        a.player_effects_added
            .iter()
            .any(|e| e.effect_id == 1 && e.amplifier == 1 && e.duration == 100),
        "expected Speed II S1D (id=1, amp=1, dur=100): {:?}",
        a.player_effects_added
    );
    assert!(
        a.player_effects_removed.contains(&1),
        "expected Speed S1E removal: {:?}",
        a.player_effects_removed
    );
    assert!(
        a.player_movement_speed_updates.len() >= 2,
        "expected S20 movementSpeed updates on Speed apply & clear: {:?}",
        a.player_movement_speed_updates
    );
    assert!(
        a.player_movement_speed_updates
            .iter()
            .any(|u| u.modifiers.iter().any(|m| m.operation == 2 && (m.amount - 0.4).abs() < 1e-6)),
        "expected Speed II (+40% op=2) modifier in S20: {:?}",
        a.player_movement_speed_updates
    );
    assert!(
        a.player_movement_speed_updates
            .last()
            .is_some_and(|u| u.modifiers.is_empty()),
        "expected cleared S20 movementSpeed modifiers after /effect clear: {:?}",
        a.player_movement_speed_updates
    );

    // 4a. Piston vs Anvil (145): Anvil stays unmoved at (4,0,0), Piston (3,0,0) never extends
    let anvil_hist = a
        .relative_block_history
        .get("4,0,0")
        .expect("expected Anvil history at 4,0,0");
    assert_eq!(
        anvil_hist.last().map(|&st| st >> 4),
        Some(145),
        "Anvil must remain unmoved at 4,0,0: {anvil_hist:?}"
    );
    let anvil_piston_hist = a
        .relative_block_history
        .get("3,0,0")
        .expect("expected Anvil-side Piston history at 3,0,0");
    assert!(
        anvil_piston_hist.iter().all(|&st| (st >> 4) != 33 || (st & 8) == 0),
        "Piston facing Anvil must NOT extend: {anvil_piston_hist:?}"
    );
    assert_eq!(
        a.relative_block_history.get("5,0,0").and_then(|h| h.last().copied()),
        Some(0),
        "cell behind Anvil must stay Air"
    );

    // 4b. Piston vs Carpet (171:14): Carpet pushed intact to (-5,0,0), NOT destroyed
    let carpet_dest_hist = a
        .relative_block_history
        .get("-5,0,0")
        .expect("expected Carpet destination history at -5,0,0");
    assert_eq!(
        carpet_dest_hist.last().copied(),
        Some((171 << 4) | 14),
        "Red Carpet (171:14) must be pushed intact to -5,0,0: {carpet_dest_hist:?}"
    );

    // 5. Dry Sponge (19:0) -> Wet Sponge (19:1) and adjacent Water -> Air (0)
    let sponge_hist = a
        .relative_block_history
        .get("0,0,2")
        .expect("expected Sponge history at 0,0,2");
    assert_eq!(
        sponge_hist.last().copied(),
        Some((19 << 4) | 1),
        "Dry Sponge must convert to Wet Sponge (19:1): {sponge_hist:?}"
    );
    let water_hist = a
        .relative_block_history
        .get("0,0,3")
        .expect("expected Sponge-adjacent Water history at 0,0,3");
    assert_eq!(
        water_hist.last().copied(),
        Some(0),
        "Water next to Dry Sponge must become Air (0): {water_hist:?}"
    );

    // 6. Dispenser Water Bucket washes Torch (50) into Water (8/9) at (0,0,-4)
    let washed_torch_hist = a
        .relative_block_history
        .get("0,0,-4")
        .expect("expected Dispenser Torch->Water history at 0,0,-4");
    assert!(
        washed_torch_hist.iter().any(|&st| (st >> 4) == 50),
        "expected Torch (50) at 0,0,-4 before bucket dispense: {washed_torch_hist:?}"
    );
    assert!(
        matches!(washed_torch_hist.last().map(|&st| st >> 4), Some(8 | 9)),
        "expected Water (8/9) at 0,0,-4 after Water Bucket dispense: {washed_torch_hist:?}"
    );

    // 7. Falling Sand (12) onto Torch (50) at (2,0,2): Sand leaves (2,2,2), spawns FallingSand (70), pops into item, Torch intact
    let sand_src_hist = a
        .relative_block_history
        .get("2,2,2")
        .expect("expected Sand source history at 2,2,2");
    assert!(
        sand_src_hist.iter().any(|&st| (st >> 4) == 12),
        "expected Sand (12) placed at 2,2,2: {sand_src_hist:?}"
    );
    assert_eq!(
        sand_src_hist.last().copied(),
        Some(0),
        "Sand at 2,2,2 must fall leaving Air (0): {sand_src_hist:?}"
    );
    let sand_torch_hist = a
        .relative_block_history
        .get("2,0,2")
        .expect("expected Torch history at 2,0,2");
    assert_eq!(
        sand_torch_hist.last().map(|&st| st >> 4),
        Some(50),
        "Torch at 2,0,2 must remain intact after Sand pops on it: {sand_torch_hist:?}"
    );
    assert!(
        a.scenario_object_types.contains(&70),
        "expected FallingSand (obj_type=70) spawn: {:?}",
        a.scenario_object_types
    );
    assert!(
        a.scenario_object_types.contains(&2),
        "expected dropped EntityItem (obj_type=2) spawn: {:?}",
        a.scenario_object_types
    );

    let diff = compare_lockstep_summaries(a, b);
    assert!(
        diff.is_clean(),
        "deep-mechanics determinism diff: {:?}",
        diff.mismatches
    );
}

#[test]
fn comparator_strictly_diffs_scoreboards_worldborder_effects_and_speed_properties() {
    let mut base = ServerLockstepSummary {
        label: "ref".to_owned(),
        join_game_received: true,
        ..Default::default()
    };
    base.scoreboard_objectives.push(ScoreboardObjectiveEvent {
        name: "pts".to_owned(),
        mode: 0,
        value: Some("Points".to_owned()),
        render_type: Some("integer".to_owned()),
    });
    base.scoreboard_scores.push(ScoreboardScoreEvent {
        item_name: "<SELF>".to_owned(),
        action: 0,
        objective_name: "pts".to_owned(),
        value: 42,
    });
    base.scoreboard_displays.push(ScoreboardDisplayEvent {
        position: 1,
        score_name: "pts".to_owned(),
    });
    base.scoreboard_teams.push(ScoreboardTeamEvent {
        name: "red".to_owned(),
        mode: 3,
        display_name: None,
        prefix: None,
        suffix: None,
        friendly_flags: 0,
        name_tag_visibility: None,
        color: -1,
        players: vec!["<SELF>".to_owned()],
    });
    base.world_border_events
        .push(WorldBorderEventSummary::SetCenter { x: 0.5, z: 0.5 });
    base.player_effects_added.push(EntityEffectEvent {
        effect_id: 1,
        amplifier: 1,
        duration: 100,
        hide_particles: false,
    });
    base.player_effects_removed.push(1);
    base.player_movement_speed_updates
        .push(MovementSpeedPropertyEvent {
            base_value: 0.1,
            modifiers: vec![AttributeModifierSummary {
                uuid: "91aeaa56-376b-4498-935b-2f7f68070635".to_owned(),
                amount: 0.4,
                operation: 2,
            }],
        });
    base.scenario_object_types.insert(70);

    let clean = compare_lockstep_summaries(base.clone(), base.clone());
    assert!(clean.is_clean(), "unexpected mismatches: {:?}", clean.mismatches);

    let mut bad = base.clone();
    bad.label = "candidate".to_owned();
    bad.disconnect_reason = Some("kicked".to_owned());
    bad.scoreboard_objectives.push(base.scoreboard_objectives[0].clone()); // duplicate S3B
    bad.scoreboard_scores[0].value = 41;
    bad.scoreboard_displays[0].position = 0;
    bad.scoreboard_teams[0].players = vec!["@p".to_owned()];
    bad.world_border_events[0] = WorldBorderEventSummary::SetCenter { x: 0.0, z: 0.0 };
    bad.player_effects_added[0].amplifier = 0;
    bad.player_effects_removed.clear();
    bad.player_movement_speed_updates[0].modifiers.clear();
    bad.scenario_object_types.clear();

    let report = compare_lockstep_summaries(base, bad);
    assert!(!report.is_clean());
    for expected in [
        "disconnect_reason (S40)",
        "scoreboard_objectives (S3B)",
        "scoreboard_scores (S3C)",
        "scoreboard_displays (S3D)",
        "scoreboard_teams (S3E)",
        "world_border_events (S44)",
        "player_effects_added (S1D)",
        "player_effects_removed (S1E)",
        "player_movement_speed_updates (S20)",
        "scenario_object_types (S0E)",
    ] {
        assert!(
            report.mismatches.iter().any(|m| m.contains(expected)),
            "missing expected strict mismatch '{expected}': {:?}",
            report.mismatches
        );
    }
}
