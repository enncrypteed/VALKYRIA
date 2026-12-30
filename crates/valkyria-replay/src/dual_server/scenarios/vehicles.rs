use super::*;

/// Exercise entity interactions and mount and dismount packets.
pub fn entities_vehicles_lockstep_actions() -> Vec<LockstepAction> {
    let wheat_4 = ItemStack::new(296, 4, 0);
    let bow_1 = ItemStack::new(261, 1, 0);
    let arrow_8 = ItemStack::new(262, 8, 0);
    let fishing_rod_1 = ItemStack::new(346, 1, 0);

    let mut actions = vec![
        walk_to([0.0, 0.0, 0.0]),
        LockstepAction::Packet(ClientPacket::ChatMessage("/difficulty 1".to_owned())),
        creative_slot(36, Some(wheat_4)),
        creative_slot(37, None),
        creative_slot(38, Some(bow_1.clone())),
        creative_slot(39, Some(arrow_8)),
        creative_slot(40, Some(fishing_rod_1.clone())),
        LockstepAction::StepTicks(2),
        check_slots("entities_kit_ready", &[36, 37, 38, 39, 40]),
    ];

    // Prepare flat stonebrick pad & open air for Horse, North-South Minecart rail, and Lightning Pig
    for (dx, dz) in [(2, 0), (0, 2), (0, 3), (-2, 0)] {
        prepare_station_cell(&mut actions, dx, dz, "stonebrick", 2);
    }

    // 1. Summon Horse (`EntityHorse`, mob_type=100, NoAI so it stays on pad), feed Wheat, mount, and dismount via C0C
    actions.extend([
        LockstepAction::SummonRelative {
            entity: "EntityHorse".to_owned(),
            dx: 2.0,
            dy: 0.0,
            dz: 0.0,
            nbt: Some("{NoAI:1b}".to_owned()),
        },
        LockstepAction::StepTicks(2),
        LockstepAction::Packet(ClientPacket::HeldItemChange(0)), // Wheat
        LockstepAction::UseLastSpawnedMob {
            mob_type: Some(100),
            action: 0,
        },
        LockstepAction::StepTicks(2),
        LockstepAction::Packet(ClientPacket::HeldItemChange(1)), // empty hand
        LockstepAction::UseLastSpawnedMob {
            mob_type: Some(100),
            action: 0,
        },
        LockstepAction::StepTicks(2),
        LockstepAction::Packet(ClientPacket::SteerVehicle {
            sideways: 0.0,
            forward: 0.0,
            flags: 2, // unmount (sneak)
        }),
        LockstepAction::StepTicks(2),
        LockstepAction::Packet(ClientPacket::SteerVehicle {
            sideways: 0.0,
            forward: 0.0,
            flags: 0, // release sneak so subsequent Minecart mount stays mounted
        }),
        LockstepAction::StepTicks(1),
        walk_to([0.0, 0.0, 0.0]),
    ]);

    // 2. Place North-South Rail (meta=0, state 1056) + summon Minecart (`MinecartRideable`, obj_type=10),
    //    mount, steer (`C0C`), unmount (`C0C`). North-South rails avoid vanilla `BlockRailBase.onBlockAdded`
    //    defaulting a lone first rail to NORTH_SOUTH (1056) before reorienting to EAST_WEST (1057).
    actions.extend([
        set_block([0, 0, 2], "rail 0"),
        set_block([0, 0, 3], "rail 0"),
        LockstepAction::SummonRelative {
            entity: "MinecartRideable".to_owned(),
            dx: 0.0,
            dy: 0.2,
            dz: 2.0,
            nbt: None,
        },
        LockstepAction::StepTicks(2),
        LockstepAction::Packet(ClientPacket::HeldItemChange(1)), // empty hand
        LockstepAction::UseLastSpawnedObject {
            obj_type: Some(10),
            action: 0,
        },
        LockstepAction::StepTicks(2),
        LockstepAction::Packet(ClientPacket::SteerVehicle {
            sideways: 0.0,
            forward: 1.0,
            flags: 0,
        }),
        LockstepAction::StepTicks(4),
        LockstepAction::Packet(ClientPacket::SteerVehicle {
            sideways: 0.0,
            forward: 0.0,
            flags: 2, // unmount (sneak)
        }),
        LockstepAction::StepTicks(2),
        LockstepAction::Packet(ClientPacket::SteerVehicle {
            sideways: 0.0,
            forward: 0.0,
            flags: 0, // release sneak
        }),
        LockstepAction::StepTicks(1),
    ]);

    // 3. Bow draw (`C08 face=-1`) -> 12 ticks -> release (`C07 status=5`) -> spawns Arrow (`S0E obj_type=60`)
    actions.extend([
        LockstepAction::MoveRelative {
            dx: 0.0,
            dy: 0.0,
            dz: 0.0,
            yaw: 0.0,
            pitch: -15.0,
            on_ground: true,
        },
        LockstepAction::Packet(ClientPacket::HeldItemChange(2)), // Bow
        use_item_in_air(bow_1),
        LockstepAction::StepTicks(12),
        LockstepAction::Packet(ClientPacket::PlayerDigging {
            status: 5,
            pos: BlockPos::new(0, 0, 0),
            face: 0,
        }),
        LockstepAction::StepTicks(4),
    ]);

    // 4. Fishing Rod (`346`) cast & reel (`C08 face=-1` x2) -> spawns & destroys FishHook (`S0E obj_type=90`)
    actions.extend([
        LockstepAction::Packet(ClientPacket::HeldItemChange(4)), // Fishing Rod
        use_item_in_air(fishing_rod_1.clone()),
        LockstepAction::StepTicks(6),
        use_item_in_air(fishing_rod_1),
        LockstepAction::StepTicks(3),
    ]);

    // 5. Lightning conversion: `/summon Pig` (NoAI so it stays at strike coords) + `/summon LightningBolt` -> PigZombie (`mob_type=57`)
    actions.extend([
        LockstepAction::SummonRelative {
            entity: "Pig".to_owned(),
            dx: -2.0,
            dy: 0.0,
            dz: 0.0,
            nbt: Some("{NoAI:1b}".to_owned()),
        },
        LockstepAction::StepTicks(2),
        LockstepAction::SummonRelative {
            entity: "LightningBolt".to_owned(),
            dx: -2.0,
            dy: 0.0,
            dz: 0.0,
            nbt: None,
        },
        LockstepAction::StepTicks(4),
        LockstepAction::Packet(ClientPacket::ChatMessage("/difficulty 0".to_owned())),
        LockstepAction::StepTicks(2),
    ]);

    actions
}
