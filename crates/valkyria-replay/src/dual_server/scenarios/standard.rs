use super::*;

/// Join, chat, craft, move items, then place and break blocks in both game modes.
pub fn standard_gameplay_lockstep_actions() -> Vec<LockstepAction> {
    let stone_16 = ItemStack::new(1, 16, 0);
    let stone_8 = ItemStack::new(1, 8, 0);
    let stone_7 = ItemStack::new(1, 7, 0);
    let oak_log_2 = ItemStack::new(17, 2, 0);
    let oak_planks_4 = ItemStack::new(5, 4, 0);
    let crafting_table_1 = ItemStack::new(58, 1, 0);
    let dirt_4 = ItemStack::new(3, 4, 0);
    vec![
        // 1. Confirm initial spawn S08 and walk +1.2 blocks in +X over 4 ticks (0.3/tick)
        walk_to([0.0, 0.0, 0.0]),
        walk_to([0.3, 0.0, 0.0]),
        walk_to([0.6, 0.0, 0.0]),
        walk_to([0.9, 0.0, 0.0]),
        walk_to([1.2, 0.0, 0.0]),
        // 2. Vanilla `chat.type.text` JSON echo check
        LockstepAction::Packet(ClientPacket::ChatMessage("lockstep_ping_189".to_owned())),
        LockstepAction::StepTicks(2),
        // 3. Creative inventory seed (slot 36 = 16 Stone, slot 37 = None, slot 38 = 2 Oak Logs,
        //    slot 39 = None, slot 40 = None, slot 9 = None) + held item select + Mode 0 split & place
        creative_slot(9, None),
        creative_slot(36, Some(stone_16.clone())),
        creative_slot(37, None),
        creative_slot(38, Some(oak_log_2.clone())),
        creative_slot(39, None),
        creative_slot(40, None),
        LockstepAction::Packet(ClientPacket::HeldItemChange(0)),
        LockstepAction::StepTicks(2),
        // action 1: Mode 0 right-click split slot 36 (Stone x16 -> slot 36 = 8, cursor = 8)
        inventory_click(36, RIGHT, 1, Some(stone_16)),
        // action 2: Mode 0 left-click place cursor into slot 37 (slot 37 = Stone x8, cursor = None)
        inventory_click(37, LEFT, 2, None),
        // 4. 2x2 inventory crafting: Oak Log (17) -> 4 Oak Planks (5) -> 1 Crafting Table (58)
        // action 3: pick up 2 Oak Logs from slot 38
        inventory_click(38, LEFT, 3, Some(oak_log_2)),
        // action 4: right-click place 1 Oak Log into 2x2 craft slot 1 -> result slot 0 = 4 Oak Planks
        inventory_click(1, RIGHT, 4, None),
        // action 5: return remaining 1 Oak Log from cursor to slot 38
        inventory_click(38, LEFT, 5, None),
        // action 6: take crafted 4 Oak Planks from output slot 0 into cursor (verifies exact recipe result!)
        inventory_click(0, LEFT, 6, Some(oak_planks_4)),
        // actions 7..=10: place 1 Oak Plank into each of 2x2 craft slots 1, 2, 3, 4 -> Crafting Table in slot 0
        inventory_click(1, RIGHT, 7, None),
        inventory_click(2, RIGHT, 8, None),
        inventory_click(3, RIGHT, 9, None),
        inventory_click(4, RIGHT, 10, None),
        // action 11: take crafted Crafting Table (58) from slot 0 into cursor
        inventory_click(0, LEFT, 11, Some(crafting_table_1)),
        // action 12: place Crafting Table into hotbar slot 39
        inventory_click(39, LEFT, 12, None),
        // 5. Mode 1 Shift-Click quick-move + Mode 2 Hotbar key swap + Mode 4 Drop (`Q`)
        // action 13: Mode 1 shift-click slot 37 (Stone x8) -> moves to main inventory slot 9
        LockstepAction::Packet(ClientPacket::ClickWindow {
            window_id: 0,
            slot: 37,
            button: 0,
            action_number: 13,
            mode: 1,
            clicked_item: Some(stone_8.clone()),
        }),
        // action 14: Mode 2 hotbar key 1 (slot 37) on slot 9 -> swaps Stone x8 back to slot 37 (`slotClick` returns null!)
        LockstepAction::Packet(ClientPacket::ClickWindow {
            window_id: 0,
            slot: 9,
            button: 1,
            action_number: 14,
            mode: 2,
            clicked_item: None,
        }),
        // action 15: Mode 4 drop 1 item (`Q`, button=0) from slot 37 -> slot 37 becomes Stone x7 + spawns EntityItem.
        LockstepAction::Packet(ClientPacket::ClickWindow {
            window_id: 0,
            slot: 37,
            button: 0,
            action_number: 15,
            mode: 4,
            clicked_item: None,
        }),
        // actions 16..=17: Mode 0 pick up + replace slot 37 expecting exact `Stone x7` (proves Mode 1+2+4 state parity!)
        inventory_click(37, LEFT, 16, Some(stone_7)),
        inventory_click(37, LEFT, 17, None),
        LockstepAction::StepTicks(2),
        // Vanilla `NetHandlerPlayServer.processClickWindow` sets `isChangingQuantityOnly = true`
        // on accepted `C0E` clicks, suppressing `S2F` echoes for `window_id=0`. Probing each
        // non-empty hotbar slot (`36..=39`) via `C08(pos=-1, face=-1, held_item=None)` triggers
        // vanilla's exact `NetHandlerPlayServer.java:532` `S2FPacketSetSlot` sync without emitting
        // any `S30 WindowItems` flood or extra `S32 ConfirmTransaction`.
        LockstepAction::Packet(ClientPacket::HeldItemChange(0)),
        probe_held_slot_sync(),
        LockstepAction::Packet(ClientPacket::HeldItemChange(1)),
        probe_held_slot_sync(),
        LockstepAction::Packet(ClientPacket::HeldItemChange(2)),
        probe_held_slot_sync(),
        LockstepAction::Packet(ClientPacket::HeldItemChange(3)),
        probe_held_slot_sync(),
        LockstepAction::Packet(ClientPacket::HeldItemChange(0)),
        LockstepAction::StepTicks(2),
        check_slots("standard_after_inventory_ops", &[0, 9, 36, 37, 38, 39]),
        // 6. Creative block place Stone (16) at spawn block (0, 0, 0) + Creative instant break (0)
        use_top([0, -1, 0], Some(stone_8)),
        LockstepAction::StepTicks(4),
        LockstepAction::DigBlockRelative {
            status: 0,
            dx: 0,
            dy: 0,
            dz: 0,
            face: 1,
        },
        LockstepAction::StepTicks(4),
        // 7. Survival-mode block digging: place Dirt (state 48), switch `/gamemode 0`,
        //    send `C07 StartDigging (0)` -> wait 20 ticks (> 0.75s bare-hand Dirt break time) -> `C07 FinishDigging (2)`,
        //    then restore `/gamemode 1`.
        creative_slot(36, Some(dirt_4.clone())),
        LockstepAction::Packet(ClientPacket::HeldItemChange(0)),
        LockstepAction::StepTicks(2),
        use_top([0, -1, 0], Some(dirt_4)),
        LockstepAction::StepTicks(3),
        LockstepAction::Packet(ClientPacket::ChatMessage("/gamemode 0".to_owned())),
        LockstepAction::Packet(ClientPacket::HeldItemChange(4)), // empty slot 40 (bare hand)
        LockstepAction::StepTicks(4),
        LockstepAction::DigBlockRelative {
            status: 0,
            dx: 0,
            dy: 0,
            dz: 0,
            face: 1,
        },
        LockstepAction::StepTicks(20),
        LockstepAction::DigBlockRelative {
            status: 2,
            dx: 0,
            dy: 0,
            dz: 0,
            face: 1,
        },
        LockstepAction::StepTicks(4),
        LockstepAction::Packet(ClientPacket::ChatMessage("/gamemode 1".to_owned())),
        LockstepAction::StepTicks(3),
        // 8. Walk back to exact spawn position so repeated runs against persistent worlds stay idempotent
        walk_to([0.9, 0.0, 0.0]),
        walk_to([0.6, 0.0, 0.0]),
        walk_to([0.3, 0.0, 0.0]),
        walk_to([0.0, 0.0, 0.0]),
    ]
}
