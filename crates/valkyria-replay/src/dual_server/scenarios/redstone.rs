use super::*;

/// Compare block transitions after redstone, piston and world updates.
pub fn redstone_world_lockstep_actions() -> Vec<LockstepAction> {
    let lever_4 = ItemStack::new(69, 4, 0);
    let redstone_16 = ItemStack::new(331, 16, 0);
    let piston_2 = ItemStack::new(33, 2, 0);
    let door_2 = ItemStack::new(324, 2, 0);
    let tnt_2 = ItemStack::new(46, 2, 0);
    let sign_2 = ItemStack::new(323, 2, 0);
    let banner_2 = ItemStack::new(425, 2, 15);
    let skull_2 = ItemStack::new(397, 2, 0);
    let item_frame_2 = ItemStack::new(389, 2, 0);
    let diamond_1 = ItemStack::new(264, 1, 0);

    let mut actions = vec![
        walk_to([0.0, 0.0, 0.0]),
        creative_slot(36, Some(lever_4.clone())),
        creative_slot(37, Some(redstone_16.clone())),
        creative_slot(38, Some(piston_2.clone())),
        creative_slot(39, Some(door_2.clone())),
        creative_slot(40, Some(tnt_2.clone())),
        creative_slot(41, Some(sign_2.clone())),
        creative_slot(42, Some(banner_2.clone())),
        creative_slot(43, Some(item_frame_2.clone())),
        creative_slot(44, Some(diamond_1.clone())),
        LockstepAction::StepTicks(2),
        check_slots("redstone_kit_ready", &[36, 37, 38, 39, 40, 41, 42, 43, 44]),
    ];

    // 1. Prepare Circuit 1: Lever(1,0,0) -> Wire(2,0,0) -> Piston(3,0,0 -> extends to 4,0,0) & Oak Door(1,0,-1)
    //    Placing the Oak Door directly North of Lever(1,0,0) ensures vanilla directional Redstone Wire
    //    at (2,0,0) points straight East into Piston(3,0,0) while Lever(1,0,0) powers BOTH Wire and Door!
    for (dx, dz) in [(1, 0), (2, 0), (3, 0), (4, 0), (1, -1)] {
        prepare_station_cell(&mut actions, dx, dz, "stonebrick", 2);
    }
    actions.extend([
        LockstepAction::WatchRelBlock { dx: 4, dy: 0, dz: 0 },
        LockstepAction::WatchRelBlock { dx: 1, dy: 1, dz: -1 },
        LockstepAction::Packet(ClientPacket::HeldItemChange(0)), // Lever
        use_top([1, -1, 0], Some(lever_4.clone())),
        LockstepAction::Packet(ClientPacket::HeldItemChange(1)), // Redstone
        use_top([2, -1, 0], Some(redstone_16.clone())),
        // Look West (yaw=90) so Piston placed at (3,0,0) faces East (+X) into (4,0,0)
        LockstepAction::MoveRelative {
            dx: 0.0,
            dy: 0.0,
            dz: 0.0,
            yaw: 90.0,
            pitch: 0.0,
            on_ground: true,
        },
        LockstepAction::Packet(ClientPacket::HeldItemChange(2)), // Piston
        use_top([3, -1, 0], Some(piston_2)),
        walk_to([0.0, 0.0, 0.0]),
        LockstepAction::Packet(ClientPacket::HeldItemChange(3)), // Oak Door
        use_top([1, -1, -1], Some(door_2)),
        LockstepAction::StepTicks(2),
        // Toggle Lever ON -> Wire powers -> Piston extends & Door opens
        LockstepAction::Packet(ClientPacket::HeldItemChange(8)), // non-placeable Diamond
        use_top([1, 0, 0], Some(diamond_1.clone())),
        LockstepAction::StepTicks(5),
        // Toggle Lever OFF -> Wire unpowers -> Piston retracts & Door closes
        use_top([1, 0, 0], Some(diamond_1.clone())),
        LockstepAction::StepTicks(5),
    ]);

    // 2. Sign (C12 -> S33) + Banner (S35 action 6) + Skull (S35 action 4)
    for (dx, dz) in [(-2, 0), (-2, 1), (-2, -1)] {
        prepare_station_cell(&mut actions, dx, dz, "stonebrick", 2);
    }
    actions.extend([
        LockstepAction::Packet(ClientPacket::HeldItemChange(5)), // Sign (323)
        use_top([-2, -1, 0], Some(sign_2)),
        LockstepAction::StepTicks(2),
        LockstepAction::UpdateSignRelative {
            dx: -2,
            dy: 0,
            dz: 0,
            lines_json: [
                r#"{"text":"VALKYRIA"}"#.to_owned(),
                r#"{"text":"Lockstep"}"#.to_owned(),
                r#"{"text":"Wave 7-B"}"#.to_owned(),
                r#"{"text":"1.8.9"}"#.to_owned(),
            ],
        },
        LockstepAction::Packet(ClientPacket::HeldItemChange(6)), // Banner (425 -> S35 action 6)
        use_top([-2, -1, 1], Some(banner_2)),
        // Swap slot 42 to Skull (397 -> S35 action 4) and place at (-2, 0, -1)
        creative_slot(42, Some(skull_2.clone())),
        use_top([-2, -1, -1], Some(skull_2)),
        LockstepAction::StepTicks(2),
    ]);

    // 3. Item Frame (389) on North face (face=2) of stonebrick support wall at (0, 0, 2) -> hangs at (0, 0, 1)
    prepare_station_cell(&mut actions, 0, 1, "stonebrick", 1);
    prepare_station_cell(&mut actions, 0, 2, "stonebrick", 1);
    actions.extend([
        set_block([0, 0, 2], "stonebrick"),
        LockstepAction::Packet(ClientPacket::HeldItemChange(7)), // Item Frame (389)
        LockstepAction::PlaceBlockRelative {
            dx: 0,
            dy: 0,
            dz: 2,
            face: 2, // North (-Z) -> hangs at (0, 0, 1)
            held_item: Some(item_frame_2),
        },
        LockstepAction::StepTicks(2),
        LockstepAction::Packet(ClientPacket::HeldItemChange(8)), // Diamond (264)
        LockstepAction::UseLastSpawnedObject {
            obj_type: Some(71),
            action: 0,
        },
        LockstepAction::UseLastSpawnedObject {
            obj_type: Some(71),
            action: 0,
        },
        LockstepAction::StepTicks(2),
    ]);

    // 4. Circuit 2: Sealed 3x3x3 Obsidian blast vault around TNT(0,0,-4) ignited through the Obsidian
    //    roof (0,1,-4) by Lever(0,2,-3) -> Redstone Wire(0,2,-4) -> strong-powers Obsidian(0,1,-4) ->
    //    TNT(0,0,-4) ignites (`736 -> 0`) -> PrimedTnt (obj 50) + S27 Explosion with zero collateral damage!
    for step_z in [-0.25, -0.5, -0.75, -1.0] {
        actions.push(LockstepAction::MoveRelative {
            dx: 0.0,
            dy: 0.0,
            dz: step_z,
            yaw: 180.0,
            pitch: 0.0,
            on_ground: true,
        });
    }
    // Clean upper circuit cells (0,2,-3) and (0,2,-4) and TNT chamber (0,0,-4) before placing Obsidian
    prepare_clean_cell(&mut actions, 0, 2, -3);
    prepare_clean_cell(&mut actions, 0, 2, -4);
    prepare_clean_cell(&mut actions, 0, 0, -4);
    // Build the 3x3x3 hollow Obsidian blast chamber around (0,0,-4), leaving (0,0,-3) & (0,1,-4) open
    // until TNT is placed inside, then seal all 26 Obsidian walls/corners/floor/roof so no ray escapes.
    for dy in [1, 0, -1] {
        for dx in -1..=1 {
            for dz in -5..=-3 {
                if (dx == 0 && dy == 0 && (dz == -4 || dz == -3))
                    || (dx == 0 && dy == 1 && dz == -4)
                {
                    continue;
                }
                actions.push(set_block([dx, dy, dz], "obsidian"));
            }
        }
    }
    actions.extend([
        LockstepAction::Packet(ClientPacket::HeldItemChange(4)), // TNT (46)
        use_top([0, -1, -4], Some(tnt_2)),
        // Seal front wall (0,0,-3) and roof (0,1,-4) with Obsidian
        set_block([0, 0, -3], "obsidian"),
        set_block([0, 1, -4], "obsidian"),
        // Place Lever on top of (0,1,-3) -> (0,2,-3) and Redstone Wire on top of (0,1,-4) -> (0,2,-4)
        LockstepAction::Packet(ClientPacket::HeldItemChange(0)), // Lever
        use_top([0, 1, -3], Some(lever_4)),
        LockstepAction::Packet(ClientPacket::HeldItemChange(1)), // Redstone
        use_top([0, 1, -4], Some(redstone_16)),
        LockstepAction::StepTicks(2),
        // Flip TNT Lever ON -> Wire powers Obsidian roof -> TNT ignites (`736 -> 0`) -> PrimedTnt explodes after 80 ticks
        LockstepAction::Packet(ClientPacket::HeldItemChange(8)), // non-placeable Diamond
        use_top([0, 2, -3], Some(diamond_1)),
        LockstepAction::StepTicks(86),
    ]);
    for step_z in [-0.75, -0.5, -0.25, 0.0] {
        actions.push(walk_to([0.0, 0.0, step_z]));
    }

    actions
}
