//! Cross-packet invariants for the session dispatcher.
use super::*;
use valkyria_protocol::packets::{BlockChangeRecord, BulkChunkData};

#[test]
fn chunk_and_bulk_updates_sync_portals_and_tile_entities_together() {
    let (mut session, tx, _, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    let portal = BlockPos::new(-1, 68, -17);
    let chest = BlockPos::new(-16, 64, -32);
    let mut data = vec![0; 8192 + 2048 + 2048 + 256];
    let offset = 2 * ((4 << 8) | (15 << 4) | 15);
    data[offset..offset + 2].copy_from_slice(&(119u16 << 4).to_le_bytes());
    data[..2].copy_from_slice(&(54u16 << 4).to_le_bytes());
    tx.send(ServerPacket::ChunkData {
        chunk_x: -1, chunk_z: -2, ground_up: true, bitmask: 1 << 4, data: data.clone(),
    }).unwrap();
    session.pump_packets(&mut world);
    assert!(session.end_portals.contains(&portal));
    assert!(session.tile_entities.get(portal).is_none());
    assert!(session.tile_entities.get(chest).is_some());

    // A partial update to another section must preserve the original positions.
    tx.send(ServerPacket::ChunkData {
        chunk_x: -1, chunk_z: -2, ground_up: false, bitmask: 1, data: vec![0; 12288],
    }).unwrap();
    session.pump_packets(&mut world);
    assert!(session.end_portals.contains(&portal));
    assert!(session.tile_entities.get(chest).is_some());

    let version = session.end_portals_version;
    tx.send(ServerPacket::MapChunkBulk {
        has_sky: true,
        chunks: vec![
            BulkChunkData { chunk_x: -1, chunk_z: -2, bitmask: 0, data: vec![0; 256] },
            BulkChunkData { chunk_x: 0, chunk_z: 0, bitmask: 1 << 4, data },
        ],
    }).unwrap();
    session.pump_packets(&mut world);
    assert_ne!(session.end_portals_version, version);
    assert!(!session.end_portals.contains(&portal));
    assert!(session.tile_entities.get(chest).is_none());
    assert!(session.end_portals.contains(&BlockPos::new(15, 68, 15)));
    assert!(session.tile_entities.get(BlockPos::new(0, 64, 0)).is_some());
}

#[test]
fn adjacent_map_patches_share_one_upload_and_preserve_packet_order() {
    use valkyria_models::map_and_banner::decode_map_color_rgba;
    let (mut session, tx, rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    session.inventory.slots[36] = Some(ItemStack::new(358, 1, 7));
    session.inventory.selected_hotbar = 0;
    let patch = |map_id, x, color| ServerPacket::MapData {
        map_id, scale: 0, raw_tail: vec![0, 1, 1, x, 0, 1, color],
    };
    tx.send(patch(7, 0, 18)).unwrap();
    tx.send(patch(7, 1, 26)).unwrap();
    tx.send(patch(7, 0, 34)).unwrap();
    tx.send(ServerPacket::HeldItemChange(1)).unwrap();
    tx.send(ServerPacket::KeepAlive(123)).unwrap();
    tx.send(ServerPacket::PlayerPosLook {
        x: 1., y: 64., z: -3., yaw: 90., pitch: 10., flags: 0,
    }).unwrap();
    tx.send(patch(7, 0, 42)).unwrap();
    tx.send(patch(9, 0, 50)).unwrap();
    let eye_y = 64.0 + f64::from(session.physics.eye_height());
    assert_eq!(session.pump_packets(&mut world), Some((1., eye_y, -3., 90., 10.)));
    let replies: Vec<_> = rx.try_iter().filter(|p| matches!(
        p, ClientPacket::KeepAlive(_) | ClientPacket::PlayerPosLook { .. }
    )).collect();
    assert!(matches!(replies.as_slice(), [ClientPacket::KeepAlive(123), ClientPacket::PlayerPosLook { .. }]));
    let uploads = &session.pending_keyed_map_uploads;
    assert_eq!(uploads.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [7, 7, 9]);
    assert_eq!(&uploads[0].1[..4], &decode_map_color_rgba(34));
    assert_eq!(&uploads[0].1[4..8], &decode_map_color_rgba(26));
    assert_eq!(&uploads[1].1[..4], &decode_map_color_rgba(42));
    assert_eq!(session.pending_filled_map_rgba.as_ref(), Some(&uploads[0].1));
}

#[test]
fn tick_suppresses_movement_until_loaded_and_sends_one_update_while_sleeping() {
    let (mut session, _tx, rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    session.spawned = true;
    session.physics.set_position(0.5, 64.0, 0.5);
    let movements = || {
        rx.try_iter()
            .filter(|packet| {
                matches!(
                    packet,
                    ClientPacket::PlayerOnGround(_)
                        | ClientPacket::PlayerLook { .. }
                        | ClientPacket::PlayerPosition { .. }
                        | ClientPacket::PlayerPosLook { .. }
                )
            })
            .count()
    };
    session.tick_20tps(&mut world, PlayerInput::default(), 0., 0., None, false, false);
    assert_eq!(movements(), 0);
    world.set_block(0, 63, 0, 1 << 4);
    session.sleeping = true;
    session.camera_fx.camera_yaw = 0.1;
    session.tick_20tps(&mut world, PlayerInput::default(), 10., 0., None, false, false);
    assert_eq!(movements(), 1);
    assert!((session.camera_fx.camera_yaw - 0.06).abs() < 1e-5);
    session.sleeping = false;
    session.tick_20tps(&mut world, PlayerInput::default(), 20., 0., None, false, false);
    assert_eq!(movements(), 1);
}

#[test]
fn pack_worker_completion_is_applied_and_acknowledged_once() {
    let (mut session, _tx, rx, _connection) = make_test_session();
    let (worker, result) = std::sync::mpsc::channel();
    session.server_pack_rx = Some((session.server_pack_gen, result));
    session.poll_resource_pack_download();
    assert!(session.server_pack_rx.is_some());
    worker
        .send(Ok((PathBuf::from("pack.zip"), "pack_hash".to_owned())))
        .unwrap();
    session.poll_resource_pack_download();
    session.poll_resource_pack_download();
    assert!(session.server_pack_rx.is_none());
    assert_eq!(
        session.take_pending_server_pack_apply(),
        Some(PathBuf::from("pack.zip"))
    );
    assert!(session.take_pending_server_pack_apply().is_none());
    let acknowledgments = rx
        .try_iter()
        .filter(|packet| matches!(packet, ClientPacket::ResourcePackStatus { hash, result: 0 } if hash == "pack_hash"));
    assert_eq!(acknowledgments.count(), 1);
}

#[test]
fn game_mode_updates_keep_flight_and_edit_permissions_consistent() {
    let (mut session, tx, _rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    tx.send(ServerPacket::JoinGame {
        entity_id: 7,
        gamemode: 0x08 | 3,
        dimension: 0,
        difficulty: 2,
        max_players: 12,
        level_type: "default".into(),
        reduced_debug_info: false,
    })
    .unwrap();
    session.pump_packets(&mut world);
    assert!(session.is_hardcore);
    assert!(session.physics.is_spectator && session.physics.is_flying);
    assert!(!session.capabilities.allow_edit);

    // Transitioning to Creative while in flight preserves flight.
    tx.send(ServerPacket::ChangeGameState { reason: 3, value: 1.0 })
        .unwrap();
    session.pump_packets(&mut world);
    assert!(session.physics.is_flying && session.physics.allow_flying);
    assert!(session.capabilities.is_creative_mode && session.capabilities.allow_edit);

    tx.send(ServerPacket::Respawn {
        dimension: 0,
        difficulty: 2,
        gamemode: 2,
        level_type: "default".into(),
    })
    .unwrap();
    session.pump_packets(&mut world);
    assert!(!session.physics.is_spectator && !session.physics.is_flying);
    assert!(!session.capabilities.allow_edit && !session.capabilities.allow_flying);

    tx.send(ServerPacket::ChangeGameState { reason: 3, value: 99.0 })
        .unwrap();
    session.pump_packets(&mut world);
    assert_eq!(session.gamemode, 0);
    assert!(session.capabilities.allow_edit && !session.capabilities.disable_damage);
}

#[test]
fn same_dimension_keeps_chunks_while_dimension_change_unloads_them() {
    let (mut session, tx, _rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    let pos = BlockPos::new(-1, 64, 15);
    world.set_block(pos.x, pos.y, pos.z, 16);
    session.spawned = true;
    session.dimension = 0;
    session.set_screen(SessionScreen::Inventory);
    session.begin_container_drag(0, None);
    session.inventory.cursor = Some(ItemStack::new(1, 2, 0));
    session.potions.add_effect(ActivePotionEffect::new(1, 0, 100, false));
    let respawn = |dimension| ServerPacket::Respawn {
        dimension,
        difficulty: 2,
        gamemode: 0,
        level_type: "default".into(),
    };
    tx.send(respawn(0)).unwrap();
    session.pump_packets(&mut world);
    assert!(session.spawned);
    assert!(session.inventory.cursor.is_none() && session.container_drag.is_none());
    assert!(session.potions.is_empty());
    assert!(matches!(session.screen(), SessionScreen::None));
    assert_eq!(world.get_block(pos.x, pos.y, pos.z), 16);
    assert!(world.take_unloaded_chunks().is_empty());
    assert_eq!(session.time_until_portal, 0);

    tx.send(respawn(-1)).unwrap();
    session.pump_packets(&mut world);
    assert!(!session.spawned);
    assert_eq!(session.time_until_portal, 10);
    assert!(world.chunks.is_empty() && world.dirty_chunks.is_empty());
    assert_eq!(world.take_unloaded_chunks(), vec![pos.chunk_pos()]);
}

#[test]
fn world_reset_reaches_renderer_once_before_spawn_and_with_overlay_disabled() {
    use crate::app_controller::SessionInputState;
    use valkyria_render::{CameraState, FrameInput, LiveKeyBindings};

    let (mut session, tx, _rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    let mut state = SessionInputState::default();
    let input = FrameInput { display_width: 854, display_height: 480, ..Default::default() };
    let camera = CameraState { pos: [0., 65., 0.], yaw_rad: 0., pitch_rad: 0. };
    let mut frame = |session: &mut GameSession, world: &mut ClientWorld, overlay| {
        state.overlay_enabled_for_app = overlay;
        session.update_with_app_state(
            world, &camera, &input, 0.001, 60., &mut state, &LiveKeyBindings::default(),
            false, false, false, 8, false,
        ).world_changed
    };
    let respawn = |dimension| ServerPacket::Respawn {
        dimension, difficulty: 2, gamemode: 0, level_type: "default".into(),
    };
    let position = || ServerPacket::PlayerPosLook {
        x: 0., y: 64., z: 0., yaw: 0., pitch: 0., flags: 0,
    };
    session.spawned = true;
    session.dimension = 0;
    world.set_block(32, 64, 0, 1 << 4);

    // The replacement column cancels the unload at the same coordinate.
    // The renderer still needs the reset on this frame, before S08 arrives.
    tx.send(respawn(-1)).unwrap();
    let mut data = vec![0; 8192 + 2048 + 256];
    data[..2].copy_from_slice(&(3u16 << 4).to_le_bytes());
    tx.send(ServerPacket::ChunkData {
        chunk_x: 2, chunk_z: 0, ground_up: true, bitmask: 1 << 4, data,
    }).unwrap();
    assert!(frame(&mut session, &mut world, true));
    assert!(!session.spawned);
    assert_eq!(world.get_block(32, 64, 0), 3 << 4);
    assert!(world.take_unloaded_chunks().is_empty());
    tx.send(position()).unwrap();
    assert!(!frame(&mut session, &mut world, true));
    assert!(session.spawned);
    tx.send(respawn(-1)).unwrap();
    assert!(!frame(&mut session, &mut world, true));

    // A proxy can replace the world without changing dimension.
    tx.send(ServerPacket::JoinGame {
        entity_id: 1, gamemode: 0, dimension: -1, difficulty: 2, max_players: 8,
        level_type: "default".into(), reduced_debug_info: false,
    }).unwrap();
    tx.send(position()).unwrap();
    assert!(frame(&mut session, &mut world, false));
    assert!(session.spawned);
    assert!(!frame(&mut session, &mut world, false));
}

#[test]
fn single_and_multi_block_changes_share_portal_tracking_at_negative_coordinates() {
    let (mut session, tx, _rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    let pos = BlockPos::new(-1, 64, -17);
    let portal = 119 << 4;
    for (multi, state_id) in [(true, portal), (false, 0), (false, portal), (true, 0)] {
        tx.send(if multi {
            ServerPacket::MultiBlockChange {
                chunk_x: -1,
                chunk_z: -2,
                records: vec![BlockChangeRecord {
                    local_x: 15,
                    local_z: 15,
                    y: 64,
                    state_id,
                }],
            }
        } else {
            ServerPacket::BlockChange { pos, state_id }
        })
        .unwrap();
        session.pump_packets(&mut world);
        assert_eq!(world.get_block(pos.x, pos.y, pos.z), state_id);
        assert_eq!(session.end_portals.contains(&pos), state_id == portal);
    }
}

#[test]
fn edit_bursts_match_single_packets_for_lighting_portals_and_special_blocks() {
    fn check(a: &ClientWorld, b: &ClientWorld) {
        assert_eq!(a.content_version, b.content_version);
        assert_eq!(a.dirty_chunks, b.dirty_chunks);
        assert_eq!(a.moving_pistons, b.moving_pistons);
        assert_eq!(a.chunks.len(), b.chunks.len());
        for (cp, old) in &a.chunks {
            let new = b.chunks.get(cp).unwrap();
            assert_eq!(old.version, new.version);
            assert_eq!(old.flower_pots, new.flower_pots);
            for (prev, next) in old.sections.iter().zip(&new.sections) {
                assert_eq!(prev.is_some(), next.is_some());
                if let (Some(left), Some(right)) = (prev, next) {
                    assert!(left.states == right.states);
                    assert!(left.block_light == right.block_light && left.sky_light == right.sky_light);
                }
            }
        }
    }
    for special in 0..4 {
        let (mut reference, tx_a, _rx_a, _conn_a) = make_test_session();
        let (mut candidate, tx_b, _rx_b, _conn_b) = make_test_session();
        let (mut a, mut b) = (ClientWorld::new(), ClientWorld::new());
        let target = BlockPos::new(-1, 68, -1);
        let beacon = BlockPos::new(-1, 65, -1);
        for (session, world) in [(&mut reference,&mut a), (&mut candidate,&mut b)] {
            world.set_block(-1, 68, -1, blocks::STONE);
            world.set_block(0, 68, 0, blocks::STONE);
            match special {
                1 => {
                    world.set_block(-1,65,-1,138 << 4);
                    session.tile_entities.on_block_change(beacon, 138 << 4);
                }
                2 => world.set_flower_pot(-1,68,-1, 37, 0),
                3 => {
                    world.moving_pistons.insert(target, valkyria_world::MovingPistonClient {
                        pos: target, stored_state: blocks::STONE, facing: 1,
                        extending: true, is_head: false, progress: 0.5, prev_progress: 0.,
                    });
                }
                _ => {}
            }
        }
        let mut records = Vec::new();
        for (x,z,id) in [(15,15,119), (14,15,54), (15,14,50), (15,15,0), (15,15,119), (14,14,89)] {
            let pos = BlockPos::new(x-16,68,z-16);
            tx_a.send(ServerPacket::BlockChange { pos, state_id: id << 4 }).unwrap();
            records.push(BlockChangeRecord { local_x:x as u8, local_z:z as u8, y:68, state_id:id << 4 });
        }
        tx_b.send(ServerPacket::MultiBlockChange {chunk_x:-1,chunk_z:-1,records}).unwrap();
        reference.pump_packets(&mut a);
        candidate.pump_packets(&mut b);
        check(&a,&b);
        assert_eq!(reference.end_portals_version, candidate.end_portals_version);
        assert_eq!(*reference.end_portals, *candidate.end_portals);
        assert_eq!(reference.tile_entities.len(),candidate.tile_entities.len());
        for (pos, data) in reference.tile_entities.iter() {
            assert_eq!(Some(data), candidate.tile_entities.get(*pos));
        }
        let affected_blocks: Vec<(i8,i8,i8)> = vec![(-1,0,-1),(-1,0,-1),(-2,0,-1),(-1,0,-2),(0,0,0)];
        for &(x,_,z) in &affected_blocks {
            let (x,z) = (x as i32,z as i32);
            if a.get_block(x,68,z) != 0 {
                a.apply_block_change(x,68,z,0);
                valkyria_world::lighting::relight_at(&mut a,x,68,z);
            }
        }
        tx_b.send(ServerPacket::Explosion {
            x:0., y:68., z:0., radius:2., affected_blocks, player_motion:[0.5,0.,0.],
        }).unwrap();
        candidate.pump_packets(&mut b);
        check(&a,&b);
        assert_eq!(candidate.physics.motion_x,0.5);
        assert!(!candidate.vanilla_particles.is_empty());
    }
}

#[test]
fn invalid_correction_does_not_discard_last_valid_teleport_or_later_packets() {
    let (mut session, tx, rx, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    for x in [1.0, 2.0, f64::NAN] {
        tx.send(ServerPacket::PlayerPosLook {
            x,
            y: 64.,
            z: -3.,
            yaw: 90.,
            pitch: 10.,
            flags: 0,
        })
        .unwrap();
    }
    tx.send(ServerPacket::ServerDifficulty(3)).unwrap();
    let (x, _, z, yaw, pitch) = session.pump_packets(&mut world).unwrap();
    assert_eq!((x, z, yaw, pitch), (2., -3., 90., 10.));
    assert_eq!(session.difficulty, 3);
    let acknowledged = rx
        .try_iter()
        .filter(|p| matches!(p, ClientPacket::PlayerPosLook { .. }))
        .count();
    assert_eq!(acknowledged, 2);
}

#[test]
fn markers_do_not_reupload_unchanged_maps_and_reloads_rebuild_the_pixels() {
    use valkyria_models::map_and_banner::decode_map_color_rgba;
    let (mut game, tx, _, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    let marker = |x| ServerPacket::MapData {
        map_id: 17, scale: 2, raw_tail: vec![1, 0x31, x, 20, 0],
    };
    let patch = |x, col| ServerPacket::MapData {
        map_id: 17, scale: 1, raw_tail: vec![0, 1, 1, x, 0, 1, col],
    };
    tx.send(marker(1)).unwrap();
    game.pump_packets(&mut world);
    assert_eq!(game.pending_keyed_map_uploads.len(), 1);
    game.pending_keyed_map_uploads.clear();
    tx.send(patch(0, 18)).unwrap();
    game.pump_packets(&mut world);
    let first = game.pending_keyed_map_uploads.pop().unwrap().1;
    assert_eq!(&first[..4], &decode_map_color_rgba(18));
    assert_eq!(game.client_maps[&17].rgba.capacity(), 0);

    game.inventory.slots[36] = Some(ItemStack::new(358, 1, 17));
    game.inventory.selected_hotbar = 0;
    tx.send(marker(2)).unwrap();
    game.pump_packets(&mut world);
    assert_eq!(game.pending_filled_map_rgba.take(), Some(first));
    tx.send(marker(3)).unwrap();
    game.pump_packets(&mut world);
    assert!(game.pending_keyed_map_uploads.is_empty());
    assert!(game.pending_filled_map_rgba.is_none());
    assert_eq!(game.client_maps[&17].decorations[0].x, 3);

    tx.send(patch(1, 34)).unwrap();
    tx.send(marker(4)).unwrap();
    game.pump_packets(&mut world);
    let second = game.pending_filled_map_rgba.take().unwrap();
    assert_eq!(&second[..4], &decode_map_color_rgba(18));
    assert_eq!(&second[4..8], &decode_map_color_rgba(34));
    assert_eq!(game.pending_keyed_map_uploads[0].1, second);
    game.apply_cached_pack_overlays(Default::default());
    assert_eq!(game.pending_keyed_map_uploads[0].1, second);
    assert_eq!(game.client_maps[&17].rgba.capacity(), 0);

    game.pending_keyed_map_uploads.clear();
    game.uploaded_map_ids.extend(0..=valkyria_render::MAX_MAP_CACHE_ENTRIES as i32);
    tx.send(marker(5)).unwrap();
    game.pump_packets(&mut world);
    assert_eq!(game.pending_keyed_map_uploads[0].1, second);
}

#[test]
fn roster_mode_updates_keep_other_entities_and_no_op_revisions_unchanged() {
    let (mut game, tx, _, _connection) = make_test_session();
    let mut world = ClientWorld::new();
    let id = [1; 16];
    let other = [2; 16];
    let entry = |uuid, gamemode| valkyria_protocol::PlayerListEntry {
        uuid, name: None, properties: vec![], gamemode, ping: None, display_name: None,
    };
    let packet = |entries| ServerPacket::PlayerListUpdate { action: 1, entries };
    for (n, uuid) in [(12, id), (13, id), (14, other)] {
        game.entities.spawn_player(n, uuid, format!("Test{n}"), 0, 64 * 32, 0, 0, 0);
    }
    game.tab_players.insert(id, valkyria_ui::tab_and_overlays::TabPlayerEntry {
        name: "Test".into(), display_name: None, ping_ms: 0, gamemode: 0,
        score: None, team_name: String::new(),
    });
    let generation = game.entities.get(14).unwrap().meta_gen;
    tx.send(packet(vec![entry(id, Some(1)), entry(id, Some(3)), entry(other, Some(3))])).unwrap();
    game.pump_packets(&mut world);
    for n in [12, 13] {
        assert!(game.entities.get(n).unwrap().is_spectator);
    }
    assert_eq!(game.entities.get(14).unwrap().meta_gen, generation);
    let pos = game.entities.pos_version();
    tx.send(packet(vec![entry(id, Some(3))])).unwrap();
    game.pump_packets(&mut world);
    assert_eq!(game.entities.pos_version(), pos);
    tx.send(packet(vec![entry(id, Some(700))])).unwrap();
    game.pump_packets(&mut world);
    assert!(!game.entities.get(12).unwrap().is_spectator);
    assert!(!game.entities.get(13).unwrap().is_spectator);
}
