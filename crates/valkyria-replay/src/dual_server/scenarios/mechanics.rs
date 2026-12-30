use super::*;

/// Exercise scoreboards, world borders, potion effects, attributes and sign updates.
pub fn deep_mechanics_lockstep_actions() -> Vec<LockstepAction> {
    let lever_4 = ItemStack::new(69, 4, 0);
    let piston_4 = ItemStack::new(33, 4, 0);
    let anvil_2 = ItemStack::new(145, 2, 0);
    let red_carpet_2 = ItemStack::new(171, 2, 14);
    let dry_sponge_2 = ItemStack::new(19, 2, 0);
    let torch_4 = ItemStack::new(50, 4, 0);
    let dispenser_2 = ItemStack::new(23, 2, 0);
    let water_bucket_1 = ItemStack::new(326, 1, 0);

    let mut actions = vec![
        walk_to([0.0, 0.0, 0.0]),
        // 1. Scoreboards (S3B, S3C, S3D, S3E) + duplicate objective rejection
        LockstepAction::Packet(ClientPacket::ChatMessage(
            "/scoreboard objectives add pts dummy Points".to_owned(),
        )),
        LockstepAction::Packet(ClientPacket::ChatMessage(
            "/scoreboard objectives setdisplay sidebar pts".to_owned(),
        )),
        LockstepAction::Packet(ClientPacket::ChatMessage(
            "/scoreboard players set @p pts 42".to_owned(),
        )),
        LockstepAction::Packet(ClientPacket::ChatMessage(
            "/scoreboard teams add red".to_owned(),
        )),
        LockstepAction::Packet(ClientPacket::ChatMessage(
            "/scoreboard teams option red color red".to_owned(),
        )),
        LockstepAction::Packet(ClientPacket::ChatMessage(
            "/scoreboard teams join red @p".to_owned(),
        )),
        // Duplicate objective add: must NOT disconnect or emit duplicate S3B
        LockstepAction::Packet(ClientPacket::ChatMessage(
            "/scoreboard objectives add pts dummy Dup".to_owned(),
        )),
        LockstepAction::StepTicks(2),
        // 2. World Border (S44): center -> timed shrink -> wait -> restore
        LockstepAction::Packet(ClientPacket::ChatMessage(
            "/worldborder center 0 0".to_owned(),
        )),
        LockstepAction::Packet(ClientPacket::ChatMessage(
            "/worldborder set 200 10".to_owned(),
        )),
        LockstepAction::StepTicks(4),
        LockstepAction::Packet(ClientPacket::ChatMessage(
            "/worldborder set 60000000".to_owned(),
        )),
        LockstepAction::StepTicks(2),
        // 3. Potions & S20 generic.movementSpeed: Speed II -> wait -> clear
        LockstepAction::Packet(ClientPacket::ChatMessage(
            "/effect @p 1 5 1".to_owned(),
        )),
        LockstepAction::StepTicks(4),
        LockstepAction::Packet(ClientPacket::ChatMessage(
            "/effect @p clear".to_owned(),
        )),
        LockstepAction::StepTicks(2),
        // Seed hotbar slots 36..=44 for block/redstone/fluid/falling stations
        creative_slot(36, Some(lever_4.clone())),
        creative_slot(37, Some(piston_4.clone())),
        creative_slot(38, Some(anvil_2.clone())),
        creative_slot(39, Some(red_carpet_2.clone())),
        creative_slot(40, Some(dry_sponge_2.clone())),
        creative_slot(41, Some(torch_4.clone())),
        creative_slot(42, Some(dispenser_2.clone())),
        creative_slot(43, Some(water_bucket_1.clone())),
        creative_slot(44, None),
        LockstepAction::StepTicks(2),
    ];

    // 4a. Station A (+X): Piston facing immovable Anvil (145)
    // Seal `dy = 2` with glass first so overhead sand/gravel/water on random vanilla seeds
    // can never fall into the cleared test cells.
    for (dx, dz) in [(2, 0), (3, 0), (4, 0), (5, 0)] {
        actions.push(set_block([dx, 2, dz], "glass"));
        prepare_station_cell(&mut actions, dx, dz, "stonebrick", 2);
    }
    actions.extend([
        LockstepAction::WatchRelBlock { dx: 3, dy: 0, dz: 0 },
        LockstepAction::WatchRelBlock { dx: 4, dy: 0, dz: 0 },
        LockstepAction::WatchRelBlock { dx: 5, dy: 0, dz: 0 },
        LockstepAction::Packet(ClientPacket::HeldItemChange(0)), // Lever
        use_top([2, -1, 0], Some(lever_4.clone())),
        // Look West (yaw=90) -> Piston at (3,0,0) faces East (+X) into Anvil at (4,0,0)
        LockstepAction::MoveRelative {
            dx: 0.0,
            dy: 0.0,
            dz: 0.0,
            yaw: 90.0,
            pitch: 0.0,
            on_ground: true,
        },
        LockstepAction::Packet(ClientPacket::HeldItemChange(1)), // Piston
        use_top([3, -1, 0], Some(piston_4.clone())),
        walk_to([0.0, 0.0, 0.0]),
        LockstepAction::Packet(ClientPacket::HeldItemChange(2)), // Anvil (145)
        use_top([4, -1, 0], Some(anvil_2)),
        LockstepAction::StepTicks(2),
        // Toggle Lever ON & OFF with empty hand (slot 44) -> Anvil must remain unmoved at (4,0,0)
        LockstepAction::Packet(ClientPacket::HeldItemChange(8)),
        use_top([2, 0, 0], None),
        LockstepAction::StepTicks(5),
        use_top([2, 0, 0], None),
        LockstepAction::StepTicks(4),
    ]);

    // 4b. Station B (-X): Piston facing Red Carpet (171:14) on solid stonebrick floor
    // Seal `dy = 2` with glass first so overhead sand/gravel/water on random vanilla seeds
    // can never fall into `(-5, 0, 0)` and block the carpet push.
    for (dx, dz) in [(-2, 0), (-3, 0), (-4, 0), (-5, 0)] {
        actions.push(set_block([dx, 2, dz], "glass"));
        prepare_station_cell(&mut actions, dx, dz, "stonebrick", 2);
    }
    actions.extend([
        LockstepAction::WatchRelBlock { dx: -3, dy: 0, dz: 0 },
        LockstepAction::WatchRelBlock { dx: -4, dy: 0, dz: 0 },
        LockstepAction::WatchRelBlock { dx: -5, dy: 0, dz: 0 },
        LockstepAction::Packet(ClientPacket::HeldItemChange(0)), // Lever
        use_top([-2, -1, 0], Some(lever_4.clone())),
        // Look East (yaw=270) -> Piston at (-3,0,0) faces West (-X) into Carpet at (-4,0,0)
        LockstepAction::MoveRelative {
            dx: 0.0,
            dy: 0.0,
            dz: 0.0,
            yaw: 270.0,
            pitch: 0.0,
            on_ground: true,
        },
        LockstepAction::Packet(ClientPacket::HeldItemChange(1)), // Piston
        use_top([-3, -1, 0], Some(piston_4)),
        walk_to([0.0, 0.0, 0.0]),
        LockstepAction::Packet(ClientPacket::HeldItemChange(3)), // Red Carpet (171:14)
        use_top([-4, -1, 0], Some(red_carpet_2)),
        LockstepAction::StepTicks(2),
        // Toggle Lever ON -> Piston pushes Red Carpet cleanly from (-4,0,0) to (-5,0,0), then retract
        LockstepAction::Packet(ClientPacket::HeldItemChange(8)),
        use_top([-2, 0, 0], None),
        LockstepAction::StepTicks(6),
        use_top([-2, 0, 0], None),
        LockstepAction::StepTicks(5),
    ]);

    // 5. Station C (+Z): Dry Sponge (19:0) neighbor absorption when Water is placed adjacent
    for (dx, dz) in [(0, 2), (0, 3)] {
        prepare_station_cell(&mut actions, dx, dz, "stonebrick", 1);
    }
    actions.extend([
        LockstepAction::WatchRelBlock { dx: 0, dy: 0, dz: 2 },
        LockstepAction::WatchRelBlock { dx: 0, dy: 0, dz: 3 },
        LockstepAction::Packet(ClientPacket::HeldItemChange(4)), // Dry Sponge (19:0)
        use_top([0, -1, 2], Some(dry_sponge_2)),
        LockstepAction::StepTicks(2),
        set_block([0, 0, 3], "water"),
        LockstepAction::StepTicks(3),
    ]);

    // 6. Station D (-Z): Dispenser facing North (-Z) fires Water Bucket (326) onto floor Torch (50:5)
    //    inside a 3-walled stonebrick catch-basin so Water stays contained at (0,0,-4).
    for (dx, dz) in [(0, -2), (0, -3), (0, -4), (-1, -4), (1, -4), (0, -5)] {
        prepare_station_cell(&mut actions, dx, dz, "stonebrick", 1);
    }
    actions.extend([
        LockstepAction::WatchRelBlock { dx: 0, dy: 0, dz: -3 },
        LockstepAction::WatchRelBlock { dx: 0, dy: 0, dz: -4 },
        set_block([-1, 0, -4], "stonebrick"),
        set_block([1, 0, -4], "stonebrick"),
        set_block([0, 0, -5], "stonebrick"),
        LockstepAction::Packet(ClientPacket::HeldItemChange(5)), // Torch (50)
        use_top([0, -1, -4], Some(torch_4.clone())),
        // Look South (yaw=0) -> Dispenser at (0,0,-3) faces North (-Z) into Torch at (0,0,-4)
        walk_to([0.0, 0.0, 0.0]),
        LockstepAction::Packet(ClientPacket::HeldItemChange(6)), // Dispenser (23)
        use_top([0, -1, -3], Some(dispenser_2)),
        LockstepAction::Packet(ClientPacket::HeldItemChange(0)), // Lever (69)
        use_top([0, -1, -2], Some(lever_4)),
        LockstepAction::StepTicks(2),
        // Open Dispenser (S2D minecraft:dispenser, upper=9 -> player hotbar slot 43 = window slot 43)
        LockstepAction::Packet(ClientPacket::HeldItemChange(8)), // empty hand
        use_top([0, 0, -3], None),
        LockstepAction::StepTicks(2),
        window_click(43, LEFT, 1, Some(water_bucket_1)),
        window_click(0, LEFT, 2, None),
        LockstepAction::CloseOpenWindow,
        LockstepAction::StepTicks(2),
        // Flip Lever ON -> Dispenser dispenses Water Bucket onto Torch (50 -> Water 8/9)
        use_top([0, 0, -2], None),
        LockstepAction::StepTicks(12),
    ]);

    // 7. Station E (SE): Falling Sand (12) dropped 2 blocks above Torch (50) -> pops into EntityItem
    prepare_station_cell(&mut actions, 2, 2, "stonebrick", 4);
    actions.extend([
        LockstepAction::WatchRelBlock { dx: 2, dy: 0, dz: 2 },
        LockstepAction::WatchRelBlock { dx: 2, dy: 1, dz: 2 },
        LockstepAction::WatchRelBlock { dx: 2, dy: 2, dz: 2 },
        LockstepAction::Packet(ClientPacket::HeldItemChange(5)), // Torch (50)
        use_top([2, -1, 2], Some(torch_4)),
        LockstepAction::StepTicks(2),
        set_block([2, 2, 2], "sand"),
        LockstepAction::StepTicks(20),
    ]);

    actions
}
