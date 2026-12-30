//! Suite E: End-to-End Survival A-to-Z Showcase (`--qa-studio survival-a2z`)!
//!
//! 1. **Stage 1 — Early Survival & Instant-Mining (`Wave 6B P0-1`)**:
//!    Mini oak tree (`oak_log` + `leaves`), Cobblestone & Diamond Ore, Survival (`/gamemode 0`),
//!    single-tick `C07(0)` Shears instant-break on Leaves (zero ghost block + Leaf drop!),
//!    plus hold-mining Cobblestone & Diamond Ore with Diamond Pickaxe (`278`).
//! 2. **Stage 2 — Furnace Smelting + Enchanting (15 Bookshelves) + Anvil Rename**:
//!    Real Furnace smelting Iron Ore + Coal (`S31` progress -> Iron Ingot output + XP orb!),
//!    15-Bookshelf Enchanting Table (3D floating Enchanting Book + flying runes + Lapis + XP ->
//!    real `C11` EnchantItem!), and Anvil GUI custom rename (`C17 MC|ItemName` -> renamed output!).
//! 3. **Stage 3 — Real 400-Tick Brewing Stand -> Splash Swiftness**:
//!    Open Brewing Stand (`117`) at exact base plate (`y + 0.08`), load Water Bottle + Nether Wart ->
//!    real 400-tick brew to Awkward Potion (`373:16`), then throw Splash Swiftness (`373:16386`) and
//!    assert Speed (`Potion 1`) active on HUD!
//! 4. **Stage 4 — Bed 100-Tick Sleep + Chat While Sleeping + Skull Break Type Preservation
//!    (`Wave 6B P0-2, P0-3` & `Wave 6C B-P0-1`)**:
//!    Night (`/time set 14000`), place & right-click Bed (`26`), send chat while sleeping without
//!    waking up, step 105 real ticks -> assert morning jump & clean `LEAVE_BED` wake-up, then place
//!    and Survival-break a Wither Skeleton Skull (`397:1`) and assert dropped `EntityItem` preserves
//!    `item_id == 397 && damage == 1`!
//! 5. **Stage 5 — Nether Portal Potion Preservation (`Wave 6B P0-4`)**:
//!    Apply Night Vision (`16`) + Speed (`1`), ignite & enter Nether Portal in Survival (`80` ticks) ->
//!    assert `dimension == -1` AND both potions preserved!
//! 6. **Stage 6 — 12-Eye End Portal Activation -> The End -> Ender Dragon Kill -> Exit Portal & Dragon Egg**:
//!    Return to Overworld (`dim == 0`), build inward-facing 3×3 End Portal Frame ring (`120` metas
//!    `0/1/2/3`, 11 filled + 1 empty), insert 12th Eye of Ender (`381`) -> assert all 9 inner `119`
//!    (`end_portal`) blocks ignite, enter The End (`dim == 1`), slay Ender Dragon into its 200-tick
//!    rising death-beam animation, and verify Exit Portal (`119`) + Dragon Egg (`122`)!

use crate::session::WindowKind;
use std::path::Path;

use valkyria_entities::EntityKind;
use valkyria_protocol::ClientPacket;
use valkyria_render::FrameInput;
use valkyria_ui::containers_ui::{FURNACE_SLOT_POSITIONS, furnace_origin};
use valkyria_ui::extra_containers_ui::{
    ANVIL_RENAME_FIELD_RECT, ANVIL_SLOT_POSITIONS, BREWING_SLOT_POSITIONS,
    ENCHANTING_SLOT_POSITIONS, anvil_origin, brewing_origin, enchanting_button_rect,
    enchanting_origin,
};
use valkyria_world::blocks::block_id;

use super::{QaRig, QaScenarioReport};

/// Helper: click a container slot `(slot_x, slot_y)` relative to `(gui_left, gui_top)`.
fn click_slot(
    rig: &mut QaRig,
    gui_left: i32,
    gui_top: i32,
    pos: (i32, i32),
    right_click: bool,
    shift: bool,
) {
    rig.click_gui_at(
        (gui_left + pos.0 + 8) as f32,
        (gui_top + pos.1 + 8) as f32,
        right_click,
        shift,
    );
}

/// Helper: hold left-click in Survival to mine `(bx, by, bz)` until it becomes air (or max ticks).
fn hold_mine_block(rig: &mut QaRig, bx: i32, by: i32, bz: i32, max_ticks: usize) -> bool {
    let mut first = FrameInput::default();
    first.left_click_pressed = true;
    first.left_mouse_down = true;
    rig.step_one_real_tick(first, None);
    let mut hold = FrameInput::default();
    hold.left_mouse_down = true;
    for _ in 0..max_ticks {
        if block_id(rig.world.get_block(bx, by, bz)) == 0 {
            let mut rel = FrameInput::default();
            rel.left_click_released = true;
            rig.step_one_tick(rel, None);
            return true;
        }
        rig.step_one_real_tick(hold.clone(), None);
    }
    let mut rel = FrameInput::default();
    rel.left_click_released = true;
    rig.step_one_tick(rel, None);
    block_id(rig.world.get_block(bx, by, bz)) == 0
}

/// Run the full End-to-End Survival A-to-Z Showcase (`--qa-studio survival-a2z`).
pub fn run_survival_a2z(jar_path: &Path, out_dir: &Path) -> Result<QaScenarioReport, String> {
    let mut rig = QaRig::start_integrated(jar_path, out_dir, true, 1, 189_2026)?;
    rig.send_cmd("/time set 6000");
    rig.send_cmd("/weather clear");
    rig.send_cmd("/gamerule doDaylightCycle false");

    let mut rmb = FrameInput::default();
    rmb.right_click_pressed = true;

    // STAGE 1: EARLY SURVIVAL & INSTANT-MINING (`Wave 6B P0-1`)
    // Build a mini oak tree (`log` 17 + no-decay `leaves` 18:4) plus Cobblestone (4) & Diamond Ore (56)
    rig.send_cmd("/setblock 0 4 6 minecraft:log 0");
    rig.send_cmd("/setblock 0 5 6 minecraft:log 0");
    rig.send_cmd("/setblock 0 6 6 minecraft:log 0");
    rig.send_cmd("/fill -1 6 5 1 7 7 minecraft:leaves 4");
    rig.send_cmd("/setblock 0 6 6 minecraft:log 0");
    rig.send_cmd("/setblock 0 5 5 minecraft:leaves 4"); // Front low leaf block for instant Shears break
    rig.send_cmd("/setblock 2 4 5 minecraft:cobblestone");
    rig.send_cmd("/setblock 3 4 5 minecraft:diamond_ore");

    // Switch to Survival and give Shears (359, hotbar 0) + Diamond Pickaxe (278, hotbar 1)
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/gamemode 0 QaHero");
    rig.session.capabilities.is_flying = false;
    rig.send_cmd("/give QaHero minecraft:shears 1");
    rig.send_cmd("/give QaHero minecraft:diamond_pickaxe 1");
    rig.wait_ticks(4);

    // 1a. Single-tick `C07(0)` left-click Leaves at (0, 5, 5) with Shears (359) from 2.8 blocks away
    rig.select_hotbar(0);
    rig.tp_and_look(0.5, 4.0, 2.2, [0.5, 5.5, 5.02]);
    rig.capture_now("survival_stage1_tree_and_ores");

    let mut single_lmb = FrameInput::default();
    single_lmb.left_click_pressed = true;
    single_lmb.left_mouse_down = true;
    rig.step_one_real_tick(single_lmb, None);
    let mut release_lmb = FrameInput::default();
    release_lmb.left_click_released = true;
    rig.step_one_real_tick(release_lmb, None);
    rig.wait_ticks(4);

    let leaf_broken_instantly = block_id(rig.world.get_block(0, 5, 5)) == 0;
    let saw_leaf_drop = rig.session.entities.iter().any(|(&eid, e)| {
        matches!(e.kind, EntityKind::Item)
            && !e.is_dead
            && rig
                .session
                .extended_entities
                .dropped_item(eid)
                .is_some_and(|st| st.item_id == 18)
    }) || rig
        .session
        .inventory
        .slots
        .iter()
        .flatten()
        .any(|st| st.item_id == 18);
    rig.capture_now("survival_shears_instant_leaf_drop");
    rig.assert_check(
        "stage1_shears_instant_mine_leaves_no_ghost",
        leaf_broken_instantly && saw_leaf_drop,
        format!("leaf_air={leaf_broken_instantly}, saw_leaf_drop={saw_leaf_drop}"),
    );

    // 1b. Hold-mine Cobblestone (2, 4, 5) & Diamond Ore (3, 4, 5) with Diamond Pickaxe (278)
    rig.select_hotbar(1);
    rig.tp_and_look(2.5, 4.0, 2.2, [2.5, 4.5, 5.02]);
    let cobble_broken = hold_mine_block(&mut rig, 2, 4, 5, 30);
    rig.wait_ticks(3);
    rig.tp_and_look(3.5, 4.0, 2.2, [3.5, 4.5, 5.02]);
    let diamond_ore_broken = hold_mine_block(&mut rig, 3, 4, 5, 40);
    rig.wait_ticks(4);

    let saw_cobble_drop = rig.session.entities.iter().any(|(&eid, e)| {
        matches!(e.kind, EntityKind::Item)
            && !e.is_dead
            && rig
                .session
                .extended_entities
                .dropped_item(eid)
                .is_some_and(|st| st.item_id == 4)
    }) || rig
        .session
        .inventory
        .slots
        .iter()
        .flatten()
        .any(|st| st.item_id == 4);
    let saw_diamond_drop = rig.session.entities.iter().any(|(&eid, e)| {
        matches!(e.kind, EntityKind::Item)
            && !e.is_dead
            && rig
                .session
                .extended_entities
                .dropped_item(eid)
                .is_some_and(|st| st.item_id == 264)
    }) || rig
        .session
        .inventory
        .slots
        .iter()
        .flatten()
        .any(|st| st.item_id == 264);
    rig.capture_now("survival_mined_cobble_and_diamond_ore");
    rig.assert_check(
        "stage1_diamond_pickaxe_mines_cobble_and_diamond_ore",
        cobble_broken && diamond_ore_broken && saw_cobble_drop && saw_diamond_drop,
        format!(
            "cobble_broken={cobble_broken}, diamond_ore_broken={diamond_ore_broken}, cobble_drop={saw_cobble_drop}, diamond_drop={saw_diamond_drop}"
        ),
    );

    // STAGE 2: FURNACE SMELTING + ENCHANTING (15 BOOKSHELVES) + ANVIL RENAME
    // Build workshop row: Furnace at (8,4,6), Enchanting Table at (14,4,8) + 15 Bookshelves, Anvil at (20,4,6)
    rig.send_cmd("/setblock 8 4 6 minecraft:furnace 2");
    rig.send_cmd("/setblock 20 4 6 minecraft:anvil 0");
    rig.send_cmd("/setblock 14 4 8 minecraft:enchanting_table");
    // Place 16 Bookshelves (capped to exact vanilla 15) with wide open front (-Z) for crystal-clear view!
    // Back wall z=10 (dx=-2..=2, y=4..=5 -> 10) + Left x=12 (dz=-1..=1, y=4 -> 3) + Right x=16 (dz=-1..=1, y=4 -> 3)
    rig.send_cmd("/fill 12 4 10 16 5 10 minecraft:bookshelf");
    rig.send_cmd("/fill 12 4 7 12 4 9 minecraft:bookshelf");
    rig.send_cmd("/fill 16 4 7 16 4 9 minecraft:bookshelf");
    rig.wait_ticks(4);

    // 2a. Load Furnace FIRST with Iron Ore (15) + Coal (263) so its 200-tick smelt runs while we enchant & rename!
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/give QaHero minecraft:iron_ore 4");
    rig.send_cmd("/give QaHero minecraft:coal 4");
    rig.wait_ticks(4);
    rig.tp_and_look(8.5, 4.0, 4.2, [8.5, 4.5, 6.5]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(5);
    let furnace_opened = rig.session.window_kind() == Some(WindowKind::Furnace);
    let mut furnace_smelt_started = false;
    if furnace_opened {
        let res = rig.resolution();
        let (gl, gt) = furnace_origin(res);
        let (ore_slot, coal_slot) = rig
            .session
            .open_container()
            .map(|c| {
                let lim = c.slots.len().min(FURNACE_SLOT_POSITIONS.len());
                let ore = (3..lim).find(|&i| c.slots[i].as_ref().is_some_and(|s| s.item_id == 15));
                let coal =
                    (3..lim).find(|&i| c.slots[i].as_ref().is_some_and(|s| s.item_id == 263));
                (ore, coal)
            })
            .unwrap_or((None, None));
        if let (Some(os), Some(cs)) = (ore_slot, coal_slot) {
            click_slot(&mut rig, gl, gt, FURNACE_SLOT_POSITIONS[cs], false, false);
            rig.wait_ticks(2);
            click_slot(&mut rig, gl, gt, FURNACE_SLOT_POSITIONS[1], false, false);
            rig.wait_ticks(2);
            click_slot(&mut rig, gl, gt, FURNACE_SLOT_POSITIONS[os], false, false);
            rig.wait_ticks(2);
            click_slot(&mut rig, gl, gt, FURNACE_SLOT_POSITIONS[0], false, false);
            for _ in 0..8 {
                rig.step_one_real_tick(FrameInput::default(), None);
            }
            furnace_smelt_started =
                rig.session.furnace_state.burn_time > 0 && rig.session.furnace_state.cook_time > 0;
            rig.capture_now("survival_furnace_s31_smelting");
        }
        rig.close_screen(3);
    }

    // 2b. Enchanting Table surrounded by 15 Bookshelves -> 3D Book + Runes + Real C11 Enchant!
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/xp 35L QaHero");
    rig.send_cmd("/give QaHero minecraft:diamond_sword 1");
    rig.send_cmd("/give QaHero minecraft:dye 8 4"); // Lapis Lazuli (351:4)
    rig.wait_ticks(4);

    // Capture the 3D floating Enchanting Book + 15 Bookshelves + flying runes in-world first!
    rig.tp_and_look(14.5, 4.0, 5.2, [14.5, 4.85, 8.5]);
    rig.wait_ticks(10);
    rig.capture_now("survival_enchanting_15_bookshelves_3d_book");

    // Open Enchanting Table GUI
    rig.tp_and_look(14.5, 4.0, 6.2, [14.5, 4.4, 8.5]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(5);
    let enchant_opened = rig.session.window_kind() == Some(WindowKind::EnchantingTable);
    let mut max_enchant_offer = 0u16;
    let mut enchanted_ok = false;
    if enchant_opened {
        let res = rig.resolution();
        let (gl, gt) = enchanting_origin(res);
        let (sword_slot, lapis_slot) = rig
            .session
            .open_container()
            .map(|c| {
                let lim = c.slots.len().min(ENCHANTING_SLOT_POSITIONS.len());
                let sw = (2..lim).find(|&i| c.slots[i].as_ref().is_some_and(|s| s.item_id == 276));
                let lap = (2..lim).find(|&i| {
                    c.slots[i]
                        .as_ref()
                        .is_some_and(|s| s.item_id == 351 && s.damage == 4)
                });
                (sw, lap)
            })
            .unwrap_or((None, None));
        if let (Some(sws), Some(laps)) = (sword_slot, lapis_slot) {
            // Move Diamond Sword into enchanting slot 0 & Lapis into slot 1
            click_slot(&mut rig, gl, gt, ENCHANTING_SLOT_POSITIONS[sws], false, false);
            rig.wait_ticks(2);
            click_slot(&mut rig, gl, gt, ENCHANTING_SLOT_POSITIONS[0], false, false);
            rig.wait_ticks(2);
            click_slot(&mut rig, gl, gt, ENCHANTING_SLOT_POSITIONS[laps], false, false);
            rig.wait_ticks(2);
            click_slot(&mut rig, gl, gt, ENCHANTING_SLOT_POSITIONS[1], false, false);
            rig.wait_ticks(6);
            max_enchant_offer = rig
                .session
                .enchanting_state
                .options
                .iter()
                .map(|o| o.level_cost)
                .max()
                .unwrap_or(0);
            rig.capture_now("survival_enchanting_gui_lvl30");

            // Click option row 2 (or highest affordable non-zero row) -> sends C11 EnchantItem!
            let chosen_row = (0..3usize)
                .rev()
                .find(|&r| {
                    let cost = rig.session.enchanting_state.options[r].level_cost;
                    cost > 0 && i32::from(cost) <= rig.session.xp_level
                })
                .unwrap_or(0);
            if let Some((bx, by, bw, bh)) = enchanting_button_rect(chosen_row) {
                rig.click_gui_at(
                    (gl + bx + bw / 2) as f32,
                    (gt + by + bh / 2) as f32,
                    false,
                    false,
                );
                rig.wait_ticks(8);
            }
            enchanted_ok = rig
                .session
                .open_container()
                .and_then(|c| c.slots.first())
                .and_then(Option::as_ref)
                .is_some_and(|st| st.item_id == 276 && st.is_enchanted());
            rig.capture_now("survival_enchanting_gui_enchanted");
            // Shift-click enchanted sword back into player inventory!
            click_slot(&mut rig, gl, gt, ENCHANTING_SLOT_POSITIONS[0], false, true);
            rig.wait_ticks(4);
        }
        rig.close_screen(3);
    }
    rig.assert_check(
        "stage2_enchanting_15_bookshelves_and_enchant",
        enchant_opened && max_enchant_offer >= 25 && enchanted_ok,
        format!(
            "opened={enchant_opened}, max_offer_lvl={max_enchant_offer} (15 shelves -> 30), enchanted={enchanted_ok}"
        ),
    );

    // 2c. Anvil Rename GUI (`C17 MC|ItemName`) -> rename our enchanted Diamond Sword to "Dragonbane"!
    rig.send_cmd("/xp 20L QaHero");
    rig.tp_and_look(20.5, 4.0, 4.2, [20.5, 4.5, 6.5]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(5);
    let anvil_opened = rig.session.window_kind() == Some(WindowKind::Anvil);
    let mut anvil_renamed_ok = false;
    if anvil_opened {
        let res = rig.resolution();
        let (gl, gt) = anvil_origin(res);
        let sword_slot = rig.session.open_container().and_then(|c| {
            let lim = c.slots.len().min(ANVIL_SLOT_POSITIONS.len());
            (3..lim).find(|&i| c.slots[i].as_ref().is_some_and(|s| s.item_id == 276))
        });
        if let Some(sws) = sword_slot {
            // Put Diamond Sword into Anvil left input slot 0
            click_slot(&mut rig, gl, gt, ANVIL_SLOT_POSITIONS[sws], false, false);
            rig.wait_ticks(2);
            click_slot(&mut rig, gl, gt, ANVIL_SLOT_POSITIONS[0], false, false);
            rig.wait_ticks(4);

            // Focus rename text field, select-all + delete, then type "Dragonbane"
            let (fx, fy, fw, fh) = ANVIL_RENAME_FIELD_RECT;
            rig.click_gui_at(
                (gl + fx + fw / 2) as f32,
                (gt + fy + fh / 2) as f32,
                false,
                false,
            );
            rig.wait_ticks(2);
            let mut clear_inp = FrameInput::default();
            clear_inp.select_all_pressed = true;
            rig.step_one_tick(clear_inp, None);
            let mut bs_inp = FrameInput::default();
            bs_inp.backspace_pressed = true;
            rig.step_one_tick(bs_inp, None);
            let mut type_inp = FrameInput::default();
            type_inp.typed_chars = "Dragonbane".chars().collect();
            rig.step_one_tick(type_inp, None);
            rig.wait_ticks(6);
            rig.capture_now("survival_anvil_rename_dragonbane");

            let output_renamed = rig
                .session
                .open_container()
                .and_then(|c| c.slots.get(2))
                .and_then(Option::as_ref)
                .is_some_and(|st| st.display_name() == Some("Dragonbane"));
            // Shift-click output slot 2 to take renamed sword!
            click_slot(&mut rig, gl, gt, ANVIL_SLOT_POSITIONS[2], false, true);
            rig.wait_ticks(6);
            anvil_renamed_ok = output_renamed
                || rig
                    .session
                    .inventory
                    .slots
                    .iter()
                    .flatten()
                    .any(|st| st.item_id == 276 && st.display_name() == Some("Dragonbane"));
        }
        rig.close_screen(3);
    }
    let has_dragonbane = rig
        .session
        .inventory
        .slots
        .iter()
        .flatten()
        .any(|st| st.item_id == 276 && st.display_name() == Some("Dragonbane"));
    rig.assert_check(
        "stage2_anvil_rename_dragonbane",
        anvil_opened && anvil_renamed_ok && has_dragonbane,
        format!(
            "anvil_open={anvil_opened}, renamed_output={anvil_renamed_ok}, in_inv={has_dragonbane}"
        ),
    );

    // 2d. Return to Furnace (8, 4, 6), wait for Iron Ingot (265) output, shift-click out & verify XP orb!
    rig.tp_and_look(8.5, 4.0, 4.2, [8.5, 4.5, 6.5]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(4);
    let mut iron_ingot_ready = false;
    let mut saw_furnace_xp = false;
    let xp_before_furnace = (rig.session.xp_level, rig.session.xp_bar);
    if rig.session.window_kind() == Some(WindowKind::Furnace) {
        let res = rig.resolution();
        let (gl, gt) = furnace_origin(res);
        // Iron Ingot yields 0.7 XP per ingot (70% chance of 1 XP orb per ingot); retry up to 3 ingots if needed.
        for attempt in 0..3 {
            let mut batch_ready = false;
            for _ in 0..220 {
                let ready = rig
                    .session
                    .open_container()
                    .and_then(|c| c.slots.get(2))
                    .and_then(Option::as_ref)
                    .is_some_and(|st| st.item_id == 265);
                if ready {
                    batch_ready = true;
                    iron_ingot_ready = true;
                    break;
                }
                rig.step_one_real_tick(FrameInput::default(), None);
            }
            if attempt == 0 {
                rig.capture_now("survival_furnace_iron_ingot_ready");
            }
            if !batch_ready {
                break;
            }
            click_slot(&mut rig, gl, gt, FURNACE_SLOT_POSITIONS[2], false, true);
            for _ in 0..8 {
                if rig
                    .session
                    .entities
                    .iter()
                    .any(|(_, e)| matches!(e.kind, EntityKind::XpOrb))
                {
                    saw_furnace_xp = true;
                }
                rig.step_one_real_tick(FrameInput::default(), None);
            }
            if rig.session.xp_level > xp_before_furnace.0
                || (rig.session.xp_level == xp_before_furnace.0
                    && rig.session.xp_bar > xp_before_furnace.1 + 1e-4)
            {
                saw_furnace_xp = true;
            }
            if saw_furnace_xp {
                break;
            }
        }
        rig.close_screen(3);
    }
    let took_iron_ingot = rig
        .session
        .inventory
        .slots
        .iter()
        .flatten()
        .any(|st| st.item_id == 265);
    rig.assert_check(
        "stage2_furnace_smelts_iron_ingot_and_xp",
        furnace_opened && furnace_smelt_started && iron_ingot_ready && took_iron_ingot && saw_furnace_xp,
        format!(
            "open={furnace_opened}, s31_started={furnace_smelt_started}, ingot_ready={iron_ingot_ready}, taken={took_iron_ingot}, xp_orb_or_gain={saw_furnace_xp}"
        ),
    );

    // STAGE 3: REAL 400-TICK BREWING STAND -> AWKWARD + SPLASH SWIFTNESS
    rig.send_cmd("/setblock 24 4 6 minecraft:brewing_stand");
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/give QaHero minecraft:potion 1 0"); // Water Bottle (373:0)
    rig.send_cmd("/give QaHero minecraft:nether_wart 1"); // Nether Wart (372)
    rig.send_cmd("/give QaHero minecraft:potion 1 16386"); // Splash Swiftness (373:16386)
    rig.wait_ticks(4);

    // Open Brewing Stand by aiming at its exact base plate (`y + 0.08`)!
    rig.tp_and_look(24.5, 4.0, 4.2, [24.5, 4.08, 6.5]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(5);
    let brewing_opened = rig.session.window_kind() == Some(WindowKind::BrewingStand);
    let mut brew_started = false;
    let mut brewed_awkward = false;
    let brew_start_srv = rig.server_tick_count().unwrap_or(0);
    if brewing_opened {
        let res = rig.resolution();
        let (gl, gt) = brewing_origin(res);
        let (water_slot, wart_slot) = rig
            .session
            .open_container()
            .map(|c| {
                let lim = c.slots.len().min(BREWING_SLOT_POSITIONS.len());
                let water = (4..lim).find(|&i| {
                    c.slots[i]
                        .as_ref()
                        .is_some_and(|s| s.item_id == 373 && s.damage == 0)
                });
                let wart =
                    (4..lim).find(|&i| c.slots[i].as_ref().is_some_and(|s| s.item_id == 372));
                (water, wart)
            })
            .unwrap_or((None, None));
        if let (Some(ws), Some(ns)) = (water_slot, wart_slot) {
            // Place Water Bottle in bottle slot 0 & Nether Wart in ingredient slot 3
            click_slot(&mut rig, gl, gt, BREWING_SLOT_POSITIONS[ws], false, false);
            rig.wait_ticks(2);
            click_slot(&mut rig, gl, gt, BREWING_SLOT_POSITIONS[0], false, false);
            rig.wait_ticks(2);
            click_slot(&mut rig, gl, gt, BREWING_SLOT_POSITIONS[ns], false, false);
            rig.wait_ticks(2);
            click_slot(&mut rig, gl, gt, BREWING_SLOT_POSITIONS[3], false, false);
            for _ in 0..8 {
                rig.step_one_real_tick(FrameInput::default(), None);
                if rig.session.brewing_state.brew_time > 0 {
                    brew_started = true;
                }
            }
            rig.capture_now("survival_brewing_400tick_active");

            // Step real 20-TPS server ticks until the 400-tick brew completes into Awkward Potion (373:16)!
            for _ in 0..450 {
                let done = rig
                    .session
                    .open_container()
                    .and_then(|c| c.slots.first())
                    .and_then(Option::as_ref)
                    .is_some_and(|st| st.item_id == 373 && st.damage == 16);
                if done {
                    brewed_awkward = true;
                    break;
                }
                rig.step_one_real_tick(FrameInput::default(), None);
            }
            rig.capture_now("survival_brewing_awkward_finished");
        }
        rig.close_screen(3);
    }
    let brew_srv_ticks = rig.server_tick_count().unwrap_or(0).saturating_sub(brew_start_srv);

    // Throw Splash Potion of Swiftness (`373:16386`) at our feet -> assert Speed (`Potion 1`) active on HUD!
    let splash_slot = (36..45).find(|&s| {
        rig.session
            .inventory
            .slots
            .get(s)
            .and_then(Option::as_ref)
            .is_some_and(|st| st.item_id == 373 && st.damage == 16386)
    });
    if let Some(s) = splash_slot {
        rig.select_hotbar((s - 36) as u8);
    }
    rig.set_aim(0.0, 82.0); // Look down at feet so splash hits immediately
    rig.step_one_real_tick(rmb.clone(), Some("survival_throw_splash_swiftness"));
    for _ in 0..14 {
        if rig.session.potions.has_effect(1) {
            break;
        }
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    rig.set_aim(0.0, 5.0);
    rig.capture_now("survival_splash_swiftness_hud");
    let has_speed = rig.session.potions.has_effect(1);
    rig.assert_check(
        "stage3_brewing_400tick_and_splash_swiftness",
        brewing_opened && brew_started && brewed_awkward && has_speed,
        format!(
            "open={brewing_opened}, started={brew_started}, awkward={brewed_awkward} (srv_dt={brew_srv_ticks}), speed_effect={has_speed}"
        ),
    );

    // STAGE 4: BED 100-TICK SLEEP + CHAT WHILE SLEEPING + SKULL DROP PRESERVATION
    rig.send_cmd("/effect QaHero clear");
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/gamerule doDaylightCycle true");
    rig.send_cmd("/time set 14000");
    rig.send_cmd("/give QaHero minecraft:bed 1");
    rig.wait_ticks(4);

    // Place Bed (`355` -> `26`) facing +Z onto ground block (30, 3, 6) so foot=(30,4,6), head=(30,4,7)
    rig.select_hotbar(0);
    rig.tp_and_look(30.5, 4.0, 4.2, [30.5, 3.98, 6.5]);
    rig.step_one_real_tick(rmb.clone(), None);
    rig.wait_ticks(4);

    // Right-click Bed to enter 100-tick vanilla sleep (`S0A UseBed`)
    rig.look_at([30.5, 4.3, 6.5]);
    rig.step_one_real_tick(rmb.clone(), None);
    for _ in 0..8 {
        if rig.session.sleeping {
            break;
        }
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    let entered_sleep = rig.session.sleeping;

    // Test Chat While Sleeping (`Wave 6B P0-3`): show chat, type & send message WITHOUT waking up!
    rig.set_chat_hidden(false);
    let mut chat_type = FrameInput::default();
    chat_type.typed_chars = "Goodnight from bed!".chars().collect();
    rig.step_one_real_tick(chat_type, None);
    let mut chat_enter = FrameInput::default();
    chat_enter.enter_pressed = true;
    rig.step_one_real_tick(chat_enter, None);
    rig.wait_ticks(4);
    let still_sleeping_after_chat = rig.session.sleeping;
    let chat_sent_while_sleeping = rig
        .session
        .chat
        .messages()
        .iter()
        .any(|m| m.formatted_text().contains("Goodnight from bed!"));
    rig.capture_now("survival_bed_sleeping_night");

    // Step ~105 real server ticks until morning jump + automatic `LEAVE_BED` wake-up!
    let sleep_start_srv = rig.server_tick_count().unwrap_or(0);
    for _ in 0..130 {
        if !rig.session.sleeping {
            break;
        }
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    rig.wait_ticks(6);
    rig.set_chat_hidden(true);
    let woke_cleanly = !rig.session.sleeping;
    let morning_tod = rig.session.time_of_day.rem_euclid(24_000);
    let jumped_to_morning = morning_tod < 2000;
    let sleep_srv_dt = rig.server_tick_count().unwrap_or(0).saturating_sub(sleep_start_srv);
    rig.capture_now("survival_woke_morning");
    rig.assert_check(
        "stage4_bed_100tick_sleep_chat_and_morning_wake",
        entered_sleep
            && still_sleeping_after_chat
            && chat_sent_while_sleeping
            && woke_cleanly
            && jumped_to_morning,
        format!(
            "entered={entered_sleep}, chat_kept_sleep={still_sleeping_after_chat}, chat_ok={chat_sent_while_sleeping}, woke={woke_cleanly}, morning_tod={morning_tod} (srv_dt={sleep_srv_dt})"
        ),
    );
    rig.send_cmd("/gamerule doDaylightCycle false");
    rig.send_cmd("/time set 6000");

    // 4b. Wither Skeleton Skull (`397:1`) break type preservation (`Wave 6C B-P0-1`)!
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/setblock 34 4 6 minecraft:stone");
    rig.send_cmd("/give QaHero minecraft:skull 1 1"); // Wither Skeleton Skull (damage = 1)
    rig.wait_ticks(4);
    rig.select_hotbar(0);
    rig.tp_and_look(34.5, 4.0, 4.2, [34.5, 4.98, 6.5]);
    rig.step_one_real_tick(rmb.clone(), None);
    rig.wait_ticks(5);
    let skull_placed = block_id(rig.world.get_block(34, 5, 6)) == 144;
    rig.capture_now("survival_wither_skull_placed");

    // Stand 2.9 blocks away (inside Survival reach, outside 1.5-block pickup radius) and break it!
    rig.tp_and_look(34.5, 4.0, 3.6, [34.5, 5.25, 6.5]);
    let skull_broken = hold_mine_block(&mut rig, 34, 5, 6, 45);
    rig.wait_ticks(5);
    let dropped_skull_dmg: Option<i16> = rig.session.entities.iter().find_map(|(&eid, e)| {
        if matches!(e.kind, EntityKind::Item) && !e.is_dead {
            rig.session
                .extended_entities
                .dropped_item(eid)
                .filter(|st| st.item_id == 397)
                .map(|st| st.damage)
        } else {
            None
        }
    });
    rig.capture_now("survival_wither_skull_drop_preserved");
    rig.assert_check(
        "stage4_wither_skull_drop_preserves_damage_1",
        skull_placed && skull_broken && dropped_skull_dmg == Some(1),
        format!(
            "placed={skull_placed}, broken={skull_broken}, dropped_skull_damage={dropped_skull_dmg:?} (expected Some(1))"
        ),
    );

    // STAGE 5: NETHER PORTAL POTION PRESERVATION (`Wave 6B P0-4`)
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/fill 42 4 8 45 4 8 minecraft:obsidian");
    rig.send_cmd("/fill 42 8 8 45 8 8 minecraft:obsidian");
    rig.send_cmd("/fill 42 4 8 42 8 8 minecraft:obsidian");
    rig.send_cmd("/fill 45 4 8 45 8 8 minecraft:obsidian");
    rig.send_cmd("/give QaHero minecraft:flint_and_steel 1");
    rig.wait_ticks(4);

    rig.select_hotbar(0);
    rig.tp_and_look(43.5, 4.0, 5.8, [43.5, 5.0, 8.5]);
    rig.step_one_real_tick(rmb.clone(), None);
    rig.wait_ticks(6);
    let nether_portal_lit = block_id(rig.world.get_block(43, 5, 8)) == 90;

    // Apply Night Vision (16) & Speed (1) BEFORE entering the Nether Portal
    rig.send_cmd("/effect QaHero 16 120 0");
    rig.send_cmd("/effect QaHero 1 120 0");
    rig.wait_ticks(4);
    let had_potions_before =
        rig.session.potions.has_effect(16) && rig.session.potions.has_effect(1);

    // Stand inside Nether Portal in Survival for the full 80-tick vanilla transfer!
    rig.send_cmd("/gamemode 0 QaHero");
    rig.session.capabilities.is_flying = false;
    rig.send_cmd("/tp QaHero 43.5 5.0 8.5");
    rig.set_aim(0.0, 0.0);
    for _ in 0..105 {
        if rig.session.dimension == -1 {
            break;
        }
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    if rig.session.dimension == -1 {
        rig.wait_ticks(12);
    }
    let in_nether = rig.session.dimension == -1;
    let potions_preserved =
        rig.session.potions.has_effect(16) && rig.session.potions.has_effect(1);
    rig.capture_now("survival_nether_potions_preserved");
    rig.assert_check(
        "stage5_nether_portal_preserves_potions",
        nether_portal_lit && had_potions_before && in_nether && potions_preserved,
        format!(
            "portal_lit={nether_portal_lit}, before={had_potions_before}, dim={}, nv_16={}, speed_1={}",
            rig.session.dimension,
            rig.session.potions.has_effect(16),
            rig.session.potions.has_effect(1)
        ),
    );

    // STAGE 6: 12-EYE END PORTAL -> THE END -> ENDER DRAGON -> EXIT PORTAL & EGG
    // Return from Nether (-1) back to Overworld (0) cleanly via Creative 1-tick portal re-entry
    if rig.session.dimension == -1 {
        let portal_x = rig.session.physics.pos_x;
        let portal_y = rig.session.physics.pos_y;
        let portal_z = rig.session.physics.pos_z;
        rig.send_cmd("/gamemode 1 QaHero");
        rig.session.capabilities.is_flying = true;
        // Move outside portal for 14 real ticks so `portal_cooldown` (10 ticks) resets to 0
        rig.send_cmd(&format!(
            "/tp QaHero {:.2} {:.2} {:.2}",
            portal_x + 3.0,
            portal_y + 0.5,
            portal_z
        ));
        for _ in 0..14 {
            rig.step_one_real_tick(FrameInput::default(), None);
        }
        // Step back into arrival portal -> instant Creative return to Overworld (dim == 0)!
        rig.send_cmd(&format!(
            "/tp QaHero {:.2} {:.2} {:.2}",
            portal_x, portal_y, portal_z
        ));
        for _ in 0..20 {
            if rig.session.dimension == 0 {
                break;
            }
            rig.step_one_real_tick(FrameInput::default(), None);
        }
        rig.wait_ticks(10);
    }
    rig.send_cmd("/effect QaHero clear");
    rig.send_cmd("/gamemode 0 QaHero");
    rig.session.capabilities.is_flying = false;

    // Build exact inward-facing 3×3 End Portal Frame ring (`120`, metas `0/1/2/3`, 11 filled + 1 empty) centered at (60, 4, 8)
    let end_frames: [(i32, i32, u8); 12] = [
        // North side (z=6): facing South (0)
        (59, 6, 0),
        (60, 6, 0),
        (61, 6, 0),
        // South side (z=10): facing North (2)
        (59, 10, 2),
        (60, 10, 2),
        (61, 10, 2),
        // West side (x=58): facing East (3)
        (58, 7, 3),
        (58, 8, 3),
        (58, 9, 3),
        // East side (x=62): facing West (1) — leave last frame (62, 4, 9) empty!
        (62, 7, 1),
        (62, 8, 1),
        (62, 9, 1),
    ];
    for (idx, &(fx, fz, facing)) in end_frames.iter().enumerate() {
        let meta = if idx < 11 { facing | 4 } else { facing };
        rig.send_cmd(&format!("/setblock {fx} 4 {fz} minecraft:end_portal_frame {meta}"));
    }
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/give QaHero minecraft:ender_eye 2");
    rig.wait_ticks(4);

    // Right-click the 12th empty End Portal Frame at (62, 4, 9) with Eye of Ender (`381`)!
    rig.select_hotbar(0);
    rig.tp_and_look(64.0, 4.0, 9.5, [62.5, 4.75, 9.5]);
    rig.step_one_real_tick(rmb, None);
    rig.wait_ticks(6);

    let mut end_portal_blocks = 0usize;
    for ex in 59..=61 {
        for ez in 7..=9 {
            if block_id(rig.world.get_block(ex, 4, ez)) == 119 {
                end_portal_blocks += 1;
            }
        }
    }
    // Stand on a small step to capture the ignited 3×3 starry End Portal clearly!
    rig.send_cmd("/setblock 60 4 4 minecraft:stone");
    rig.send_cmd("/setblock 60 5 4 minecraft:stone");
    rig.tp_and_look(60.5, 6.0, 4.5, [60.5, 4.1, 8.5]);
    rig.capture_now("survival_end_portal_ignited");
    rig.assert_check(
        "stage6_12eye_end_portal_ignites_3x3",
        end_portal_blocks == 9,
        format!("inner end_portal (119) count = {end_portal_blocks}/9"),
    );

    // Walk/step into the ignited End Portal -> assert `session.dimension == 1` (The End)!
    rig.send_cmd("/tp QaHero 60.5 4.2 8.5");
    for _ in 0..25 {
        if rig.session.dimension == 1 {
            break;
        }
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    if rig.session.dimension == 1 {
        rig.wait_ticks(14);
    }
    let in_the_end = rig.session.dimension == 1;
    rig.capture_now("survival_entered_end_obsidian_platform");
    rig.assert_check(
        "stage6_entered_the_end_dimension",
        in_the_end && rig.session.health > 0.0,
        format!("dimension after End Portal = {}, hp={}", rig.session.dimension, rig.session.health),
    );

    // Fly over to the main End Island, locate/slay the Ender Dragon via real melee strike,
    // film its 200-tick rising glowing death beams, then verify the Exit Portal + Dragon Egg (`122`)!
    rig.send_cmd("/gamemode 1 QaHero");
    rig.session.capabilities.is_flying = true;
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/give QaHero minecraft:diamond_sword 1 0 {ench:[{id:16,lvl:1000}]}");
    rig.tp_and_look(0.0, 82.0, -18.0, [0.0, 80.0, 0.0]);
    rig.wait_ticks(12);

    let mut dragon_eid = rig
        .session
        .entities
        .iter()
        .find(|&(_, e)| matches!(e.kind, EntityKind::Mob(63)) && !e.is_dead)
        .map(|(&id, _)| id);
    if dragon_eid.is_none() {
        rig.send_cmd("/summon EnderDragon 0 82 0");
        rig.wait_ticks(8);
        dragon_eid = rig
            .session
            .entities
            .iter()
            .find(|&(_, e)| matches!(e.kind, EntityKind::Mob(63)) && !e.is_dead)
            .map(|(&id, _)| id);
    }

    let mut dragon_dying = false;
    let mut dragon_final_xz: (i32, i32) = (0, 0);
    if let Some(deid) = dragon_eid {
        // The parent is not a collidable target. Address the tracked body
        // just as the game's multipart entity raycast does. Sending the
        // parent ID would use the server's previously received camera angle.
        use valkyria_entities::dragon::BODY;
        let body_id = deid.checked_add(1 + BODY as i32).ok_or("invalid dragon part ID")?;
        let body_center = |rig: &QaRig| {
            let bounds = rig.session.entities.get(deid)?.dragon_part_boxes()?[BODY];
            Some([
                (bounds.min_x + bounds.max_x) * 0.5,
                (bounds.min_y + bounds.max_y) * 0.5,
                (bounds.min_z + bounds.max_z) * 0.5,
            ])
        };
        rig.select_hotbar(0);
        // Resolve the approach on the server and strike in packet order.
        // Waiting two ticks between teleport and attack lets the wings
        // knock the player out of melee reach. Keep the 12-tick gap
        // between attacks, ordinary damage and 200-tick death sequence.
        for _ in 0..6 {
            let Some(dp) = body_center(&rig) else {
                dragon_dying = true;
                break;
            };
            rig.look_at(dp);
            let _ = rig.session.client.send(ClientPacket::ChatMessage(
                "/tp QaHero @e[type=EnderDragon,c=1]".to_owned(),
            ));
            let _ = rig.session.client.send(ClientPacket::UseEntity {
                target_id: body_id,
                action: 1,
            });
            for _ in 0..12 {
                rig.step_one_real_tick(FrameInput::default(), None);
                let dying_now = rig.session.entities.get(deid).is_none_or(|e| e.is_dead)
                    || rig
                        .session
                        .extended_entities
                        .state(deid)
                        .is_some_and(|s| s.health <= 0.0);
                if dying_now {
                    dragon_dying = true;
                    break;
                }
            }
            if dragon_dying {
                break;
            }
        }

        // Back off to a scenic vantage and step through the 200-tick death-beam sequence!
        if let Some(dp) = rig.session.entities.get(deid).map(|e| [e.x, e.y, e.z]) {
            dragon_final_xz = (dp[0].floor() as i32, dp[2].floor() as i32);
            rig.tp_and_look(
                dp[0],
                dp[1] + 8.0,
                dp[2] - 18.0,
                [dp[0], dp[1] + 4.0, dp[2]],
            );
        }
        let mut captured_beams = false;
        for t in 0..230 {
            let cur_pos = rig.session.entities.get(deid).map(|e| [e.x, e.y, e.z]);
            match cur_pos {
                Some(dp) => {
                    dragon_final_xz = (dp[0].floor() as i32, dp[2].floor() as i32);
                    rig.look_at([dp[0], dp[1] + 2.5, dp[2]]);
                    let lbl = if t == 65 {
                        captured_beams = true;
                        Some("survival_dragon_death_beams")
                    } else if t == 145 {
                        Some("survival_dragon_death_beams_climax")
                    } else {
                        None
                    };
                    rig.step_one_real_tick(FrameInput::default(), lbl);
                }
                None => {
                    // Server destroyed dying dragon at tick 200 and built Exit Portal + Dragon Egg!
                    break;
                }
            }
        }
        if !captured_beams {
            rig.capture_now("survival_dragon_death_beams");
        }
    }

    // Wait a few ticks for Exit Portal & Dragon Egg block updates, then fly directly in front of it!
    rig.wait_ticks(10);
    let (pcx, pcz) = dragon_final_xz;
    rig.tp_and_look(
        pcx as f64 + 0.5,
        71.0,
        pcz as f64 - 8.0,
        [pcx as f64 + 0.5, 66.5, pcz as f64 + 0.5],
    );
    rig.wait_ticks(6);
    rig.capture_now("survival_exit_portal_dragon_egg");

    // Scan around `(pcx, 64..=70, pcz)` for Dragon Egg (`122`) and End Exit Portal (`119`)
    let mut found_dragon_egg = false;
    let mut found_exit_portal = false;
    for dx in -4..=4 {
        for dz in -4..=4 {
            for dy in 62..=72 {
                let bid = block_id(rig.world.get_block(pcx + dx, dy, pcz + dz));
                if bid == 122 {
                    found_dragon_egg = true;
                } else if bid == 119 {
                    found_exit_portal = true;
                }
            }
        }
    }
    rig.assert_check(
        "stage6_ender_dragon_slain_exit_portal_and_egg",
        dragon_eid.is_some() && dragon_dying && found_exit_portal && found_dragon_egg,
        format!(
            "dragon={dragon_eid:?}, entered_death={dragon_dying}, exit_portal_119={found_exit_portal}, dragon_egg_122={found_dragon_egg} near ({pcx}, 64..68, {pcz})"
        ),
    );

    rig.finish("survival-a2z")
}
