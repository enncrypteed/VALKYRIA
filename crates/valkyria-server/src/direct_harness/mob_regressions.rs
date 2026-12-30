use super::*;
use valkyria_protocol::EntityMetadataValue;
use std::collections::BTreeMap;

fn flat() -> (DirectServerHarness, u64) {
    let mut server = DirectServerHarness::new(IntegratedServerConfig {
        seed: 6, view_distance: 3, superflat: true, gamemode: 1, ..Default::default()
    });
    let viewer = server.add_player("First");
    server.send_chat(viewer, "/gamerule doMobSpawning false").unwrap();
    server.drain_s2c_decoded(viewer);
    (server, viewer)
}

fn state(server: &mut DirectServerHarness, player: u64) -> BTreeMap<(u8, u8), i32> {
    let mut result = BTreeMap::new();
    let mut kinds = HashMap::new();
    for packet in server.drain_s2c_decoded(player) {
        let (id, entries) = match packet {
            ServerPacket::SpawnMob { entity_id, mob_type, metadata, .. } => {
                assert!(kinds.insert(entity_id, mob_type).is_none(), "duplicate spawn {entity_id}");
                (entity_id, metadata)
            }
            ServerPacket::EntityMetadata { entity_id, entries } => (entity_id, entries),
            _ => continue,
        };
        let Some(&kind) = kinds.get(&id) else { continue };
        for entry in entries {
            let value = match entry.value {
                EntityMetadataValue::Byte(v) => i32::from(v),
                EntityMetadataValue::Int(v) => v,
                _ => continue,
            };
            result.insert((kind, entry.index), value);
        }
    }
    result
}

#[test]
fn summoned_metadata_matches_late_join_and_saved_state() {
    let (mut server, a) = flat();
    for (i, spec) in [
        "Sheep {Sheared:1b,Color:14b}", "Pig {Saddle:1b}", "Cow {NoAI:1b}",
        "Ozelot {CatType:2b}", "Skeleton {SkeletonType:1b}",
        "Zombie {IsVillager:1b,IsBaby:1b}", "Creeper {powered:1b}",
        "Villager {Profession:3}", "Rabbit {RabbitType:5}",
    ].iter().enumerate() {
        let (name, tag) = spec.split_once(' ').unwrap();
        server.send_chat(a, &format!("/summon {name} {} 4 3 {tag}", i + 1)).unwrap();
    }
    let b = server.add_player("Second");
    let expected = [
        ((91, 16), 30), ((90, 16), 1), ((92, 15), 1), ((98, 18), 2),
        ((51, 13), 1), ((54, 13), 1), ((54, 12), 1), ((50, 17), 1),
        ((120, 16), 3), ((101, 18), 5),
    ];
    let verify = |values: BTreeMap<(u8, u8), i32>| {
        for (key, value) in expected {
            assert_eq!(values.get(&key), Some(&value), "type and metadata index {key:?}");
        }
    };
    verify(state(&mut server, a));
    verify(state(&mut server, b));
    let dir = std::env::temp_dir().join(format!(
        "valk-mob-state-{}-{}", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    server.world.save_dir = Some(dir.clone());
    server.remove_player(b);
    server.remove_player(a);
    let mut restored = DirectServerHarness::with_provider(
        server.world.config.clone(), Arc::new(SuperflatChunkProvider), Some(dir.clone()),
    );
    let viewer = restored.add_player("Third");
    verify(state(&mut restored, viewer));
    drop(restored);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn no_ai_cow_falls_and_grows_without_wandering() {
    let (mut server, player) = flat();
    server.send_chat(player, "/summon Cow 3 6 3 {NoAI:1b,Age:-8}").unwrap();
    let start = &server.world.mobs[0];
    let (x, z) = (start.x, start.z);
    assert!(start.is_baby && start.no_ai);
    for _ in 0..400 {
        server.step_tick();
        let cow = &server.world.mobs[0];
        assert_eq!((cow.x, cow.z), (x, z));
    }
    let cow = &server.world.mobs[0];
    assert!(cow.on_ground && !cow.is_baby && (cow.y - 4.).abs() < 0.001);
    server.send_chat(player, "/entitydata @e[type=Cow] {NoAI:0b}").unwrap();
    assert!(!server.world.mobs[0].no_ai);
}

#[test]
fn each_player_sees_preloaded_mobs_once_after_travel_and_again_after_return() {
    let (mut server, a) = flat();
    let b = server.add_player("Second");
    server.drain_s2c_decoded(b);
    // Stand in for a column that was generated before either player reached it.
    server.block_at(BlockPos::new(320, 4, 0));
    let id = crate::spawn_server_mob_in_dim(
        92, 0, 320.5, 4., 0.5, &mut server.world, &HashMap::new(), &mut server.next_entity_id,
    ).unwrap();
    let count = |server: &mut DirectServerHarness, p| {
        let mut spawns = 0;
        let mut removals = 0;
        for packet in server.drain_s2c_decoded(p) {
            match packet {
                ServerPacket::SpawnMob { entity_id, .. } if entity_id == id => spawns += 1,
                ServerPacket::DestroyEntities(ids) if ids.contains(&id) => removals += 1,
                ServerPacket::EntityRelMove { entity_id, .. }
                | ServerPacket::EntityLookMove { entity_id, .. }
                | ServerPacket::EntityTeleport { entity_id, .. } if entity_id == id => {
                    assert!(spawns > 0, "movement arrived before spawn");
                }
                _ => {}
            }
        }
        (spawns, removals)
    };
    for _ in 0..2 {
        server.send_chat(a, "/tp 322 4 2").unwrap();
        server.step_ticks(6);
        assert_eq!(count(&mut server, a), (1, 0));
        assert_eq!(count(&mut server, b), (0, 0));
        server.send_chat(b, "/tp 322 4 2").unwrap();
        server.step_ticks(6);
        assert_eq!(count(&mut server, b), (1, 0));
        server.drain_s2c_decoded(a);
        for p in [a, b] {
            server.send_chat(p, "/tp 0 4 0").unwrap();
            assert_eq!(count(&mut server, p), (0, 1));
        }
    }
}
