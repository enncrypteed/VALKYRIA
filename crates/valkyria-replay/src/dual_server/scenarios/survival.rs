use super::*;

/// Exercise damage, combat, eating, tool wear and respawning.
pub fn survival_lockstep_actions() -> Vec<LockstepAction> {
    let diamond_sword = ItemStack::new(276, 1, 0);
    let golden_apple_2 = ItemStack::new(322, 2, 0);
    let iron_pickaxe = ItemStack::new(257, 1, 0);

    let mut actions = vec![
        walk_to([0.0, 0.0, 0.0]),
        // Seed deterministic survival kit in hotbar while in Creative
        creative_slot(36, Some(diamond_sword)),
        creative_slot(37, Some(golden_apple_2.clone())),
        creative_slot(38, Some(iron_pickaxe)),
        creative_slot(39, None),
        LockstepAction::Packet(ClientPacket::HeldItemChange(0)),
        LockstepAction::StepTicks(2),
        check_slots("survival_kit_ready", &[36, 37, 38, 39]),
    ];

    // Prepare flat floor pad, clear spawn cell `(0, 0..=1, 0)` BEFORE replacing `(0, -1, 0)` so
    // vanilla Tall Grass/Flowers at a random spawn tile never emit a stray leading `0` S23 diff,
    // clear headroom column `(0, 2..=6, 0)` against random tree canopies, and place Stone at `(1, 0, 0)`.
    prepare_station_cell(&mut actions, 0, 0, "stonebrick", 2);
    for dy in 2..=6 {
        prepare_clean_cell(&mut actions, 0, dy, 0);
    }
    prepare_station_cell(&mut actions, 1, 0, "stonebrick", 1);
    prepare_station_cell(&mut actions, 0, 1, "stonebrick", 1);
    prepare_station_cell(&mut actions, 1, 1, "stonebrick", 1);
    actions.push(set_block([1, 0, 0], "stone"));
    actions.push(LockstepAction::StepTicks(2));

    // Ascend smoothly while still in Creative (gamemode 1), then switch to Survival & Easy and fall 5 blocks
    for step_y in [1.0, 2.0, 3.0, 4.0, 5.0] {
        actions.push(LockstepAction::MoveRelative {
            dx: 0.0,
            dy: step_y,
            dz: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
        });
    }
    actions.push(LockstepAction::Packet(ClientPacket::ChatMessage(
        "/difficulty 1".to_owned(),
    )));
    actions.push(LockstepAction::Packet(ClientPacket::ChatMessage(
        "/gamemode 0".to_owned(),
    )));
    actions.push(LockstepAction::StepTicks(3));

    for (fall_y, on_ground) in [
        (4.5, false),
        (3.8, false),
        (3.0, false),
        (2.1, false),
        (1.1, false),
        (0.0, true),
    ] {
        actions.push(LockstepAction::MoveRelative {
            dx: 0.0,
            dy: fall_y,
            dz: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            on_ground,
        });
    }
    actions.push(LockstepAction::StepTicks(2));

    // Combat 1: Summon Pig (mob_type 90, 10 HP, NoAI so it stays in melee & XP-pickup range) and kill in 2 hits
    actions.push(LockstepAction::Packet(ClientPacket::HeldItemChange(0)));
    actions.push(LockstepAction::SummonRelative {
        entity: "Pig".to_owned(),
        dx: 0.4,
        dy: 0.0,
        dz: 0.6,
        nbt: Some("{NoAI:1b}".to_owned()),
    });
    actions.push(LockstepAction::StepTicks(2));
    actions.push(LockstepAction::UseLastSpawnedMob {
        mob_type: Some(90),
        action: 1,
    });
    actions.push(LockstepAction::StepTicks(12));
    actions.push(LockstepAction::UseLastSpawnedMob {
        mob_type: Some(90),
        action: 1,
    });
    actions.push(LockstepAction::StepTicks(26));

    // Combat 2: Summon Zombie (mob_type 54, 10 HP, NoAI) and kill in 2 hits -> S12 + S19(2/3) + S1F XP
    actions.push(LockstepAction::SummonRelative {
        entity: "Zombie".to_owned(),
        dx: 0.4,
        dy: 0.0,
        dz: 0.6,
        nbt: Some("{HealF:10.0f,Health:10s,NoAI:1b}".to_owned()),
    });
    actions.push(LockstepAction::StepTicks(2));
    actions.push(LockstepAction::UseLastSpawnedMob {
        mob_type: Some(54),
        action: 1,
    });
    actions.push(LockstepAction::StepTicks(12));
    actions.push(LockstepAction::UseLastSpawnedMob {
        mob_type: Some(54),
        action: 1,
    });
    actions.push(LockstepAction::StepTicks(26));

    // Eat Golden Apple (always edible -> 32 ticks -> S19 status=9, S06 UpdateHealth, S2F count 2 -> 1)
    actions.push(LockstepAction::Packet(ClientPacket::HeldItemChange(1)));
    actions.push(use_item_in_air(golden_apple_2));
    actions.push(LockstepAction::StepTicks(35));
    actions.push(check_slots("survival_after_eat", &[37]));

    // Tool mining: mine Stone (1) at (1, 0, 0) with Iron Pickaxe (257) in hotbar slot 2 (slot 38)
    actions.push(LockstepAction::Packet(ClientPacket::HeldItemChange(2)));
    actions.push(LockstepAction::DigBlockRelative {
        status: 0,
        dx: 1,
        dy: 0,
        dz: 0,
        face: 1,
    });
    actions.push(LockstepAction::StepTicks(14));
    actions.push(LockstepAction::DigBlockRelative {
        status: 2,
        dx: 1,
        dy: 0,
        dz: 0,
        face: 1,
    });
    actions.push(LockstepAction::StepTicks(4));
    actions.push(check_slots("survival_after_tool_mine", &[38]));

    // /kill + C16 ClientStatus(0) PerformRespawn
    actions.push(LockstepAction::Packet(ClientPacket::ChatMessage(
        "/kill".to_owned(),
    )));
    actions.push(LockstepAction::StepTicks(4));
    actions.push(LockstepAction::Packet(ClientPacket::ClientStatus(0)));
    actions.push(LockstepAction::StepTicks(6));
    actions.push(LockstepAction::Packet(ClientPacket::ChatMessage(
        "/gamemode 1".to_owned(),
    )));
    actions.push(LockstepAction::Packet(ClientPacket::ChatMessage(
        "/difficulty 0".to_owned(),
    )));
    actions.push(LockstepAction::StepTicks(3));
    actions
}
