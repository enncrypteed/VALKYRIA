//! End-to-end save/reopen cases. All files belong to isolated test worlds.
use super::*;
use crate::{OpenContainer, OpenContainerKind, recover_window_on_exit, save_world_state};
use valkyria_nbt::ItemStack;

struct Trial(PathBuf);

impl Trial {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "valk-lifecycle-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn open(&self) -> (DirectServerHarness, u64) {
        let mut s = DirectServerHarness::with_provider(
            IntegratedServerConfig {
                seed: 55,
                superflat: true,
                view_distance: 3,
                gamemode: 0,
                ..Default::default()
            },
            Arc::new(SuperflatChunkProvider),
            Some(self.0.clone()),
        );
        let p = s.add_player("Probe");
        s.send_chat(p, "/gamerule doMobSpawning false").unwrap();
        (s, p)
    }
}

impl Drop for Trial {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn exit_recovers_inputs_but_never_crafting_or_anvil_previews() {
    let dir = Trial::new();
    let (mut s, p) = dir.open();
    let player = s.players.get_mut(&p).unwrap();
    player.cursor = Some(ItemStack::new(264, 5, 0));
    player.inventory[0] = Some(ItemStack::new(57, 1, 0));
    player.inventory[1] = Some(ItemStack::new(264, 2, 0));
    player.open_window = Some(OpenContainer {
        dimension: 0,
        window_id: 1,
        upper_len: 3,
        kind: OpenContainerKind::Anvil {
            pos: BlockPos::new(2, 4, 0),
            slots: vec![
                Some(ItemStack::new(276, 1, 19)),
                Some(ItemStack::new(264, 1, 0)),
                Some(ItemStack::new(276, 1, 0)),
            ],
            level_cost: 1,
            rename_text: String::new(),
        },
    });
    s.remove_player(p);
    drop(s);
    let (s, p) = dir.open();
    let mut items: Vec<_> = s.players[&p]
        .inventory
        .iter()
        .flatten()
        .map(|i| (i.item_id, i.count, i.damage))
        .collect();
    items.sort_unstable();
    assert_eq!(items, [(264, 8, 0), (276, 1, 19)]);
    assert!(s.world.dropped_items.is_empty());
}

#[test]
fn full_inventory_merges_only_available_space_and_drops_the_remainder_once() {
    let dir = Trial::new();
    let (mut s, p) = dir.open();
    let player = s.players.get_mut(&p).unwrap();
    player.inventory[9..45].fill(Some(ItemStack::new(4, 64, 0)));
    player.inventory[36] = Some(ItemStack::new(264, 62, 0));
    player.cursor = Some(ItemStack::new(264, 5, 0));
    // Exercise shutdown settlement followed by normal disconnect cleanup.
    recover_window_on_exit(p, &mut s.world, &mut s.players);
    s.remove_player(p);
    drop(s);
    let (s, p) = dir.open();
    assert_eq!(
        s.players[&p].inventory[36],
        Some(ItemStack::new(264, 64, 0))
    );
    assert_eq!(s.world.dropped_items.len(), 1);
    assert_eq!(s.world.dropped_items[0].stack, ItemStack::new(264, 3, 0));
}

#[test]
fn moving_and_removing_the_last_animal_clears_the_previous_region_record() {
    let dir = Trial::new();
    let (mut s, p) = dir.open();
    s.send_chat(p, "/summon Cow 16.5 4 24.5 {NoAI:1b}").unwrap();
    s.remove_player(p);
    drop(s);
    let (mut s, p) = dir.open();
    assert_eq!(s.world.mobs.len(), 1);
    s.world.mobs[0].x = -17.5;
    s.remove_player(p);
    drop(s);
    let (mut s, p) = dir.open();
    assert_eq!(s.world.mobs.len(), 1);
    assert_eq!(s.world.mobs[0].x, -17.5);
    s.send_chat(p, "/gamerule doMobLoot false").unwrap();
    s.send_chat(p, "/kill @e[type=Cow]").unwrap();
    s.step_ticks(25);
    assert!(s.world.mobs.is_empty());
    s.remove_player(p);
    drop(s);
    let (s, _) = dir.open();
    assert!(s.world.mobs.is_empty());
}

#[test]
fn eviction_commits_empty_entities_even_without_block_edits() {
    let dir = Trial::new();
    let (mut s, p) = dir.open();
    let pos = BlockPos::new(200, 4, 3);
    s.block_at(pos);
    s.send_chat(p, "/summon XPOrb 200 4 3 {Value:3s}").unwrap();
    assert_eq!(s.world.xp_orbs.len(), 1);
    save_world_state(&mut s.world, &s.players, None);
    assert!(s.world.saved_entity_chunks.contains(&(0, 12, 0)));
    s.world.xp_orbs.clear();
    s.world.unload_distant_chunks(&HashMap::new());
    assert!(!s.world.chunks.contains_key(&(12, 0)));
    s.remove_player(p);
    drop(s);
    let (mut s, _) = dir.open();
    s.block_at(pos);
    assert!(s.world.xp_orbs.is_empty());
}

#[test]
fn airborne_mob_continues_the_same_trajectory_after_reloading() {
    let dir = Trial::new();
    let (mut s, p) = dir.open();
    s.send_chat(p, "/summon Cow 3 48 5 {NoAI:1b}").unwrap();
    s.step_ticks(15);
    let cow = &mut s.world.mobs[0];
    assert!(!cow.on_ground && cow.vy < -1.);
    cow.vx = 0.125;
    cow.vz = -0.25;
    let state = |m: &crate::ServerMob| (m.x, m.y, m.z, m.vx, m.vy, m.vz, m.on_ground);
    let saved = state(cow);
    save_world_state(&mut s.world, &s.players, None);
    s.step_ticks(3);
    let expected = state(&s.world.mobs[0]);
    drop(s);
    let (mut s, _) = dir.open();
    assert_eq!(state(&s.world.mobs[0]), saved);
    s.step_ticks(3);
    assert_eq!(state(&s.world.mobs[0]), expected);
}

#[test]
fn repeated_saves_during_death_finish_once_with_one_saddle() {
    let dir = Trial::new();
    let (mut s, p) = dir.open();
    s.send_chat(p, "/summon Pig 2 4 1 {Saddle:1b,Health:1f}")
        .unwrap();
    let id = s.world.mobs[0].entity_id;
    s.inject_client_packet(
        p,
        &ClientPacket::UseEntity {
            target_id: id,
            action: 1,
        },
    )
    .unwrap();
    s.send_chat(p, "/tp 8 4 8").unwrap();
    s.step_ticks(5);
    for expected in [6, 11, 16] {
        s.remove_player(p);
        drop(s);
        let (next, conn) = dir.open();
        s = next;
        assert_eq!(conn, p);
        assert_eq!(s.world.mob_extra[&id].death_ticks, expected);
        assert_eq!(s.world.mobs[0].hp, 0.);
        assert!(!s.drain_s2c_decoded(p).iter().any(|pkt| matches!(
            pkt, ServerPacket::SpawnMob {entity_id,..} if *entity_id == id
        )));
        s.step_ticks(5);
    }
    assert!(s.world.mobs.is_empty());
    let saddles = |server: &DirectServerHarness| {
        server
            .world
            .dropped_items
            .iter()
            .filter(|it| it.stack.item_id == 329)
            .count()
    };
    assert_eq!(saddles(&s), 1);
    s.remove_player(p);
    drop(s);
    let (mut s, _) = dir.open();
    s.step_ticks(25);
    assert!(s.world.mobs.is_empty());
    assert_eq!(saddles(&s), 1);
}

#[test]
fn autosave_keeps_real_inputs_once_without_changing_the_live_window() {
    let dir = Trial::new();
    let (mut s, p) = dir.open();
    let mut tag = valkyria_nbt::NbtCompound::new();
    tag.set_int("RepairCost", 7);
    let sword = ItemStack::with_nbt(276, 1, 21, tag);
    let player = s.players.get_mut(&p).unwrap();
    player.cursor = Some(sword.clone());
    player.inventory[0] = Some(ItemStack::new(57, 1, 0));
    player.inventory[1] = Some(ItemStack::new(264, 2, 0));
    player.open_window = Some(OpenContainer {
        dimension: 0,
        window_id: 1,
        upper_len: 3,
        kind: OpenContainerKind::Anvil {
            pos: BlockPos::new(2, 4, 0),
            slots: vec![
                Some(ItemStack::new(264, 5, 0)),
                None,
                Some(ItemStack::new(57, 1, 0)),
            ],
            level_cost: 1,
            rename_text: String::new(),
        },
    });
    for _ in 0..2 {
        save_world_state(&mut s.world, &s.players, None);
        let player = &s.players[&p];
        assert_eq!(player.cursor.as_ref(), Some(&sword));
        assert_eq!(crate::temporary_items(player).count(), 3);
        assert!(player.inventory[9..].iter().all(Option::is_none));
        assert!(s.world.dropped_items.is_empty());
    }
    drop(s); // Simulate recovery without running disconnect cleanup.
    for _ in 0..2 {
        let (mut s, p) = dir.open();
        let recovered: Vec<_> = s.players[&p].inventory.iter().flatten().cloned().collect();
        assert_eq!(recovered, [sword.clone(), ItemStack::new(264, 7, 0)]);
        assert!(s.world.dropped_items.is_empty());
        s.remove_player(p);
    }
}

#[test]
fn autosave_overflow_is_owned_and_dropped_only_once() {
    let dir = Trial::new();
    let (mut s, p) = dir.open();
    let player = s.players.get_mut(&p).unwrap();
    player.inventory[9..45].fill(Some(ItemStack::new(4, 64, 0)));
    player.inventory[36] = Some(ItemStack::new(264, 62, 0));
    player.cursor = Some(ItemStack::new(264, 5, 0));
    save_world_state(&mut s.world, &s.players, None);
    drop(s);
    // Exercise the level.dat fallback with a different player first.
    let config = IntegratedServerConfig {
        seed: 55,
        superflat: true,
        view_distance: 3,
        ..Default::default()
    };
    let mut other = DirectServerHarness::with_provider(
        config,
        Arc::new(SuperflatChunkProvider),
        Some(dir.0.clone()),
    );
    let q = other.add_player("Guest");
    assert!(other.world.dropped_items.is_empty());
    assert!(
        !other.players[&q]
            .inventory
            .iter()
            .flatten()
            .any(|i| i.item_id == 264 && i.count != 62)
    );
    drop(other);
    for _ in 0..2 {
        let (mut s, p) = dir.open();
        assert_eq!(
            s.players[&p].inventory[36],
            Some(ItemStack::new(264, 64, 0))
        );
        assert_eq!(s.world.dropped_items.len(), 1);
        assert_eq!(s.world.dropped_items[0].stack, ItemStack::new(264, 3, 0));
        s.remove_player(p);
    }
}

#[test]
fn live_window_changes_replace_the_saved_recovery_list() {
    let dir = Trial::new();
    let (mut s, p) = dir.open();
    s.players.get_mut(&p).unwrap().cursor = Some(ItemStack::new(264, 5, 0));
    save_world_state(&mut s.world, &s.players, None);
    s.inject_client_packet(
        p,
        &ClientPacket::ClickWindow {
            window_id: 0,
            slot: 9,
            button: 0,
            mode: 0,
            action_number: 1,
            clicked_item: None,
        },
    )
    .unwrap();
    assert!(s.players[&p].cursor.is_none());
    save_world_state(&mut s.world, &s.players, None);
    drop(s);
    let (s, p) = dir.open();
    assert_eq!(s.players[&p].inventory[9], Some(ItemStack::new(264, 5, 0)));
    assert_eq!(s.players[&p].inventory.iter().flatten().count(), 1);
    assert!(s.world.dropped_items.is_empty());
}

#[test]
fn peaceful_recovery_uses_age_since_join_even_after_reconnecting() {
    let dir = Trial::new();
    let (mut s, p) = dir.open();
    s.players.get_mut(&p).unwrap().ticks_played = 19;
    s.remove_player(p);
    drop(s);
    let (mut s, p) = dir.open();
    s.world.config.difficulty = 0;
    s.world.world_age = 19;
    let player = s.players.get_mut(&p).unwrap();
    assert_eq!(player.ticks_played, 19);
    player.food = 12;
    player.health = 10.;
    for tick in 1..=20 {
        s.step_tick();
        assert_eq!(
            s.player_vitals(p),
            Some((if tick == 20 { 11. } else { 10. }, 12 + tick / 10))
        );
    }
}

#[test]
fn chest_updates_follow_the_block_when_one_viewer_has_a_single_window() {
    let dir = Trial::new();
    let (mut s, a) = dir.open();
    let b = s.add_player("Second");
    let left = BlockPos::new(2, 4, 0);
    let right = BlockPos::new(3, 4, 0);
    s.set_block(right, 54 << 4);
    let open = |s: &mut DirectServerHarness, p| {
        s.inject_client_packet(
            p,
            &ClientPacket::PlayerBlockPlacementStack {
                pos: right,
                face: 1,
                held_item: None,
                cursor_x: 8,
                cursor_y: 16,
                cursor_z: 8,
            },
        )
        .unwrap();
        s.drain_s2c_decoded(p)
            .into_iter()
            .find_map(|pkt| match pkt {
                ServerPacket::OpenWindow {
                    window_id,
                    slot_count,
                    ..
                } => Some((window_id, slot_count)),
                _ => None,
            })
            .unwrap()
    };
    let (wa, na) = open(&mut s, a);
    s.set_block(left, 54 << 4);
    let (wb, nb) = open(&mut s, b);
    assert_eq!((na, nb), (27, 54));
    let put = |s: &mut DirectServerHarness, p, w, slot| {
        s.players.get_mut(&p).unwrap().cursor = Some(ItemStack::new(264, 5, 0));
        s.inject_client_packet(
            p,
            &ClientPacket::ClickWindow {
                window_id: w,
                slot,
                button: 0,
                action_number: slot + 1,
                mode: 0,
                clicked_item: None,
            },
        )
        .unwrap();
    };
    let changes = |s: &mut DirectServerHarness, p, w: u8| {
        s.drain_s2c_decoded(p)
            .into_iter()
            .filter_map(|pkt| match pkt {
                ServerPacket::SetSlot {
                    window_id, slot, ..
                } if window_id == w as i8 => Some(slot),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    put(&mut s, b, wb, 0);
    assert!(changes(&mut s, a, wa).is_empty());
    put(&mut s, b, wb, 27);
    assert_eq!(changes(&mut s, a, wa), [0]);
    s.drain_s2c_decoded(b);
    put(&mut s, a, wa, 2);
    assert_eq!(changes(&mut s, b, wb), [29]);
}

#[test]
fn portal_uses_body_overlap_once_per_tick_on_both_axes() {
    let dir = Trial::new();
    let (mut s, p) = dir.open();
    for y in 4..=6 {
        s.set_block(BlockPos::new(0, y, 0), (90 << 4) | 1);
    }
    for (x, z, expected) in [
        (0.5, 0.5, 1),
        (1.0, 0.5, 2),
        (1.1, 0.5, 3),
        (1.25, 0.5, 4),
        (0.5, -0.25, 5),
        (1.31, 0.5, 1),
        (0.5, -0.31, 0),
    ] {
        s.inject_client_packet(
            p,
            &ClientPacket::PlayerPosition {
                x,
                y: 4.,
                z,
                on_ground: true,
            },
        )
        .unwrap();
        s.step_tick();
        assert_eq!(
            s.world.player_extra[&p].in_portal_ticks, expected,
            "position {x}, {z}"
        );
    }
    // Still overlapping the block, Creative transfers on the movement packet.
    s.players.get_mut(&p).unwrap().gamemode = 1;
    s.inject_client_packet(
        p,
        &ClientPacket::PlayerPosition {
            x: 1.1,
            y: 4.,
            z: 0.5,
            on_ground: true,
        },
    )
    .unwrap();
    assert_eq!(s.players[&p].dimension, -1);
}
