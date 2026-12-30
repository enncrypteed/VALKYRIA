use super::*;

#[test]
fn sync_entity_only_invalidates_changed_fields_and_ids() {
    let mut store = crate::EntityStore::new();
    let mut ext = ExtendedEntityMap::new();
    for id in 1..=4 {
        store.spawn_mob(id, mob_id::ZOMBIE, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        ext.register_entity(id, EntityKind::Mob(mob_id::ZOMBIE));
    }
    ext.sync_to_entity_store(&mut store);
    let untouched = store.get(3).unwrap().meta_gen;
    let old_pos = store.pos_version();
    let properties = [
        MetadataEntry::new(0, MetadataValue::Byte(0x22)),
        MetadataEntry::new(2, MetadataValue::String("Boss".into())),
        MetadataEntry::new(6, MetadataValue::Float(10.0)),
    ];
    ext.apply_metadata(1, &properties);
    ext.sync_entity(&mut store, 1);
    let entity = store.get(1).unwrap();
    assert!(entity.invisible && entity.sneaking);
    assert_eq!(entity.custom_name.as_deref(), Some("Boss"));
    assert_eq!(store.pos_version(), old_pos);
    let versions = |store: &crate::EntityStore, ext: &ExtendedEntityMap| {
        (store.pos_version(), store.nametag_version(), store.get(1).unwrap().meta_gen,
         ext.metadata_version(), ext.entity_meta_rev(1))
    };
    let before = versions(&store, &ext);
    ext.apply_metadata(1, &properties);
    ext.sync_entity(&mut store, 1);
    ext.sync_entity(&mut store, 999);
    ext.sync_to_entity_store(&mut store);
    assert_eq!(versions(&store, &ext), before);
    ext.apply_metadata(1, &[MetadataEntry::new(12, MetadataValue::Byte(1))]);
    ext.sync_entity(&mut store, 1);
    assert_ne!(store.pos_version(), old_pos);
    assert_eq!(store.get(1).unwrap().height, 0.975);
    assert_eq!(store.get(3).unwrap().meta_gen, untouched);
}

#[test]
fn reverse_occupancy_survives_repeated_attach_and_multiple_riders() {
    let mut links = RidingTracker::new();
    links.apply_attach(1, 3, false);
    links.apply_attach(1, 3, false);
    links.apply_attach(2, 3, false);
    links.apply_attach(1, 4, false);
    assert!(links.is_ridden(3) && links.is_ridden(4));
    links.remove_entity(2);
    assert!(!links.is_ridden(3));
    links.remove_entity(4);
    assert!(!links.is_ridden(4) && !links.is_riding(1));
    links.apply_attach(1, 3, false);
    links.clear();
    assert!(!links.is_ridden(3));
}

#[test]
#[ignore = "CPU microbenchmark for S1C metadata bursts"]
fn benchmark_metadata_burst() {
    use std::{hint::black_box, time::Instant};
    for n in [32, 300, 600] {
        let mut store = crate::EntityStore::new();
        let mut ext = ExtendedEntityMap::new();
        for id in 0..n {
            store.spawn_mob(id, mob_id::ZOMBIE, 0, 0, 0, 0, 0, 0, 0, 0, 0);
            ext.register_entity(id, EntityKind::Mob(mob_id::ZOMBIE));
            if id % 4 == 1 {
                ext.apply_attach(id, id - 1, false);
            }
        }
        ext.sync_to_entity_store(&mut store);
        for full in [true, false] {
            let mut samples = Vec::new();
            for round in 0..22 {
                let flags = if round % 2 == 0 { 0x22 } else { 0 };
                let packet = [MetadataEntry::new(0, MetadataValue::Byte(flags))];
                let start = Instant::now();
                for id in 0..n {
                    ext.apply_metadata(id, black_box(&packet));
                    if full {
                        ext.sync_to_entity_store(&mut store);
                    } else {
                        ext.sync_entity(&mut store, id);
                    }
                }
                let elapsed = start.elapsed();
                assert!(black_box(&store).dense_slice().iter().all(|e| e.invisible == (flags != 0)));
                if round >= 2 {
                    samples.push(elapsed.as_secs_f64() * 1e6);
                }
            }
            samples.sort_by(f64::total_cmp);
            eprintln!("metadata entities={n} packets={n} full_scan={full} median_us={:.2}",
                      (samples[9] + samples[10]) / 2.0);
        }
    }
}

#[test]
fn decode_base_entity_and_living_metadata() {
    let mut map = ExtendedEntityMap::new();
    map.register_entity(
        10,
        EntityKind::Player {
            uuid: [1u8; 16],
            name: "Technoblade".into(),
        },
    );

    let entries = [
        MetadataEntry::new(0, MetadataValue::Byte((0x01 | 0x02 | 0x08 | 0x10 | 0x20) as i8)),
        MetadataEntry::new(1, MetadataValue::Short(180)),
        MetadataEntry::new(2, MetadataValue::String("§cBlood God".into())),
        MetadataEntry::new(3, MetadataValue::Byte(1)),
        MetadataEntry::new(6, MetadataValue::Float(14.5)),
        MetadataEntry::new(7, MetadataValue::Int(0x007C_AF_C6)),
        MetadataEntry::new(8, MetadataValue::Byte(1)),
        MetadataEntry::new(9, MetadataValue::Byte(3)),
        MetadataEntry::new(10, MetadataValue::Byte(0x3F)),
        MetadataEntry::new(17, MetadataValue::Float(4.0)),
        MetadataEntry::new(18, MetadataValue::Int(999)),
    ];
    map.apply_metadata(10, &entries);

    assert!(map.is_on_fire(10));
    assert!(map.is_sneaking(10));
    assert!(map.is_sprinting(10));
    assert!(map.is_using_item(10));
    assert!(map.is_invisible(10));
    assert_eq!(map.custom_name(10), Some("§cBlood God"));
    assert!(map.always_show_name_tag(10));
    assert_eq!(map.health(10), Some(14.5));
    assert_eq!(map.potion_effect_color(10), 0x007C_AF_C6);
    assert_eq!(map.stuck_arrow_count(10), 3);
    assert_eq!(map.effective_scale(10), 1.0);

    let st = map.state(10).unwrap();
    assert_eq!(st.air_ticks, 180);
    assert!(st.ambient_potion);
    assert!(st.health_received);
    let player = st.player().unwrap();
    assert_eq!(player.skin_parts, 0x3F);
    assert_eq!(player.absorption_hearts, 4.0);
    assert_eq!(player.score, 999);

    // Clearing custom name with empty string yields None
    map.apply_metadata(
        10,
        &[
            MetadataEntry::new(0, MetadataValue::Byte(0)),
            MetadataEntry::new(2, MetadataValue::String(String::new())),
            MetadataEntry::new(3, MetadataValue::Byte(0)),
        ],
    );
    assert!(!map.is_on_fire(10));
    assert!(!map.is_invisible(10));
    assert_eq!(map.custom_name(10), None);
    assert!(!map.always_show_name_tag(10));
}

#[test]
fn decode_ageable_baby_and_sheep_wool_and_sheared() {
    let mut map = ExtendedEntityMap::new();
    map.register_entity(20, EntityKind::Mob(mob_id::SHEEP));
    assert_eq!(map.effective_scale(20), 1.0);

    // Pink (color 6) sheared (0x10) baby sheep (age = -1)
    map.apply_metadata(
        20,
        &[
            MetadataEntry::new(12, MetadataValue::Byte(-1)),
            MetadataEntry::new(16, MetadataValue::Byte((0x10 | 6) as i8)),
        ],
    );

    assert_eq!(map.effective_scale(20), 0.5);
    let st = map.state(20).unwrap();
    assert!(st.is_baby);
    assert_eq!(st.effective_dimensions(), Some((0.45, 0.65)));
    let sheep = st.sheep().unwrap();
    assert_eq!(sheep.wool_color, 6);
    assert!(sheep.sheared);

    // Grow into adult, regrow lime (color 5) wool
    map.apply_metadata(
        20,
        &[
            MetadataEntry::new(12, MetadataValue::Byte(0)),
            MetadataEntry::new(16, MetadataValue::Byte(5)),
        ],
    );
    assert_eq!(map.effective_scale(20), 1.0);
    let sheep = map.state(20).unwrap().sheep().unwrap();
    assert_eq!(sheep.wool_color, 5);
    assert!(!sheep.sheared);

    // Baby zombie uses index 12 == 1
    map.register_entity(21, EntityKind::Mob(mob_id::ZOMBIE));
    map.apply_metadata(
        21,
        &[
            MetadataEntry::new(12, MetadataValue::Byte(1)),
            MetadataEntry::new(13, MetadataValue::Byte(1)),
            MetadataEntry::new(14, MetadataValue::Byte(1)),
        ],
    );
    assert_eq!(map.effective_scale(21), 0.5);
    let z = map.state(21).unwrap().zombie().unwrap();
    assert!(z.is_villager);
    assert!(z.is_converting);
}

#[test]
fn decode_creeper_slime_magmacube_and_villager() {
    let mut map = ExtendedEntityMap::new();

    // Charged swelling creeper
    map.register_entity(30, EntityKind::Mob(mob_id::CREEPER));
    assert!(!map.state(30).unwrap().creeper().unwrap().is_swelling());
    map.apply_metadata(
        30,
        &[
            MetadataEntry::new(16, MetadataValue::Byte(1)),
            MetadataEntry::new(17, MetadataValue::Byte(1)),
            MetadataEntry::new(18, MetadataValue::Byte(1)),
        ],
    );
    let c = map.state(30).unwrap().creeper().unwrap();
    assert_eq!(c.state, 1);
    assert!(c.is_swelling());
    assert!(c.powered);
    assert!(c.ignited);

    // Big Slime (size 4) and Medium MagmaCube (size 2)
    map.register_entity(31, EntityKind::Mob(mob_id::SLIME));
    map.apply_metadata(31, &[MetadataEntry::new(16, MetadataValue::Byte(4))]);
    assert_eq!(map.effective_scale(31), 4.0);
    assert_eq!(map.state(31).unwrap().slime().unwrap().size, 4);
    let (w, h) = map.state(31).unwrap().effective_dimensions().unwrap();
    assert!((w - 0.51000005 * 4.0).abs() < 1e-5);
    assert!((h - 0.51000005 * 4.0).abs() < 1e-5);

    map.register_entity(32, EntityKind::Mob(mob_id::MAGMA_CUBE));
    map.apply_metadata(32, &[MetadataEntry::new(16, MetadataValue::Byte(2))]);
    assert_eq!(map.effective_scale(32), 2.0);

    // Villager blacksmith (profession 3)
    map.register_entity(33, EntityKind::Mob(mob_id::VILLAGER));
    map.apply_metadata(33, &[MetadataEntry::new(16, MetadataValue::Int(3))]);
    let v = map.state(33).unwrap().villager().unwrap();
    assert_eq!(v.profession, 3);
    assert_eq!(v.profession_enum(), Some(VillagerProfession::Blacksmith));
}

#[test]
fn decode_wolf_horse_and_enderman() {
    let mut map = ExtendedEntityMap::new();

    // Tamed sitting wolf with cyan collar (9)
    map.register_entity(40, EntityKind::Mob(mob_id::WOLF));
    map.apply_metadata(
        40,
        &[
            MetadataEntry::new(16, MetadataValue::Byte(0x01 | 0x04)),
            MetadataEntry::new(17, MetadataValue::String("owner-uuid".into())),
            MetadataEntry::new(18, MetadataValue::Float(20.0)),
            MetadataEntry::new(19, MetadataValue::Byte(1)),
            MetadataEntry::new(20, MetadataValue::Byte(9)),
        ],
    );
    let wolf = map.state(40).unwrap().wolf().unwrap();
    assert!(wolf.sitting);
    assert!(!wolf.angry);
    assert!(wolf.tamed);
    assert_eq!(wolf.owner.as_deref(), Some("owner-uuid"));
    assert_eq!(wolf.wolf_health, 20.0);
    assert!(wolf.begging);
    assert_eq!(wolf.collar_color, 9);

    // Saddled tamed chestnut horse with white dots and diamond armor
    map.register_entity(41, EntityKind::Mob(mob_id::HORSE));
    let variant = (3 << 8) | 2; // markings=3 (white_dots), coat=2 (chestnut)
    map.apply_metadata(
        41,
        &[
            MetadataEntry::new(16, MetadataValue::Int(0x02 | 0x04 | 0x40)),
            MetadataEntry::new(19, MetadataValue::Byte(0)),
            MetadataEntry::new(20, MetadataValue::Int(variant)),
            MetadataEntry::new(22, MetadataValue::Int(3)),
        ],
    );
    let horse = map.state(41).unwrap().horse().unwrap();
    assert!(horse.is_tamed());
    assert!(horse.is_saddled());
    assert!(horse.is_rearing());
    assert!(!horse.has_chest());
    assert_eq!(horse.horse_type, HorseType::Horse);
    assert_eq!(horse.coat_color(), 2);
    assert_eq!(horse.markings(), 3);
    assert_eq!(horse.armor, HorseArmor::Diamond);

    // Screaming Enderman carrying wool via split index 16 + 17, then vanilla 1.8.9 packed state_id
    map.register_entity(42, EntityKind::Mob(mob_id::ENDERMAN));
    map.apply_metadata(
        42,
        &[
            MetadataEntry::new(16, MetadataValue::Short(35)),
            MetadataEntry::new(17, MetadataValue::Byte(14)),
            MetadataEntry::new(18, MetadataValue::Byte(1)),
        ],
    );
    let ender = map.state(42).unwrap().enderman().unwrap();
    assert!(ender.is_carrying_block());
    assert_eq!(ender.block_id(), 35);
    assert_eq!(ender.block_meta(), 14);
    assert!(ender.screaming);

    // Vanilla 1.8.9 packed IBlockState in index 16: block_id=17 (log), meta=2 (birch)
    let packed_birch_log = ((2u16 << 12) | 17u16) as i16;
    map.apply_metadata(
        42,
        &[
            MetadataEntry::new(16, MetadataValue::Short(packed_birch_log)),
            MetadataEntry::new(18, MetadataValue::Byte(0)),
        ],
    );
    let ender = map.state(42).unwrap().enderman().unwrap();
    assert_eq!(ender.block_id(), 17);
    assert_eq!(ender.block_meta(), 2);
    assert_eq!(ender.carried_block_id_and_meta(), Some((17, 2)));
    assert!(!ender.screaming);

    // Vanilla 1.8.9 packed IBlockState with metadata 8..=15 (bit 15 set -> negative i16!):
    // block_id=35 (wool), meta=14 (red wool) -> 0xE023 as i16 = -8157
    let packed_red_wool = ((14u16 << 12) | 35u16) as i16;
    assert!(packed_red_wool < 0);
    map.apply_metadata(
        42,
        &[MetadataEntry::new(16, MetadataValue::Short(packed_red_wool))],
    );
    let ender = map.state(42).unwrap().enderman().unwrap();
    assert!(ender.is_carrying_block());
    assert_eq!(ender.block_id(), 35);
    assert_eq!(ender.block_meta(), 14);
    assert_eq!(ender.carried_block_id_and_meta(), Some((35, 14)));

    // Metadata 8 (minimum negative bit-15 nibble) and air (id=0)
    let meta8 = EndermanMetadata {
        carried_block_id: ((8u16 << 12) | 1u16) as i16,
        carried_block_data: 0,
        screaming: false,
    };
    assert!(meta8.carried_block_id < 0);
    assert!(meta8.is_carrying_block());
    assert_eq!(meta8.carried_block_id_and_meta(), Some((1, 8)));

    let air = EndermanMetadata {
        carried_block_id: ((15u16 << 12) | 0u16) as i16,
        carried_block_data: 0,
        screaming: false,
    };
    assert!(!air.is_carrying_block());
    assert_eq!(air.carried_block_id_and_meta(), None);
}

#[test]
fn non_living_objects_dispatch_indices_6_to_9_without_corrupting_living_fields() {
    let mut map = ExtendedEntityMap::new();

    // 1. EntityItemFrame (Object 71): index 8 = ItemStack, index 9 = rotation (0..=7)
    map.register_entity(300, EntityKind::Object(OBJECT_ID_ITEM_FRAME));
    let map_item = ItemStack::new(358, 1, 0);
    map.apply_metadata(
        300,
        &[
            MetadataEntry::new(8, MetadataValue::ItemStack(Some(map_item.clone()))),
            MetadataEntry::new(9, MetadataValue::Byte(5)),
        ],
    );
    assert_eq!(map.item_frame_item(300), Some(&map_item));
    assert_eq!(map.item_frame_rotation(300), 5);
    // Must NOT corrupt living fields.
    assert_eq!(map.stuck_arrow_count(300), 0);
    assert!(!map.state(300).unwrap().ambient_potion);
    assert!(!map.state(300).unwrap().health_received);

    // Rotation wraps modulo 8 (vanilla `var1 % 8`)
    map.apply_metadata(300, &[MetadataEntry::new(9, MetadataValue::Byte(11))]);
    assert_eq!(map.item_frame_rotation(300), 3);
    assert_eq!(map.stuck_arrow_count(300), 0);

    // 2. EntityEnderCrystal (Object 51): index 8 = Int health (default 5)
    map.register_entity(301, EntityKind::Object(OBJECT_ID_ENDER_CRYSTAL));
    assert_eq!(map.ender_crystal_health(301), Some(DEFAULT_ENDER_CRYSTAL_HEALTH));
    map.apply_metadata(301, &[MetadataEntry::new(8, MetadataValue::Int(0))]);
    assert_eq!(map.ender_crystal_health(301), Some(0));
    assert!(!map.state(301).unwrap().ambient_potion);

    // 3. EntityFireworkRocket (Object 76): index 8 = ItemStack
    map.register_entity(302, EntityKind::Object(OBJECT_ID_FIREWORK_ROCKET));
    let rocket = ItemStack::new(401, 1, 0);
    map.apply_metadata(
        302,
        &[MetadataEntry::new(8, MetadataValue::ItemStack(Some(rocket.clone())))],
    );
    assert_eq!(map.firework_item(302), Some(&rocket));
    assert!(!map.state(302).unwrap().ambient_potion);

    // 4. EntityArmorStand (Object 78) IS an EntityLivingBase -> indices 6..=9 DO apply
    map.register_entity(303, EntityKind::Object(OBJECT_ID_ARMOR_STAND));
    map.apply_metadata(
        303,
        &[
            MetadataEntry::new(6, MetadataValue::Float(12.0)),
            MetadataEntry::new(7, MetadataValue::Int(0x0011_2233)),
            MetadataEntry::new(8, MetadataValue::Byte(1)),
            MetadataEntry::new(9, MetadataValue::Byte(2)),
        ],
    );
    let stand_state = map.state(303).unwrap();
    assert!(stand_state.health_received);
    assert_eq!(stand_state.health, 12.0);
    assert_eq!(stand_state.potion_effect_color, 0x0011_2233);
    assert!(stand_state.ambient_potion);
    assert_eq!(stand_state.stuck_arrow_count, 2);

    // 5. Generic non-living object (Boat = Object 1) ignores 6..=9 for living fields
    map.register_entity(304, EntityKind::Object(1));
    map.apply_metadata(
        304,
        &[
            MetadataEntry::new(6, MetadataValue::Float(5.0)),
            MetadataEntry::new(7, MetadataValue::Int(0x00AA_BBCC)),
            MetadataEntry::new(8, MetadataValue::Byte(1)),
            MetadataEntry::new(9, MetadataValue::Byte(4)),
        ],
    );
    let boat_state = map.state(304).unwrap();
    assert!(!boat_state.health_received);
    assert_eq!(boat_state.health, DEFAULT_HEALTH);
    assert_eq!(boat_state.potion_effect_color, 0);
    assert!(!boat_state.ambient_potion);
    assert_eq!(boat_state.stuck_arrow_count, 0);
}

#[test]
fn decode_dropped_item_and_armor_stand_poses() {
    let mut map = ExtendedEntityMap::new();

    // Dropped diamond sword (EntityItem, index 10)
    map.register_entity(50, EntityKind::Item);
    let sword = ItemStack::new(276, 1, 0);
    map.apply_metadata(
        50,
        &[MetadataEntry::new(
            10,
            MetadataValue::ItemStack(Some(sword.clone())),
        )],
    );
    assert_eq!(map.dropped_item(50), Some(&sword));

    // Small ArmorStand with arms, no baseplate, and custom pose rotations
    map.register_entity(51, EntityKind::Object(OBJECT_ID_ARMOR_STAND));
    // Verify vanilla 1.8.9 default arm/leg rotations before updates
    let default_stand = map.state(51).unwrap().armor_stand().unwrap();
    assert_eq!(default_stand.left_arm_rotation, [-10.0, 0.0, -10.0]);
    assert_eq!(default_stand.right_arm_rotation, [-15.0, 0.0, 10.0]);
    assert_eq!(default_stand.left_leg_rotation, [-1.0, 0.0, -1.0]);
    assert_eq!(default_stand.right_leg_rotation, [1.0, 0.0, 1.0]);
    assert_eq!(map.effective_scale(51), 1.0);

    map.apply_metadata(
        51,
        &[
            MetadataEntry::new(10, MetadataValue::Byte(0x01 | 0x04 | 0x08)),
            MetadataEntry::new(11, MetadataValue::Rotations([15.0, -30.0, 5.0])),
            MetadataEntry::new(12, MetadataValue::Rotations([1.0, 2.0, 3.0])),
            MetadataEntry::new(13, MetadataValue::Rotations([-45.0, 0.0, -10.0])),
            MetadataEntry::new(14, MetadataValue::Rotations([-90.0, 15.0, 0.0])),
            MetadataEntry::new(15, MetadataValue::Rotations([10.0, 0.0, -2.0])),
            MetadataEntry::new(16, MetadataValue::Rotations([-10.0, 0.0, 2.0])),
        ],
    );
    assert_eq!(map.effective_scale(51), 0.5);
    let stand = map.state(51).unwrap().armor_stand().unwrap();
    assert!(stand.is_small);
    assert!(stand.has_arms);
    assert!(stand.no_baseplate);
    assert!(!stand.no_gravity);
    assert!(!stand.is_marker);
    assert_eq!(stand.head_rotation, [15.0, -30.0, 5.0]);
    assert_eq!(stand.body_rotation, [1.0, 2.0, 3.0]);
    assert_eq!(stand.left_arm_rotation, [-45.0, 0.0, -10.0]);
    assert_eq!(stand.right_arm_rotation, [-90.0, 15.0, 0.0]);
    assert_eq!(stand.left_leg_rotation, [10.0, 0.0, -2.0]);
    assert_eq!(stand.right_leg_rotation, [-10.0, 0.0, 2.0]);
    // In 1.8.9, non-marker small armor stands keep full (0.5, 1.975) hitbox (EntityArmorStand.java:49, 549)
    assert_eq!(
        map.state(51).unwrap().effective_dimensions(),
        Some((0.5, 1.975))
    );
}

#[test]
fn equipment_five_slots_and_invalid_slot_rejected() {
    let mut map = ExtendedEntityMap::new();
    let sword = ItemStack::new(276, 1, 0);
    let boots = ItemStack::new(313, 1, 0);
    let leggings = ItemStack::new(312, 1, 0);
    let chestplate = ItemStack::new(311, 1, 0);
    let helmet = ItemStack::new(310, 1, 0);

    assert!(map.set_equipment(60, 0, Some(sword.clone())));
    assert!(map.set_equipment(60, 1, Some(boots.clone())));
    assert!(map.set_equipment(60, 2, Some(leggings.clone())));
    assert!(map.set_equipment(60, 3, Some(chestplate.clone())));
    assert!(map.set_equipment(60, 4, Some(helmet.clone())));
    assert!(!map.set_equipment(60, -1, Some(sword.clone())));
    assert!(!map.set_equipment(60, 5, Some(sword.clone())));

    assert_eq!(map.held_item(60), Some(&sword));
    assert_eq!(
        map.armor_slots(60),
        [
            Some(&boots),
            Some(&leggings),
            Some(&chestplate),
            Some(&helmet)
        ]
    );

    // Clearing held item leaves armor intact
    assert!(map.set_equipment(60, 0, None));
    assert_eq!(map.held_item(60), None);
    assert_eq!(map.equipment(60).unwrap().helmet(), Some(&helmet));
}

#[test]
fn entity_status_events_and_timers() {
    assert_eq!(EntityStatusEvent::from_status_byte(2), EntityStatusEvent::Hurt);
    assert_eq!(EntityStatusEvent::from_status_byte(3), EntityStatusEvent::Death);
    assert_eq!(
        EntityStatusEvent::from_status_byte(6),
        EntityStatusEvent::TameFailSmoke
    );
    assert_eq!(
        EntityStatusEvent::from_status_byte(7),
        EntityStatusEvent::TameSuccessHearts
    );
    assert_eq!(
        EntityStatusEvent::from_status_byte(18),
        EntityStatusEvent::BreedHearts
    );
    assert_eq!(
        EntityStatusEvent::from_status_byte(20),
        EntityStatusEvent::ExplosionSmoke
    );
    assert_eq!(
        EntityStatusEvent::from_status_byte(99),
        EntityStatusEvent::Unknown(99)
    );

    let mut map = ExtendedEntityMap::new();
    map.register_entity(70, EntityKind::Mob(mob_id::COW));

    assert_eq!(map.apply_status(70, 2), EntityStatusEvent::Hurt);
    assert_eq!(map.state(70).unwrap().hurt_ticks, HURT_FLASH_TICKS);

    for _ in 0..4 {
        map.tick_all();
    }
    assert_eq!(map.state(70).unwrap().hurt_ticks, 6);

    assert_eq!(map.apply_status(70, 3), EntityStatusEvent::Death);
    assert!(map.state(70).unwrap().dead);
    assert_eq!(map.health(70), Some(0.0));

    for _ in 0..25 {
        map.tick_all();
    }
    assert_eq!(map.state(70).unwrap().hurt_ticks, 0);
    assert_eq!(map.state(70).unwrap().death_ticks, DEATH_ANIM_TICKS);
}

#[test]
fn riding_leash_tracker_and_destroy_entities_cleanup() {
    let mut map = ExtendedEntityMap::new();
    map.register_entity(100, EntityKind::Mob(mob_id::HORSE));
    map.register_entity(101, EntityKind::Player {
        uuid: [2u8; 16],
        name: "Rider".into(),
    });
    map.register_entity(102, EntityKind::Mob(mob_id::SHEEP));
    map.set_equipment(101, 0, Some(ItemStack::new(261, 1, 0)));

    // Player 101 rides Horse 100; Sheep 102 is leashed to Player 101
    map.apply_attach(101, 100, false);
    map.apply_attach(102, 101, true);

    assert_eq!(map.vehicle_of(101), Some(100));
    assert_eq!(map.riding().rider_of(100), Some(101));
    assert_eq!(map.leash_holder_of(102), Some(101));
    assert_eq!(map.riding().leashed_entities_of(101), vec![102]);

    // Explicit dismount with vehicle_id = -1 and explicit unleash with vehicle_id = -1
    map.apply_attach(101, -1, false);
    assert_eq!(map.vehicle_of(101), None);
    assert!(!map.riding().is_riding(101));

    map.apply_attach(102, -1, true);
    assert_eq!(map.leash_holder_of(102), None);
    assert!(!map.riding().is_leashed(102));

    // Re-mount & re-leash, then destroy Horse 100 and Player 101 -> cleans up states, equipment, riding, and leash
    map.apply_attach(101, 100, false);
    map.apply_attach(102, 101, true);
    map.destroy_entities(&[100, 101]);

    assert!(map.state(100).is_none());
    assert!(map.state(101).is_none());
    assert!(map.equipment(101).is_none());
    assert_eq!(map.held_item(101), None);
    assert_eq!(map.vehicle_of(101), None);
    assert_eq!(map.leash_holder_of(102), None);
    assert!(!map.riding().is_leashed(102));

    // Sheep 102 remains intact until destroyed
    assert!(map.state(102).is_some());
    map.destroy_entities(&[102]);
    assert!(map.is_empty());
}

#[test]
fn decode_wither_skeleton_and_elder_guardian_dimensions() {
    let mut map = ExtendedEntityMap::new();

    // Normal skeleton -> Wither Skeleton (index 13 == 1 -> 0.72 x 2.535)
    map.register_entity(200, EntityKind::Mob(mob_id::SKELETON));
    assert_eq!(map.effective_dimensions(200), Some((0.6, 1.8)));
    map.apply_metadata(200, &[MetadataEntry::new(13, MetadataValue::Byte(1))]);
    assert!(map.state(200).unwrap().skeleton().unwrap().is_wither());
    assert_eq!(map.effective_dimensions(200), Some((0.72, 2.535)));

    // Normal guardian -> Elder Guardian (index 16 & 0x04 != 0 -> 1.9975 x 1.9975)
    map.register_entity(201, EntityKind::Mob(mob_id::GUARDIAN));
    assert_eq!(map.effective_dimensions(201), Some((0.85, 0.85)));
    map.apply_metadata(
        201,
        &[
            MetadataEntry::new(16, MetadataValue::Int(0x04 | 0x02)),
            MetadataEntry::new(17, MetadataValue::Int(42)),
        ],
    );
    let g = map.state(201).unwrap().guardian().unwrap();
    assert!(g.is_elder());
    assert!(g.is_retracting_spikes());
    assert_eq!(g.targeted_entity_id, 42);
    assert_eq!(map.effective_dimensions(201), Some((1.9975, 1.9975)));
}

#[test]
fn sync_to_entity_store_propagates_flags_names_baby_and_resized_hitboxes() {
    let mut store = crate::EntityStore::new();
    let mut ext = ExtendedEntityMap::new();

    // 1. Burning, invisible, named baby Zombie holding a diamond sword
    store.spawn_mob(1, mob_id::ZOMBIE, 0, 0, 0, 0, 0, 0, 0, 0, 0);
    ext.register_entity(1, EntityKind::Mob(mob_id::ZOMBIE));
    ext.apply_metadata(
        1,
        &[
            MetadataEntry::new(0, MetadataValue::Byte((0x01 | 0x20) as i8)),
            MetadataEntry::new(2, MetadataValue::String("Mini Boss".into())),
            MetadataEntry::new(3, MetadataValue::Byte(1)),
            MetadataEntry::new(12, MetadataValue::Byte(1)),
        ],
    );
    ext.set_equipment(1, 0, Some(ItemStack::new(276, 1, 0)));

    // 2. Big Slime (size 4 -> 0.51000005 * 4)
    store.spawn_mob(2, mob_id::SLIME, 0, 0, 0, 0, 0, 0, 0, 0, 0);
    ext.register_entity(2, EntityKind::Mob(mob_id::SLIME));
    ext.apply_metadata(2, &[MetadataEntry::new(16, MetadataValue::Byte(4))]);

    // 3. Small non-marker ArmorStand keeps 1.8.9 full hitbox (0.5 x 1.975)
    store.spawn_object(3, OBJECT_ID_ARMOR_STAND, 0, 0, 0, 0, 0, 0, 0, 0);
    ext.register_entity(3, EntityKind::Object(OBJECT_ID_ARMOR_STAND));
    ext.apply_metadata(3, &[MetadataEntry::new(10, MetadataValue::Byte(0x01))]);

    ext.sync_to_entity_store(&mut store);

    let z = store.get(1).unwrap();
    assert!(z.burning);
    assert!(z.invisible);
    assert_eq!(z.custom_name.as_deref(), Some("Mini Boss"));
    assert!(z.custom_name_visible);
    assert!(z.is_baby);
    assert_eq!(z.held_item_id, 276);
    assert_eq!((z.width, z.height), (0.3, 0.975));

    let s = store.get(2).unwrap();
    assert!((s.width - 0.51000005 * 4.0).abs() < 1e-6);
    assert!((s.height - 0.51000005 * 4.0).abs() < 1e-6);

    let stand = store.get(3).unwrap();
    assert_eq!((stand.width, stand.height), (0.5, 1.975));
}

#[test]
fn decode_remaining_vanilla_189_mob_and_object_datawatchers() {
    let mut map = ExtendedEntityMap::new();
    let mut store = crate::EntityStore::new();

    // Pig saddle + NoAI
    map.register_entity(10, EntityKind::Mob(mob_id::PIG));
    map.apply_metadata(
        10,
        &[
            MetadataEntry::new(15, MetadataValue::Byte(1)),
            MetadataEntry::new(16, MetadataValue::Byte(1)),
        ],
    );
    assert!(map.state(10).unwrap().no_ai);
    assert!(map.state(10).unwrap().pig().unwrap().saddled);

    // Ocelot tameable + skin
    map.register_entity(11, EntityKind::Mob(mob_id::OCELOT));
    map.apply_metadata(
        11,
        &[
            MetadataEntry::new(16, MetadataValue::Byte(0x01 | 0x04)),
            MetadataEntry::new(17, MetadataValue::String("cat-owner".into())),
            MetadataEntry::new(18, MetadataValue::Byte(3)),
        ],
    );
    let cat = map.state(11).unwrap().ocelot().unwrap();
    assert!(cat.sitting && cat.tamed);
    assert_eq!(cat.owner.as_deref(), Some("cat-owner"));
    assert_eq!(cat.cat_type, 3);

    // Killer Bunny (rabbit_type = 99), Bat hanging, Blaze fire, Ghast attacking, Spider climbing, Witch, Golem, Wither
    map.register_entity(12, EntityKind::Mob(mob_id::RABBIT));
    map.apply_metadata(12, &[MetadataEntry::new(18, MetadataValue::Byte(99))]);
    assert_eq!(map.state(12).unwrap().rabbit().unwrap().rabbit_type, 99);

    map.register_entity(13, EntityKind::Mob(mob_id::WITHER));
    map.apply_metadata(
        13,
        &[
            MetadataEntry::new(17, MetadataValue::Int(5)),
            MetadataEntry::new(18, MetadataValue::Int(6)),
            MetadataEntry::new(19, MetadataValue::Int(7)),
            MetadataEntry::new(20, MetadataValue::Int(220)),
        ],
    );
    let wither = map.state(13).unwrap().wither().unwrap();
    assert_eq!(wither.watched_targets, [5, 6, 7]);
    assert_eq!(wither.invul_time, 220);

    // Arrow critical (Object 60, index 16)
    map.register_entity(14, EntityKind::Object(OBJECT_ID_ARROW));
    map.apply_metadata(14, &[MetadataEntry::new(16, MetadataValue::Byte(1))]);
    assert!(map.state(14).unwrap().arrow().unwrap().critical);

    // WitherSkull invulnerable (Object 66, index 10) propagates to TrackedEntity
    store.spawn_object(15, OBJECT_ID_WITHER_SKULL, 0, 0, 0, 0, 0, 0, 0, 0);
    map.register_entity(15, EntityKind::Object(OBJECT_ID_WITHER_SKULL));
    map.apply_metadata(15, &[MetadataEntry::new(10, MetadataValue::Byte(1))]);
    assert!(map.state(15).unwrap().wither_skull().unwrap().invulnerable);

    // Death status propagates is_dead to TrackedEntity so dead mobs are skipped by raycast
    store.spawn_mob(16, mob_id::ZOMBIE, 0, 0, 0, 0, 0, 0, 0, 0, 0);
    map.register_entity(16, EntityKind::Mob(mob_id::ZOMBIE));
    assert_eq!(map.apply_status(16, 3), EntityStatusEvent::Death);

    // Firework explode status (17)
    assert_eq!(
        EntityStatusEvent::from_status_byte(17),
        EntityStatusEvent::FireworkExplode
    );

    map.sync_to_entity_store(&mut store);
    assert!(store.get(15).unwrap().wither_skull_invulnerable);
    assert!(store.get(16).unwrap().is_dead);
    assert!(!store.get(16).unwrap().can_be_collided_with());
}

#[test]
fn wave_1c_player_skin_default_and_all_s19_status_codes() {
    assert_eq!(PlayerMetadata::default().skin_parts, 0);

    let codes: &[(i8, EntityStatusEvent)] = &[
        (1, EntityStatusEvent::RabbitJump),
        (11, EntityStatusEvent::IronGolemRose),
        (12, EntityStatusEvent::VillagerHearts),
        (13, EntityStatusEvent::VillagerAngry),
        (14, EntityStatusEvent::VillagerHappy),
        (15, EntityStatusEvent::WitchMagic),
        (16, EntityStatusEvent::ZombieCure),
        (19, EntityStatusEvent::SquidResetRotation),
        (21, EntityStatusEvent::GuardianAttackSound),
        (22, EntityStatusEvent::ReducedDebugOn),
        (23, EntityStatusEvent::ReducedDebugOff),
        (24, EntityStatusEvent::OpLevel(0)),
        (25, EntityStatusEvent::OpLevel(1)),
        (26, EntityStatusEvent::OpLevel(2)),
        (27, EntityStatusEvent::OpLevel(3)),
        (28, EntityStatusEvent::OpLevel(4)),
    ];
    for &(byte, expected) in codes {
        let decoded = EntityStatusEvent::from_status_byte(byte);
        assert_eq!(decoded, expected);
        assert_eq!(decoded.to_status_byte(), byte as u8);
    }
}

#[test]
fn decode_horse_datawatcher_fields_and_smooth_animation_timers() {
    let mut map = ExtendedEntityMap::new();
    map.register_entity(77, EntityKind::Mob(mob_id::HORSE));
    map.apply_metadata(
        77,
        &[
            // tamed(0x02) | saddled(0x04) | chest(0x08) | bred(0x10) | rearing(0x40) | mouth_open(0x80)
            MetadataEntry::new(16, MetadataValue::Int(0x02 | 0x04 | 0x08 | 0x10 | 0x40 | 0x80)),
            MetadataEntry::new(19, MetadataValue::Byte(2)), // Mule
            MetadataEntry::new(20, MetadataValue::Int(3 | (4 << 8))), // brown + black dots
            MetadataEntry::new(22, MetadataValue::Int(3)), // Diamond armor
        ],
    );

    let horse = map.horse(77).expect("horse metadata present");
    assert!(horse.is_tamed());
    assert!(horse.is_saddled());
    assert!(horse.has_chest());
    assert!(horse.is_bred());
    assert!(!horse.is_eating());
    assert!(horse.is_rearing());
    assert!(horse.is_mouth_open());
    assert_eq!(horse.horse_type, HorseType::Mule);
    assert_eq!(horse.horse_type_id(), 2);
    assert!(horse.is_donkey_or_mule());
    assert!(!horse.is_undead());
    assert_eq!(horse.coat_color(), 3);
    assert_eq!(horse.markings(), 4);
    assert_eq!(horse.armor, HorseArmor::Diamond);
    assert_eq!(horse.armor_id(), 3);

    // Smooth rearing & mouth openness ramp up on ticks
    map.tick_all();
    let st = map.state(77).unwrap();
    assert!(st.horse_rearing_amount(1.0) > 0.4);
    assert!(st.horse_rearing_amount(0.5) < st.horse_rearing_amount(1.0));
    assert!(st.horse_mouth_openness(1.0) > 0.7);
}

#[test]
fn elder_guardian_effective_scale_matches_vanilla_2_35() {
    let mut map = ExtendedEntityMap::new();
    map.register_entity(680, EntityKind::Mob(mob_id::GUARDIAN));
    assert!((map.state(680).unwrap().effective_scale() - 1.0).abs() < 1e-6);
    map.apply_metadata(680, &[MetadataEntry::new(16, MetadataValue::Int(0x04))]);
    assert!(map.state(680).unwrap().guardian().unwrap().is_elder());
    assert!((map.state(680).unwrap().effective_scale() - 2.35).abs() < 1e-6);
}

#[test]
fn s19_opcodes_1_10_19_drive_rabbit_sheep_tnt_minecart_and_squid_timers() {
    let mut map = ExtendedEntityMap::new();
    // Opcode 1: EntityRabbit jump arc
    map.register_entity(101, EntityKind::Mob(mob_id::RABBIT));
    assert_eq!(map.apply_status(101, 1), EntityStatusEvent::RabbitJump);
    assert_eq!(map.state(101).unwrap().rabbit_jump_duration, 10);
    assert!((map.state(101).unwrap().rabbit_jump_completion(0.5) - 0.05).abs() < 1e-5);
    for _ in 0..11 {
        map.tick_all();
    }
    assert_eq!(map.state(101).unwrap().rabbit_jump_duration, 0);

    // Opcode 10 on Sheep: sheepTimer = 40 -> head dip & chew pose
    map.register_entity(91, EntityKind::Mob(mob_id::SHEEP));
    assert_eq!(map.apply_status(91, 10), EntityStatusEvent::SheepEatGrass);
    assert_eq!(map.state(91).unwrap().sheep_eat_timer, 40);
    for _ in 0..10 {
        map.tick_all();
    }
    let (y_drop, pitch_rad) = map.state(91).unwrap().sheep_eat_head_pose(0.0).unwrap();
    assert!((y_drop - 1.0).abs() < 1e-5);
    assert!(pitch_rad > 0.4);

    // Opcode 10 on MinecartTNT: minecart_tnt_fuse = 80
    map.register_entity(10, EntityKind::Object(OBJECT_ID_MINECART));
    assert_eq!(map.apply_status(10, 10), EntityStatusEvent::SheepEatGrass);
    assert_eq!(map.state(10).unwrap().minecart_tnt_fuse, 80);
    map.tick_all();
    assert_eq!(map.state(10).unwrap().minecart_tnt_fuse, 79);

    // Opcode 19 on Squid: resets squidRotation to 0.0
    map.register_entity(94, EntityKind::Mob(mob_id::SQUID));
    for _ in 0..5 {
        map.tick_all();
    }
    assert!(map.state(94).unwrap().squid_rotation > 0.5);
    assert_eq!(map.apply_status(94, 19), EntityStatusEvent::SquidResetRotation);
    assert_eq!(map.state(94).unwrap().squid_rotation, 0.0);
    assert!(map.state(94).unwrap().squid_tentacle_angle(1.0).abs() < 1e-5);
}

#[test]
fn squid_client_pitch_yaw_tentacles_and_beached_flop() {
    let mut st = EntityExtendedState::for_kind(EntityKind::Mob(mob_id::SQUID));
    assert!(!st.squid_initialized);

    // First underwater tick initializes Java LCG rotation velocity in [0.1, 0.2]
    let yaw1 = st.tick_squid_client(42, true, 0.2, 0.1, 0.0, 0.0);
    assert!(st.squid_initialized);
    assert!(
        (0.1..=0.2).contains(&st.squid_rotation_velocity),
        "vel = {}",
        st.squid_rotation_velocity
    );
    // Moving along +X -> atan2(0.2, 0.0) = +90° -> target_yaw = -90° -> 10% step = -9.0°
    assert!((yaw1 - -9.0).abs() < 1e-3, "yaw1 = {yaw1}");
    // Pitch moves toward -atan2(0.2, 0.1) deg (~ -63.435°), 10% step = ~ -6.3435°
    let expected_pitch1 = -((0.2_f64.atan2(0.1) as f32) * 180.0 / std::f32::consts::PI) * 0.1;
    assert!((st.squid_pitch - expected_pitch1).abs() < 1e-3);
    assert!((st.squid_pitch_deg(0.5) - expected_pitch1 * 0.5).abs() < 1e-3);
    assert!(st.squid_tentacle_angle(1.0) > 0.0);

    // Verify tick() does NOT double-advance squid_rotation once squid_initialized is true
    let rot_before = st.squid_rotation;
    st.tick();
    assert_eq!(st.squid_rotation, rot_before);

    // Run through full stroke past f > 0.75 so field_70871_bb hits 1.0 and squid_yaw spins
    let mut yaw = yaw1;
    for _ in 0..30 {
        yaw = st.tick_squid_client(42, true, 0.2, 0.1, 0.0, yaw);
    }
    assert!(st.squid_yaw > 0.0);
    assert!(st.squid_yaw_deg(0.5) > 0.0);
    // Eventually clamps to TAU until S19(19) resets it
    for _ in 0..50 {
        yaw = st.tick_squid_client(42, true, 0.0, 0.0, 0.0, yaw);
    }
    assert!((st.squid_rotation - std::f32::consts::TAU).abs() < 1e-5);
    assert_eq!(st.squid_tentacle_angle(1.0), 0.0);
    // Zero velocity keeps yaw steady and damps pitch toward 0
    let yaw_hold = st.tick_squid_client(42, true, 0.0, 0.0, 0.0, yaw);
    assert_eq!(yaw_hold, yaw);

    // S19(19) resets squid_rotation to 0.0; beached (!in_water) flops tentacles & pitches to -90°
    st.apply_status_event(EntityStatusEvent::SquidResetRotation);
    assert_eq!(st.squid_rotation, 0.0);
    let pitch_before_beach = st.squid_pitch;
    let yaw_beached = st.tick_squid_client(42, false, 0.0, -0.1, 0.0, yaw_hold);
    assert_eq!(yaw_beached, yaw_hold);
    assert!(st.squid_pitch < pitch_before_beach);
    assert!(st.squid_tentacle_angle > 0.0);
    for _ in 0..200 {
        st.tick_squid_client(42, false, 0.0, 0.0, 0.0, yaw_beached);
    }
    assert!((st.squid_pitch - -90.0).abs() < 2.0);
}

#[test]
fn chicken_airborne_only_wing_flap_and_smooth_landing_fold() {
    let mut st = EntityExtendedState::for_kind(EntityKind::Mob(mob_id::CHICKEN));
    assert_eq!(st.chicken_wing_rot_delta, 1.0);

    // Grounded: dest_pos stays clamped to 0.0 -> wings stay completely folded
    for _ in 0..10 {
        st.tick_chicken_wings(true);
        assert_eq!(st.chicken_dest_pos, 0.0);
        assert_eq!(st.chicken_wing_flap(0.5), 0.0);
        assert_eq!(st.chicken_wing_flap(1.0), 0.0);
    }
    assert!(st.chicken_wing_rot_delta < 0.5);

    // Airborne: dest_pos snaps to 1.0, wing_rot_delta resets to 1.0 -> 0.9, wings actively flap
    st.tick_chicken_wings(false);
    assert_eq!(st.chicken_dest_pos, 1.0);
    assert!((st.chicken_wing_rot_delta - 0.9).abs() < 1e-6);
    assert!(st.chicken_wing_flap(1.0) > 0.0);

    // Landing: dest_pos decays smoothly 1.0 -> 0.7 -> 0.4 -> 0.1 -> 0.0
    st.tick_chicken_wings(true);
    assert!((st.chicken_dest_pos - 0.7).abs() < 1e-5);
    st.tick_chicken_wings(true);
    assert!((st.chicken_dest_pos - 0.4).abs() < 1e-5);
    st.tick_chicken_wings(true);
    assert!((st.chicken_dest_pos - 0.1).abs() < 1e-5);
    st.tick_chicken_wings(true);
    assert_eq!(st.chicken_dest_pos, 0.0);
    assert_eq!(st.chicken_wing_flap(1.0), 0.0);
}

#[test]
fn guardian_tail_spikes_beam_charge_and_dry_land_flop() {
    let mut st = EntityExtendedState::for_kind(EntityKind::Mob(mob_id::GUARDIAN));

    // Idle in water: tail speed eases toward 0.125, spikes extend toward 1.0, no flop sound
    let flop = st.tick_guardian_client(68, true, false);
    assert!(!flop);
    assert!(st.guardian_initialized);
    assert!((st.guardian_tail_speed - 0.025).abs() < 1e-5);
    assert!((st.guardian_spikes_anim - 0.06).abs() < 1e-5);
    assert!(st.guardian_tail_animation(0.5) > 0.0);
    assert!(st.guardian_spikes_animation(1.0) > 0.0);

    // Enable swimming/retracting spikes (DW 16 bit 0x02): tail bursts to 4.0, spikes retract
    st.apply_metadata(&[MetadataEntry::new(16, MetadataValue::Int(0x02))]);
    assert!(!st.tick_guardian_client(68, true, false));
    assert_eq!(st.guardian_tail_speed, 4.0);
    assert!(st.guardian_spikes_anim < 0.06);
    // Subsequent swimming tick decays tail speed from 4.0 toward 0.5
    assert!(!st.tick_guardian_client(68, true, false));
    assert!((st.guardian_tail_speed - (4.0 + (0.5 - 4.0) * 0.1)).abs() < 1e-5);

    // Normal guardian laser beam charge divides by 80.0
    st.apply_metadata(&[MetadataEntry::new(17, MetadataValue::Int(999))]);
    assert_eq!(st.guardian_attack_time, 0);
    for _ in 0..40 {
        st.tick_guardian_client(68, true, false);
    }
    assert_eq!(st.guardian_attack_time, 40);
    assert!((st.guardian_attack_scale(0.0) - 0.5).abs() < 1e-5);
    for _ in 0..60 {
        st.tick_guardian_client(68, true, false);
    }
    assert_eq!(st.guardian_attack_time, 80);
    assert!((st.guardian_attack_scale(0.0) - 1.0).abs() < 1e-5);

    // Retargeting DW 17 resets guardian_attack_time to 0; Elder Guardian divides by 60.0
    st.apply_metadata(&[
        MetadataEntry::new(16, MetadataValue::Int(0x04)),
        MetadataEntry::new(17, MetadataValue::Int(1000)),
    ]);
    assert_eq!(st.guardian_attack_time, 0);
    for _ in 0..30 {
        st.tick_guardian_client(68, true, false);
    }
    assert_eq!(st.guardian_attack_time, 30);
    assert!((st.guardian_attack_scale(0.0) - 0.5).abs() < 1e-5);
    for _ in 0..40 {
        st.tick_guardian_client(68, true, false);
    }
    assert_eq!(st.guardian_attack_time, 60);

    // Dry land: tail speed = 2.0, flop returns true on ground unless silent
    assert!(!st.tick_guardian_client(68, false, false));
    assert_eq!(st.guardian_tail_speed, 2.0);
    assert!(st.tick_guardian_client(68, false, true));
    st.silent = true;
    assert!(!st.tick_guardian_client(68, false, true));
}

#[test]
fn wolf_wet_shading_and_shake_angle_lifecycle() {
    let mut st = EntityExtendedState::for_kind(EntityKind::Mob(mob_id::WOLF));
    // Dry wolf has shading 1.0 and zero shake angle
    assert!(!st.wolf_is_wet);
    assert_eq!(st.wolf_wet_shading(0.5), 1.0);
    assert_eq!(st.wolf_shake_angle(0.5, 0.0), 0.0);

    // Entering water sets wolf_is_wet = true, shading drops to 0.75
    st.tick_wolf_wet(true);
    assert!(st.wolf_is_wet);
    assert!(!st.wolf_is_shaking);
    assert!((st.wolf_wet_shading(0.0) - 0.75).abs() < 1e-6);

    // Leaving water starts shake-dry cycle; verify calling tick() alongside does not double-tick
    st.tick_wolf_wet(false);
    st.tick();
    assert!(st.wolf_is_wet);
    assert!(st.wolf_is_shaking);
    assert!((st.wolf_time_shaking - 0.05).abs() < 1e-6);

    // Mid-shake: shading smoothly brightens from 0.75 -> 1.0, shake angle matches vanilla formula
    for _ in 0..15 {
        st.tick_wolf_wet(false);
        st.tick();
    }
    let shading_mid = st.wolf_wet_shading(0.5);
    assert!(shading_mid > 0.80 && shading_mid < 0.90, "mid shading = {shading_mid}");
    let t_mid = st.wolf_prev_time_shaking
        + (st.wolf_time_shaking - st.wolf_prev_time_shaking) * 0.5;
    let f_body = ((t_mid - 0.16) / 1.8).clamp(0.0, 1.0);
    let expected_angle = (f_body * std::f32::consts::PI).sin()
        * (f_body * std::f32::consts::PI * 11.0).sin()
        * 0.15
        * std::f32::consts::PI;
    assert!((st.wolf_shake_angle(0.5, -0.16) - expected_angle).abs() < 1e-6);

    // Complete the full 2.0s (41 ticks total) shake cycle -> wolf dries off cleanly
    for _ in 0..30 {
        st.tick_wolf_wet(false);
        st.tick();
    }
    assert!(!st.wolf_is_wet);
    assert!(!st.wolf_is_shaking);
    assert_eq!(st.wolf_wet_shading(0.5), 1.0);
}

#[test]
fn horse_tail_swish_lcg_and_prev_rearing_amount() {
    let mut map = ExtendedEntityMap::new();
    map.register_entity(500, EntityKind::Mob(mob_id::HORSE));
    map.apply_metadata(500, &[MetadataEntry::new(16, MetadataValue::Int(0x40))]); // rearing

    assert_eq!(map.state(500).unwrap().horse_prev_rearing_amount(), 0.0);
    map.tick_all();
    let after_1 = map.state(500).unwrap().horse_rearing_amount;
    assert!(after_1 > 0.4);
    assert_eq!(map.state(500).unwrap().horse_prev_rearing_amount(), 0.0);
    map.tick_all();
    assert!((map.state(500).unwrap().horse_prev_rearing_amount() - after_1).abs() < 1e-6);

    // Over 1000 ticks, deterministic 1/200 LCG triggers tail swish at least once,
    // and each swish lasts exactly 8 ticks (counter 1..=8 then back to 0).
    let mut swish_starts = 0u32;
    let mut swish_len = 0u32;
    let mut was_swishing = map.state(500).unwrap().horse_tail_swishing();
    for _ in 0..1000 {
        map.tick_all();
        let swishing = map.state(500).unwrap().horse_tail_swishing();
        if swishing && !was_swishing {
            swish_starts += 1;
            swish_len = 1;
        } else if swishing {
            swish_len += 1;
        } else if was_swishing {
            assert_eq!(swish_len, 8, "horse tail swish must last exactly 8 ticks");
            swish_len = 0;
        }
        was_swishing = swishing;
    }
    assert!(swish_starts >= 1, "horse tail swish should trigger via 1/200 LCG");
}
