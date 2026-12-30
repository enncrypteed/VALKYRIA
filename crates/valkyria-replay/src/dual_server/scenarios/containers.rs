use super::*;

fn encode_anvil_item_name(name: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    write_string(&mut buf, name).expect("encode MC|ItemName string");
    buf
}

fn renamed_anvil_stack(mut base: ItemStack, name: &str, repair_cost: i32) -> ItemStack {
    let mut display = NbtCompound::new();
    display.set_string("Name", name);
    let mut root = NbtCompound::new();
    root.set_compound("display", display);
    root.set_int("RepairCost", repair_cost);
    base.nbt = Some(root);
    base
}

/// Check window transactions, item transfers, recipes and anvil renaming.
pub fn containers_lockstep_actions() -> Vec<LockstepAction> {
    let chest_item = ItemStack::new(54, 1, 0);
    let trapped_chest_item = ItemStack::new(146, 1, 0);
    let redstone_dust = ItemStack::new(331, 4, 0);
    let crafting_table_item = ItemStack::new(58, 1, 0);
    let furnace_item = ItemStack::new(61, 1, 0);
    let anvil_item = ItemStack::new(145, 1, 0);
    let enchanting_table_item = ItemStack::new(116, 1, 0);

    let stone_4 = ItemStack::new(1, 4, 0);
    let iron_ingot_3 = ItemStack::new(265, 3, 0);
    let stick_2 = ItemStack::new(280, 2, 0);
    let iron_pickaxe_1 = ItemStack::new(257, 1, 0);
    let iron_ore_1 = ItemStack::new(15, 1, 0);
    let coal_1 = ItemStack::new(263, 1, 0);
    let iron_ingot_1 = ItemStack::new(265, 1, 0);
    let iron_sword_1 = ItemStack::new(267, 1, 0);
    let renamed_sword = renamed_anvil_stack(iron_sword_1.clone(), "Excalibur", 1);
    let diamond_sword_1 = ItemStack::new(276, 1, 0);
    let lapis_3 = ItemStack::new(351, 3, 4);

    let mut actions = vec![walk_to([0.0, 0.0, 0.0])];

    // Prepare clean stonebrick floor and air workspace for all 6 container stations
    for (dx, dz) in [
        (2, 0),
        (-2, 0),
        (-2, 1),
        (0, 2),
        (0, -2),
        (2, 2),
        (-2, -2),
        (-3, -2),
    ] {
        prepare_station_cell(&mut actions, dx, dz, "stonebrick", 2);
    }
    // Place 2 Bookshelves 2 blocks West of Enchanting Table (-2,0,-2) with clear air at (-3,0..=1,-2):
    // with `shelves = 2`, vanilla `calcItemStackEnchantability` guarantees `base >= 2`, so all 3
    // enchanting offers (`prop=0..=2`) are non-zero and all 3 clues (`prop=4..=6`) are active on every RNG seed.
    actions.push(set_block([-4, 0, -2], "bookshelf"));
    actions.push(set_block([-4, 1, -2], "bookshelf"));

    // Seed container blocks into hotbar slots 36..=42, empty hand in slot 44
    actions.extend([
        creative_slot(36, Some(chest_item.clone())),
        creative_slot(37, Some(trapped_chest_item.clone())),
        creative_slot(38, Some(redstone_dust.clone())),
        creative_slot(39, Some(crafting_table_item.clone())),
        creative_slot(40, Some(furnace_item.clone())),
        creative_slot(41, Some(anvil_item.clone())),
        creative_slot(42, Some(enchanting_table_item.clone())),
        creative_slot(43, Some(stone_4.clone())),
        creative_slot(44, None),
        LockstepAction::StepTicks(2),
    ]);

    // 1. Place & open Chest at (2, 0, 0), move Stone x4 from hotbar slot 43 (chest slot 27+34=61) into chest slot 0 and back
    actions.extend([
        LockstepAction::Packet(ClientPacket::HeldItemChange(0)),
        use_top([2, -1, 0], Some(chest_item)),
        LockstepAction::Packet(ClientPacket::HeldItemChange(8)), // empty hand (slot 44)
        use_top([2, 0, 0], None),
        LockstepAction::StepTicks(2),
        // Pick up Stone x4 from player hotbar slot 43 (27 + (43 - 9) = 61)
        window_click(61, LEFT, 1, Some(stone_4.clone())),
        // Place Stone x4 into chest slot 0
        window_click(0, LEFT, 2, None),
        // Pick back up from chest slot 0
        window_click(0, LEFT, 3, Some(stone_4)),
        // Return to hotbar slot 43 (slot 61)
        window_click(61, LEFT, 4, None),
        LockstepAction::CloseOpenWindow,
        LockstepAction::StepTicks(2),
        check_slots("containers_after_chest", &[43]),
    ]);

    // 2. Place Redstone Wire at (-2, 0, 1) and Trapped Chest at (-2, 0, 0) -> open/close powers wire (880 -> 881 -> 880)
    actions.extend([
        LockstepAction::Packet(ClientPacket::HeldItemChange(2)),
        use_top([-2, -1, 1], Some(redstone_dust)),
        LockstepAction::Packet(ClientPacket::HeldItemChange(1)),
        use_top([-2, -1, 0], Some(trapped_chest_item)),
        LockstepAction::StepTicks(2),
        LockstepAction::Packet(ClientPacket::HeldItemChange(8)), // empty hand
        use_top([-2, 0, 0], None),
        LockstepAction::StepTicks(3),
        LockstepAction::CloseOpenWindow,
        LockstepAction::StepTicks(3),
    ]);

    // 3. Place & open Crafting Table at (0, 0, 2) -> 3x3 craft Iron Pickaxe (257)
    //    Upper slots 0..10; player hotbar 36..44 = slots 37..45
    actions.extend([
        LockstepAction::Packet(ClientPacket::HeldItemChange(3)),
        use_top([0, -1, 2], Some(crafting_table_item)),
        creative_slot(36, Some(iron_ingot_3.clone())),
        creative_slot(37, Some(stick_2.clone())),
        creative_slot(38, None),
        LockstepAction::Packet(ClientPacket::HeldItemChange(8)), // empty hand
        use_top([0, 0, 2], None),
        LockstepAction::StepTicks(2),
        // Pick up 3 Iron Ingots from hotbar slot 36 (crafting slot 37)
        window_click(37, LEFT, 1, Some(iron_ingot_3)),
        // Place 1 Iron Ingot in top row slots 1, 2, 3
        window_click(1, RIGHT, 2, None),
        window_click(2, RIGHT, 3, None),
        window_click(3, RIGHT, 4, None),
        // Pick up 2 Sticks from hotbar slot 37 (crafting slot 38)
        window_click(38, LEFT, 5, Some(stick_2)),
        // Place 1 Stick in middle column slots 5 and 8 -> output slot 0 = Iron Pickaxe (257)
        window_click(5, RIGHT, 6, None),
        window_click(8, RIGHT, 7, None),
        // Take crafted Iron Pickaxe from slot 0 into cursor
        window_click(0, LEFT, 8, Some(iron_pickaxe_1)),
        // Place into hotbar slot 38 (crafting slot 39)
        window_click(39, LEFT, 9, None),
        LockstepAction::CloseOpenWindow,
        LockstepAction::StepTicks(2),
        check_slots("containers_after_3x3_craft", &[36, 37, 38]),
    ]);

    // 4. Place & open Furnace at (0, 0, -2) -> smelt 1 Iron Ore (15) with 1 Coal (263) -> Iron Ingot (265)
    //    Upper slots 0=input, 1=fuel, 2=output; player hotbar 36..44 = slots 30..38
    actions.extend([
        LockstepAction::Packet(ClientPacket::HeldItemChange(4)), // Furnace in slot 40
        use_top([0, -1, -2], Some(furnace_item)),
        creative_slot(36, Some(iron_ore_1.clone())),
        creative_slot(37, Some(coal_1.clone())),
        creative_slot(38, None),
        LockstepAction::Packet(ClientPacket::HeldItemChange(8)), // empty hand
        use_top([0, 0, -2], None),
        LockstepAction::StepTicks(2),
        // Move Iron Ore from hotbar 36 (slot 30) -> furnace input slot 0
        window_click(30, LEFT, 1, Some(iron_ore_1)),
        window_click(0, LEFT, 2, None),
        // Move Coal from hotbar 37 (slot 31) -> furnace fuel slot 1
        window_click(31, LEFT, 3, Some(coal_1)),
        window_click(1, LEFT, 4, None),
        // Wait 205 ticks for full 200-tick smelt (S31 burn/cook updates + block 61 -> 62)
        LockstepAction::StepTicks(205),
        // Take smelted Iron Ingot (265) from output slot 2 -> hotbar 38 (slot 32)
        window_click(2, LEFT, 5, Some(iron_ingot_1)),
        window_click(32, LEFT, 6, None),
        LockstepAction::CloseOpenWindow,
        LockstepAction::StepTicks(2),
        check_slots("containers_after_furnace_smelt", &[36, 37, 38]),
    ]);

    // 5. Place & open Anvil at (2, 0, 2) -> rename Iron Sword (267) via `MC|ItemName` ("Excalibur")
    //    Upper slots 0=left, 1=right, 2=out; player hotbar 36..44 = slots 30..38
    actions.extend([
        LockstepAction::Packet(ClientPacket::HeldItemChange(5)), // Anvil in slot 41
        use_top([2, -1, 2], Some(anvil_item)),
        creative_slot(36, Some(iron_sword_1.clone())),
        creative_slot(37, None),
        LockstepAction::Packet(ClientPacket::HeldItemChange(8)), // empty hand
        use_top([2, 0, 2], None),
        LockstepAction::StepTicks(2),
        // Move Iron Sword from hotbar 36 (slot 30) -> anvil slot 0
        window_click(30, LEFT, 1, Some(iron_sword_1)),
        window_click(0, LEFT, 2, None),
        // Rename via C17 CustomPayload `MC|ItemName`
        LockstepAction::Packet(ClientPacket::CustomPayload {
            channel: "MC|ItemName".to_owned(),
            data: encode_anvil_item_name("Excalibur"),
        }),
        LockstepAction::StepTicks(2),
        // Take renamed Iron Sword from output slot 2 -> hotbar 37 (slot 31)
        window_click(2, LEFT, 3, Some(renamed_sword)),
        window_click(31, LEFT, 4, None),
        LockstepAction::CloseOpenWindow,
        LockstepAction::StepTicks(2),
        check_slots("containers_after_anvil_rename", &[36, 37]),
    ]);

    // 6. Place & open Enchanting Table at (-2, 0, -2) -> S31 offers + C11 EnchantItem + C0D CloseWindow
    //    Upper slots 0=item, 1=lapis; player hotbar 36..44 = slots 29..37
    actions.extend([
        LockstepAction::Packet(ClientPacket::ChatMessage("/xp 30L".to_owned())),
        LockstepAction::StepTicks(2),
        LockstepAction::Packet(ClientPacket::HeldItemChange(6)), // Enchanting Table in slot 42
        use_top([-2, -1, -2], Some(enchanting_table_item)),
        creative_slot(36, Some(diamond_sword_1.clone())),
        creative_slot(37, Some(lapis_3.clone())),
        LockstepAction::Packet(ClientPacket::HeldItemChange(8)), // empty hand
        use_top([-2, 0, -2], None),
        LockstepAction::StepTicks(2),
        // Move Diamond Sword from hotbar 36 (slot 29) -> enchanting slot 0
        window_click(29, LEFT, 1, Some(diamond_sword_1)),
        window_click(0, LEFT, 2, None),
        // Move Lapis Lazuli x3 from hotbar 37 (slot 30) -> enchanting slot 1
        window_click(30, LEFT, 3, Some(lapis_3)),
        window_click(1, LEFT, 4, None),
        LockstepAction::StepTicks(2),
        // Click enchant offer 0 (C11 EnchantItem)
        LockstepAction::EnchantOpenWindow { enchantment: 0 },
        LockstepAction::StepTicks(2),
        LockstepAction::CloseOpenWindow,
        LockstepAction::StepTicks(2),
    ]);

    actions
}
