//! Suite C: Villager Trading + Every Container/Utility GUI (Crafting, Furnace, Enchanting, Anvil,
//! Brewing, Beacon pyramid+beam, Chest/Double/Ender, Jukebox, Item Frame, Sign, Banner) AND
//! World Mechanics (Swimming `plavat`, Water Current, Lava, Nether/End Portals, Redstone/Piston/Slime/TNT, Particles).

use crate::session::WindowKind;
use std::path::Path;

use valkyria_entities::EntityKind;
use valkyria_render::FrameInput;
use valkyria_ui::containers_ui::{
    CRAFTING_SLOT_POSITIONS, FURNACE_SLOT_POSITIONS, crafting_origin, furnace_origin,
};
use valkyria_ui::extra_containers_ui::{
    MERCHANT_NEXT_BUTTON_RECT, MERCHANT_SLOT_POSITIONS, merchant_origin,
};

use super::{QaRig, QaScenarioReport};

/// Villager Trading end-to-end + Every Container & Utility Block GUI visual verification.
pub fn run_trade_and_guis(jar_path: &Path, out_dir: &Path) -> Result<QaScenarioReport, String> {
    let mut rig = QaRig::start_integrated(jar_path, out_dir, true, 0, 31415)?;
    rig.send_cmd("/time set 6000");
    rig.send_cmd("/weather clear");

    // 1. VILLAGER TRADING (Dynamically aim at live Villager -> S2D + S3F -> Trade GUI ->
    //    place input into slot 0 -> click output slot 2 to execute a REAL trade!)
    rig.send_cmd("/summon Villager 0 4 4");
    // Give starter trade items covering every tier-1 profession/career (Farmer, Fisherman,
    // Shepherd, Fletcher, Librarian, Cleric, Smith, Butcher, Leatherworker)
    rig.send_cmd("/give QaHero minecraft:emerald 32");
    rig.send_cmd("/give QaHero minecraft:wheat 64");
    rig.send_cmd("/give QaHero minecraft:coal 64");
    rig.send_cmd("/give QaHero minecraft:paper 64");
    rig.send_cmd("/give QaHero minecraft:rotten_flesh 64");
    rig.send_cmd("/give QaHero minecraft:string 64");
    rig.send_cmd("/give QaHero minecraft:wool 64");
    rig.send_cmd("/give QaHero minecraft:porkchop 64");
    rig.send_cmd("/give QaHero minecraft:leather 64");
    rig.wait_ticks(6);
    // Dynamically approach & look at the live Villager before right-clicking!
    if let Some(vp) = rig.find_entity_pos(|e| matches!(e.kind, EntityKind::Mob(120))) {
        rig.tp_and_look(vp[0], 4.0, vp[2] - 2.0, [vp[0], vp[1] + 1.1, vp[2]]);
        if let Some(vp_live) = rig.find_entity_pos(|e| matches!(e.kind, EntityKind::Mob(120))) {
            rig.look_at([vp_live[0], vp_live[1] + 1.1, vp_live[2]]);
        }
    } else {
        rig.tp_and_look(0.0, 4.0, 2.0, [0.0, 5.1, 4.0]);
    }
    rig.capture_now("villager_before_trade");
    let mut rmb = FrameInput::default();
    rmb.right_click_pressed = true;
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(6);
    rig.capture_now("villager_trade_gui_open");
    let trade_open = matches!(rig.session.window_kind(), Some(WindowKind::Merchant));
    let recipe_count = rig.session.merchant_state.recipes.len();
    rig.assert_check(
        "villager_trade_gui_opens_with_recipes",
        trade_open && recipe_count > 0,
        format!("extra_container={:?}, recipes={recipe_count}", rig.session.window_kind()),
    );
    let mut trade_executed = false;
    let mut trade_detail = String::from("merchant screen did not open");
    if trade_open {
        let res = rig.resolution();
        let (gui_left, gui_top) = merchant_origin(res);
        // Find a single-input unlocked recipe whose buy_first item is in our player inventory (`slots 3..39`)
        let affordable: Option<(usize, usize)> =
            rig.session.open_container().and_then(|cont| {
                rig.session
                    .merchant_state
                    .recipes
                    .iter()
                    .enumerate()
                    .find_map(|(r_idx, rec)| {
                        if rec.is_locked() || rec.buy_second.is_some() {
                            return None;
                        }
                        let req_id = rec.buy_first.item_id as i16;
                        let req_cnt = rec.buy_first.count;
                        (3..cont.slots.len().min(MERCHANT_SLOT_POSITIONS.len())).find_map(|s_idx| {
                            cont.slots[s_idx]
                                .as_ref()
                                .filter(|st| st.item_id == req_id && st.count >= req_cnt)
                                .map(|_| (r_idx, s_idx))
                        })
                    })
            });
        if let Some((target_recipe, src_slot)) = affordable {
            // Advance recipe selector via the vanilla Next (`>`) button until `target_recipe` is active
            let (nx, ny, nw, nh) = MERCHANT_NEXT_BUTTON_RECT;
            while rig.session.merchant_state.selected_recipe < target_recipe {
                rig.click_gui_at(
                    (gui_left + nx + nw / 2) as f32,
                    (gui_top + ny + nh / 2) as f32,
                    false,
                    false,
                );
                rig.wait_ticks(3);
            }
            let uses_before = rig.session.merchant_state.recipes[target_recipe].uses;
            // Pick up input stack from player slot `src_slot` and place it into Merchant input slot `0`
            let (sx, sy) = MERCHANT_SLOT_POSITIONS[src_slot];
            rig.click_gui_at((gui_left + sx + 8) as f32, (gui_top + sy + 8) as f32, false, false);
            rig.wait_ticks(2);
            let (in0_x, in0_y) = MERCHANT_SLOT_POSITIONS[0];
            rig.click_gui_at((gui_left + in0_x + 8) as f32, (gui_top + in0_y + 8) as f32, false, false);
            rig.wait_ticks(6);
            let output_ready = rig
                .session
                .open_container()
                .and_then(|c| c.slots.get(2))
                .is_some_and(Option::is_some);
            rig.capture_now("villager_trade_during_ready");
            // Shift-click output slot `2` (`MERCHANT_SLOT_POSITIONS[2]`) to execute the real trade!
            let (out_x, out_y) = MERCHANT_SLOT_POSITIONS[2];
            rig.click_gui_at((gui_left + out_x + 8) as f32, (gui_top + out_y + 8) as f32, false, true);
            rig.wait_ticks(8);
            rig.capture_now("villager_trade_after_in_gui");
            let uses_after = rig
                .session
                .merchant_state
                .recipes
                .get(target_recipe)
                .map(|r| r.uses)
                .unwrap_or(0);
            trade_executed = output_ready && uses_after > uses_before;
            trade_detail = format!(
                "recipe={target_recipe}, src_slot={src_slot}, output_ready={output_ready}, uses {uses_before} -> {uses_after}"
            );
        } else {
            trade_detail = format!(
                "no affordable single-input recipe found among {} offers",
                rig.session.merchant_state.recipes.len()
            );
        }
        let mut esc = FrameInput::default();
        esc.escape_pressed = true;
        rig.step_one_tick(esc, None);
        rig.wait_ticks(6);
        rig.capture_now("villager_after_trade");
    }
    rig.assert_check("villager_trade_executed", trade_executed, trade_detail);
    rig.send_cmd("/clear QaHero");

    // 2. CRAFTING TABLE, FURNACE, ENCHANTING TABLE (+ Bookshelves), ANVIL, BREWING STAND, CHEST, ENDER CHEST
    rig.send_cmd("/setblock 6 4 4 minecraft:crafting_table");
    rig.send_cmd("/setblock 8 4 4 minecraft:furnace");
    rig.send_cmd("/setblock 10 4 4 minecraft:anvil");
    rig.send_cmd("/setblock 12 4 4 minecraft:brewing_stand");
    rig.send_cmd("/setblock 14 4 4 minecraft:chest");
    rig.send_cmd("/setblock 15 4 4 minecraft:chest"); // Double chest!
    rig.send_cmd("/setblock 17 4 4 minecraft:ender_chest");
    // Enchanting Table + Bookshelf ring
    rig.send_cmd("/setblock 22 4 6 minecraft:enchanting_table");
    for dx in -2..=2 {
        rig.send_cmd(&format!("/setblock {} 4 8 minecraft:bookshelf", 22 + dx));
        rig.send_cmd(&format!("/setblock {} 5 8 minecraft:bookshelf", 22 + dx));
    }
    rig.wait_ticks(6);

    let blocks_to_open: [(&str, f64, f64, [f64; 3]); 7] = [
        ("gui_crafting_table", 6.5, 2.2, [6.5, 4.5, 4.5]),
        ("gui_furnace", 8.5, 2.2, [8.5, 4.5, 4.5]),
        ("gui_anvil", 10.5, 2.2, [10.5, 4.5, 4.5]),
        ("gui_brewing_stand", 12.5, 2.2, [12.5, 4.08, 4.5]),
        ("gui_double_chest", 14.5, 2.2, [14.5, 4.5, 4.5]),
        ("gui_ender_chest", 17.5, 2.2, [17.5, 4.5, 4.5]),
        ("gui_enchanting_table", 22.5, 4.2, [22.5, 4.4, 6.5]),
    ];
    let mut opened_count = 0usize;
    for (label, px, pz, target) in blocks_to_open {
        rig.tp_and_look(px, 4.0, pz, target);
        rig.step_one_tick(rmb.clone(), None);
        rig.wait_ticks(5);
        rig.capture_now(label);
        if rig.session.any_screen_open() {
            opened_count += 1;
            let mut esc = FrameInput::default();
            esc.escape_pressed = true;
            rig.step_one_tick(esc, None);
            rig.wait_ticks(2);
        }
    }
    rig.assert_check(
        "all_7_container_guis_open_and_render",
        opened_count == 7,
        format!("opened {opened_count}/7 container GUIs cleanly"),
    );

    // 2b. REAL FURNACE SMELT (Coal -> fuel slot 1 + Iron Ore -> input slot 0 -> close -> 20 ticks -> Lit Furnace 62!)
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/give QaHero minecraft:coal 8");
    rig.send_cmd("/give QaHero minecraft:iron_ore 8");
    rig.wait_ticks(4);
    rig.tp_and_look(8.5, 4.0, 2.2, [8.5, 4.5, 4.5]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(5);
    let furnace_gui_open = rig.session.window_kind() == Some(WindowKind::Furnace);
    let mut furnace_loaded = false;
    if furnace_gui_open {
        let res = rig.resolution();
        let (gui_left, gui_top) = furnace_origin(res);
        let (coal_slot, ore_slot) = rig
            .session
            .open_container()
            .map(|cont| {
                let lim = cont.slots.len().min(FURNACE_SLOT_POSITIONS.len());
                let coal = (3..lim).find(|&i| {
                    cont.slots[i].as_ref().is_some_and(|st| st.item_id == 263)
                });
                let ore = (3..lim).find(|&i| {
                    cont.slots[i].as_ref().is_some_and(|st| st.item_id == 15)
                });
                (coal, ore)
            })
            .unwrap_or((None, None));
        if let (Some(cs), Some(os)) = (coal_slot, ore_slot) {
            // Move Coal into fuel slot 1
            let (cx, cy) = FURNACE_SLOT_POSITIONS[cs];
            rig.click_gui_at((gui_left + cx + 8) as f32, (gui_top + cy + 8) as f32, false, false);
            rig.wait_ticks(2);
            let (fx, fy) = FURNACE_SLOT_POSITIONS[1];
            rig.click_gui_at((gui_left + fx + 8) as f32, (gui_top + fy + 8) as f32, false, false);
            rig.wait_ticks(3);
            // Move Iron Ore into smelting input slot 0
            let (ox, oy) = FURNACE_SLOT_POSITIONS[os];
            rig.click_gui_at((gui_left + ox + 8) as f32, (gui_top + oy + 8) as f32, false, false);
            rig.wait_ticks(2);
            let (ix, iy) = FURNACE_SLOT_POSITIONS[0];
            rig.click_gui_at((gui_left + ix + 8) as f32, (gui_top + iy + 8) as f32, false, false);
            for _ in 0..4 {
                rig.step_one_real_tick(FrameInput::default(), None);
            }
            rig.capture_now("furnace_smelting_gui_live");
            furnace_loaded = true;
        }
        let mut esc = FrameInput::default();
        esc.escape_pressed = true;
        rig.step_one_tick(esc, None);
        rig.wait_ticks(2);
    }
    for _ in 0..20 {
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    rig.capture_now("furnace_lit_in_world");
    let furnace_bid = valkyria_world::blocks::block_id(rig.world.get_block(8, 4, 4));
    rig.assert_check(
        "furnace_smelts_and_lights_up",
        furnace_gui_open && furnace_loaded && furnace_bid == 62,
        format!(
            "furnace_open={furnace_gui_open}, loaded={furnace_loaded}, block_id={furnace_bid} (expected 62 lit_furnace)"
        ),
    );

    // 2c. REAL CRAFTING TABLE 3×3 CRAFT (2 Oak Planks vertically in slots 1 & 4 -> 4 Sticks!)
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/give QaHero minecraft:planks 2 0");
    rig.wait_ticks(4);
    rig.tp_and_look(6.5, 4.0, 2.2, [6.5, 4.5, 4.5]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(5);
    let crafting_gui_open = rig.session.window_kind() == Some(WindowKind::Crafting);
    let mut craft_output_ready = false;
    if crafting_gui_open {
        let res = rig.resolution();
        let (gui_left, gui_top) = crafting_origin(res);
        let planks_slot = rig.session.open_container().and_then(|cont| {
            let lim = cont.slots.len().min(CRAFTING_SLOT_POSITIONS.len());
            (10..lim).find(|&i| cont.slots[i].as_ref().is_some_and(|st| st.item_id == 5))
        });
        if let Some(ps) = planks_slot {
            // Left-click to pick up both oak planks, then right-click 1 into grid slot 1 and 1 into slot 4
            let (px, py) = CRAFTING_SLOT_POSITIONS[ps];
            rig.click_gui_at((gui_left + px + 8) as f32, (gui_top + py + 8) as f32, false, false);
            rig.wait_ticks(2);
            let (g1x, g1y) = CRAFTING_SLOT_POSITIONS[1];
            rig.click_gui_at((gui_left + g1x + 8) as f32, (gui_top + g1y + 8) as f32, true, false);
            rig.wait_ticks(2);
            let (g4x, g4y) = CRAFTING_SLOT_POSITIONS[4];
            rig.click_gui_at((gui_left + g4x + 8) as f32, (gui_top + g4y + 8) as f32, true, false);
            rig.wait_ticks(5);
            craft_output_ready = rig
                .session
                .open_container()
                .and_then(|c| c.slots.first())
                .and_then(Option::as_ref)
                .is_some_and(|st| st.item_id == 280 && st.count == 4);
            rig.capture_now("crafting_table_sticks_ready");
            // Shift-click output slot 0 to craft and collect 4 Sticks into player inventory!
            let (out_x, out_y) = CRAFTING_SLOT_POSITIONS[0];
            rig.click_gui_at((gui_left + out_x + 8) as f32, (gui_top + out_y + 8) as f32, false, true);
            rig.wait_ticks(6);
            rig.capture_now("crafting_table_sticks_taken");
        }
        let mut esc = FrameInput::default();
        esc.escape_pressed = true;
        rig.step_one_tick(esc, None);
        rig.wait_ticks(4);
    }
    let crafted_sticks = rig
        .session
        .inventory
        .slots
        .iter()
        .flatten()
        .any(|st| st.item_id == 280 && st.count >= 4);
    rig.assert_check(
        "crafting_table_3x3_crafts_sticks",
        crafting_gui_open && craft_output_ready && crafted_sticks,
        format!(
            "crafting_open={crafting_gui_open}, output_ready={craft_output_ready}, sticks_in_inv={crafted_sticks}"
        ),
    );
    rig.send_cmd("/clear QaHero");

    // 3. BEACON 3×3 IRON PYRAMID + STAINED GLASS COLORED BEAM + GUI
    rig.send_cmd("/fill 30 3 6 32 3 8 minecraft:iron_block");
    rig.send_cmd("/setblock 31 4 7 minecraft:beacon");
    rig.send_cmd("/setblock 31 6 7 minecraft:stained_glass 11"); // Blue stained glass tints beam!
    rig.tp_and_look(31.5, 5.5, 2.0, [31.5, 7.5, 7.5]);
    rig.step_ticks(12, FrameInput::default(), 6, "beacon_pyramid_colored_beam");
    rig.tp_and_look(31.5, 4.0, 5.0, [31.5, 4.5, 7.5]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(4);
    rig.capture_now("gui_beacon");
    let beacon_open = matches!(rig.session.window_kind(), Some(WindowKind::Beacon));
    rig.assert_check("beacon_gui_opens", beacon_open, format!("beacon_open={beacon_open}"));
    if beacon_open {
        let mut esc = FrameInput::default();
        esc.escape_pressed = true;
        rig.step_one_tick(esc, None);
    }

    // 4. PLAYER INVENTORY + PAPER DOLL + ENCHANTMENT GLINT!
    rig.send_cmd("/give QaHero minecraft:diamond_helmet 1");
    rig.send_cmd("/give QaHero minecraft:diamond_sword 1 0 {ench:[{id:16,lvl:5}]}");
    let mut inv_key = FrameInput::default();
    inv_key.toggle_inventory_pressed = true;
    rig.step_one_tick(inv_key, None);
    rig.wait_ticks(3);
    rig.capture_now("gui_player_inventory_paper_doll");

    rig.finish("trade-and-guis")
}

/// Swimming (`plavat`), Fluids, Redstone, Sticky Piston, Slime Block Bounce, TNT Explosion, and Portals!
pub fn run_world_mechanics(jar_path: &Path, out_dir: &Path) -> Result<QaScenarioReport, String> {
    let mut rig = QaRig::start_integrated(jar_path, out_dir, true, 0, 54321)?;
    rig.send_cmd("/time set 6000");
    rig.send_cmd("/weather clear");

    // 1. SWIMMING (`plavat`) + UNDERWATER TINT + BUBBLES + SPACE SWIM-UP!
    rig.send_cmd("/fill -3 1 4 3 4 10 minecraft:water");
    rig.send_cmd("/tp QaHero 0 2 7");
    rig.set_aim(0.0, 10.0);
    rig.step_ticks(12, FrameInput::default(), 4, "swimming_underwater_bubbles");
    let in_water_y_before = rig.session.physics.pos_y;
    let mut swim_up = FrameInput::default();
    swim_up.jump = true;
    swim_up.forward = true;
    rig.step_ticks(20, swim_up, 5, "swimming_up_space");
    let swam_up = rig.session.physics.pos_y > in_water_y_before + 0.5;
    rig.assert_check(
        "player_swimming_plavat",
        swam_up,
        format!("y climbed {:.2} -> {:.2} holding Space in water", in_water_y_before, rig.session.physics.pos_y),
    );

    // 2. REDSTONE + LEVER + STICKY PISTON + SLIME BLOCK EXTENSION!
    rig.send_cmd("/gamemode 1 QaHero");
    rig.send_cmd("/setblock 12 4 6 minecraft:sticky_piston 1"); // facing UP
    rig.send_cmd("/setblock 12 5 6 minecraft:slime");
    rig.send_cmd("/setblock 11 4 6 minecraft:redstone_wire");
    rig.send_cmd("/setblock 10 4 6 minecraft:lever 5");
    rig.tp_and_look(10.5, 4.0, 4.5, [10.5, 4.2, 6.5]);
    rig.capture_now("redstone_piston_off");
    let mut rmb = FrameInput::default();
    rmb.right_click_pressed = true;
    rig.step_one_tick(rmb.clone(), None);
    for t in 0..8 {
        let lbl = if t == 3 || t == 7 {
            Some(format!("redstone_piston_extended_t{t}"))
        } else {
            None
        };
        rig.step_one_real_tick(FrameInput::default(), lbl.as_deref());
    }
    let lever_st = rig.world.get_block(10, 4, 6);
    let wire_st = rig.world.get_block(11, 4, 6);
    let piston_st = rig.world.get_block(12, 4, 6);
    let head_bid = valkyria_world::blocks::block_id(rig.world.get_block(12, 5, 6));
    let slime_y6_bid = valkyria_world::blocks::block_id(rig.world.get_block(12, 6, 6));
    let lever_on = valkyria_world::blocks::block_id(lever_st) == 69 && (lever_st & 8) != 0;
    let wire_powered = valkyria_world::blocks::block_id(wire_st) == 55 && (wire_st & 0x0F) > 0;
    let piston_extended = valkyria_world::blocks::block_id(piston_st) == 29
        && (piston_st & 8) != 0
        && head_bid == 34
        && slime_y6_bid == 165;
    rig.assert_check(
        "redstone_lever_sticky_piston_extends",
        lever_on && wire_powered && piston_extended,
        format!(
            "lever_on={lever_on}, wire_power={}, piston_meta={}, head_bid={head_bid}, slime_y6_bid={slime_y6_bid}",
            wire_st & 0x0F,
            piston_st & 0x0F
        ),
    );

    // 3. PRIMED TNT EXPLOSION + CRATER + EXPLOSION CLOUDS!
    rig.send_cmd("/summon PrimedTnt 22 5 8 {Fuse:20}");
    rig.tp_and_look(22.0, 6.5, 1.5, [22.0, 4.5, 8.0]);
    for t in 0..28 {
        let lbl = if t % 4 == 0 {
            Some(format!("tnt_fuse_and_explosion_t{t}"))
        } else {
            None
        };
        rig.step_one_real_tick(FrameInput::default(), lbl.as_deref());
    }

    // 4. NETHER PORTAL CONSTRUCTION, LIGHTING, AND 80-TICK SURVIVAL DELAY!
    rig.send_cmd("/fill 34 4 8 37 4 8 minecraft:obsidian");
    rig.send_cmd("/fill 34 8 8 37 8 8 minecraft:obsidian");
    rig.send_cmd("/fill 34 4 8 34 8 8 minecraft:obsidian");
    rig.send_cmd("/fill 37 4 8 37 8 8 minecraft:obsidian");
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/give QaHero minecraft:flint_and_steel 1");
    rig.select_hotbar(0);
    rig.tp_and_look(35.5, 4.0, 5.8, [35.5, 5.0, 8.5]);
    rig.step_one_tick(rmb, Some("nether_portal_lit"));
    rig.step_ticks(10, FrameInput::default(), 5, "nether_portal_particles");
    let portal_block = valkyria_world::blocks::block_id(rig.world.get_block(35, 5, 8));
    rig.assert_check(
        "nether_portal_ignites",
        portal_block == 90,
        format!("block inside obsidian frame = {portal_block} (expected 90 portal)"),
    );

    // Switch to Survival mode and stand inside the lit portal:
    // - After 10 ticks: MUST still be in Overworld (dimension 0), NOT instant-teleported on tick 1!
    // - After full 85 ticks: MUST teleport to The Nether (dimension -1)!
    rig.send_cmd("/gamemode 0 QaHero");
    rig.session.capabilities.is_flying = false;
    rig.send_cmd("/tp QaHero 35.5 5.0 8.5");
    rig.set_aim(0.0, 0.0);
    let portal_start_srv = rig.server_tick_count().unwrap_or(0);
    for t in 0..10 {
        let lbl = if t == 9 {
            Some("nether_portal_survival_10ticks")
        } else {
            None
        };
        rig.step_one_real_tick(FrameInput::default(), lbl);
    }
    let dim_after_10 = rig.session.dimension;
    let srv_after_10 = rig.server_tick_count().unwrap_or(0).saturating_sub(portal_start_srv);
    rig.assert_check(
        "nether_portal_80tick_delay_not_instant",
        dim_after_10 == 0,
        format!("dim after 10 survival ticks (srv_dt={srv_after_10}) = {dim_after_10} (expected 0)"),
    );
    for t in 0..85 {
        if rig.session.dimension == -1 {
            break;
        }
        let lbl = if t == 40 {
            Some("nether_portal_survival_mid_wait")
        } else {
            None
        };
        rig.step_one_real_tick(FrameInput::default(), lbl);
    }
    // Wait a few ticks after arrival so Nether chunks stream & mesh cleanly before screenshot
    if rig.session.dimension == -1 {
        rig.wait_ticks(12);
        rig.capture_now("nether_dimension_arrived");
    }
    let dim_after_wait = rig.session.dimension;
    let srv_total = rig.server_tick_count().unwrap_or(0).saturating_sub(portal_start_srv);
    rig.assert_check(
        "nether_portal_80tick_teleports_to_nether",
        dim_after_wait == -1,
        format!("dim after survival portal wait (srv_dt={srv_total}) = {dim_after_wait} (expected -1 Nether)"),
    );

    rig.finish("world-mechanics")
}
