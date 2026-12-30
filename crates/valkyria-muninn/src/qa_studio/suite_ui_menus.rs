//! Suite F: Wave 5C & 6C Visuals, Overlays & Interactive GUIs Showcase (`--qa-studio ui-menus`)!
//!
//! 1. **Tab List 8×8 Player Skin Heads & `Dinnerbone` Flip**:
//!    Connect secondary `QaPeerBot` peers named `"Dinnerbone"` and `"Alex"`, attach a List
//!    scoreboard objective (`kills`), hold `Tab` (`tab_down = true`), and capture
//!    `"ui_tab_list_8x8_heads_dinnerbone"`.
//! 2. **F3 Debug Overlay + F3+B Hitboxes + F3+H Advanced Tooltips**:
//!    Toggle F3 (`f3_pressed`) + F3+B (`f3_b_pressed`) near a Pig, shaded Zombie & ArmorStand
//!    (`"ui_f3_debug_and_hitboxes"`), then toggle F3+H (`f3_h_pressed`), open Survival Inventory
//!    and hover Potion (`"When Applied:"`), Music Disc (`2256`), Written Book (`387`), and
//!    Filled Map (`358`) (`"ui_f3h_tooltips"`).
//! 3. **Sign Editor (`C12` >15 narrow chars) + Written Book JSON (`clickEvent`/`hoverEvent`)**:
//!    Place a Sign (`323` -> `63`), type 18 narrow `'i'` chars (`"iiiiiiiiiiiiiiiiii"` <= 90px!) +
//!    confirm `"Done"` -> assert `TileEntityData::Sign` preserves all 18 chars! Open a Written
//!    Book with JSON `clickEvent` (`change_page`) + `hoverEvent` (`show_text`) -> hover to capture
//!    `"ui_written_book_json"`, then click to jump cleanly to Page 2!
//! 4. **Local Player Invisibility (`Potion 14`)**:
//!    Equip full Diamond Armor + Enchanted Diamond Sword, switch to F5 (`set_f5(1)`), apply
//!    Invisibility (`/effect QaHero 14 30 0`) -> assert `session.is_self_invisible()`, capture
//!    F5 (`"ui_invisibility_f5_armor_only"`), 1st-person empty hand
//!    (`"ui_invisibility_1st_person_no_arm"`), and Inventory Paper Doll
//!    (`"ui_invisibility_paper_doll"`).
//! 5. **TESR Breaking Cracks + Note Block (`S24` + `S29`) + Rain Splashes (`WaterDrop` 39)**:
//!    Hold left-click on a Chest (`54`) for ~12 ticks -> assert `!active_block_cracks().is_empty()`
//!    and capture `"ui_chest_tesr_breaking_cracks"`; place Note Block (`25`) on Stone (`1`), click
//!    and assert `EnumParticleTypes::Note` (23); trigger `/weather rain`, step 24 real ticks,
//!    assert `EnumParticleTypes::WaterDrop` (39) splashes and capture
//!    `"ui_rain_splashes_and_clouds"`.

use std::path::Path;

use valkyria_core::BlockPos;
use valkyria_entities::EntityKind;
use valkyria_nbt::{ItemStack, NbtCompound, NbtTag};
use valkyria_particles::vanilla_particles::EnumParticleTypes;
use valkyria_protocol::ClientPacket;
use valkyria_render::FrameInput;
use valkyria_ui::screens::{
    INVENTORY_SLOT_POSITIONS, inventory_origin,
};
use valkyria_world::tile_entity_store::TileEntityData;

use super::{QaRig, QaScenarioReport};

/// Build an authentic 1.8.9 Written Book (`387`) with rich JSON `clickEvent` + `hoverEvent` pages.
fn make_json_written_book() -> ItemStack {
    let page1 = r#"{"text":"","extra":[{"text":"Click for Page 2","color":"dark_blue","underlined":true,"clickEvent":{"action":"change_page","value":"2"},"hoverEvent":{"action":"show_text","value":{"text":"Jump to Chapter II!","color":"gold"}}},{"text":"\n\nHover tooltip + JSON clickEvent verified!","color":"black"}]}"#;
    let page2 = r#"{"text":"Chapter II:\nJSON clickEvent jumped straight to Page 2!","color":"dark_green","bold":true}"#;
    let mut nbt = NbtCompound::new();
    nbt.set_string("title", "Valkyria Tome");
    nbt.set_string("author", "QaHero");
    nbt.set_list(
        "pages",
        vec![
            NbtTag::String(page1.to_owned()),
            NbtTag::String(page2.to_owned()),
        ],
    );
    ItemStack::with_nbt(387, 1, 0, nbt)
}

/// Run the Wave 5C & 6C Visuals, Overlays & Interactive GUIs Showcase (`--qa-studio ui-menus`).
pub fn run_ui_menus(jar_path: &Path, out_dir: &Path) -> Result<QaScenarioReport, String> {
    let mut rig = QaRig::start_integrated(jar_path, out_dir, true, 0, 56_2026)?;
    rig.send_cmd("/time set 6000");
    rig.send_cmd("/weather clear");
    rig.send_cmd("/gamerule doDaylightCycle false");

    let mut rmb = FrameInput::default();
    rmb.right_click_pressed = true;

    // 1. TAB LIST 8×8 PLAYER SKIN HEADS & `Dinnerbone` FLIP
    let mut dinnerbone = rig.spawn_peer("Dinnerbone")?;
    let mut alex = rig.spawn_peer("Alex")?;
    rig.send_cmd("/tp QaHero 0.5 4 0.5");
    rig.send_cmd("/tp Dinnerbone -0.5 4 4.0");
    rig.send_cmd("/tp Alex 1.8 4 4.0");
    rig.send_cmd("/scoreboard objectives add kills dummy Kills");
    rig.send_cmd("/scoreboard objectives setdisplay list kills");
    rig.send_cmd("/scoreboard players set QaHero kills 12");
    rig.send_cmd("/scoreboard players set Dinnerbone kills 7");
    rig.send_cmd("/scoreboard players set Alex kills 3");
    for _ in 0..10 {
        dinnerbone.step(FrameInput::default());
        alex.step(FrameInput::default());
        rig.step_one_tick(FrameInput::default(), None);
    }
    rig.look_at([0.5, 4.9, 4.0]);

    // Hold Tab (`tab_down = true`) -> capture 8×8 skin heads, list scoreboard scores & upside-down Dinnerbone!
    let mut tab_inp = FrameInput::default();
    tab_inp.tab_down = true;
    dinnerbone.step(FrameInput::default());
    alex.step(FrameInput::default());
    rig.step_one_tick(tab_inp.clone(), None);
    dinnerbone.step(FrameInput::default());
    alex.step(FrameInput::default());
    rig.step_one_tick(tab_inp, Some("ui_tab_list_8x8_heads_dinnerbone"));

    let tab_count = rig.session.tab_players.len();
    let has_dinnerbone_tab = rig
        .session
        .tab_players
        .values()
        .any(|p| p.name == "Dinnerbone");
    let has_dinnerbone_world = rig.session.entities.iter().any(|(_, e)| {
        matches!(&e.kind, EntityKind::Player { name, .. } if name == "Dinnerbone") && !e.is_dead
    });
    let list_obj_ok = rig.session.scoreboard.display_slots[0].as_deref() == Some("kills");
    rig.assert_check(
        "ui_tab_list_8x8_heads_and_dinnerbone",
        tab_count >= 3 && has_dinnerbone_tab && has_dinnerbone_world && list_obj_ok,
        format!(
            "tab_players={tab_count}, dinnerbone_tab={has_dinnerbone_tab}, dinnerbone_world={has_dinnerbone_world}, list_slot={:?}",
            rig.session.scoreboard.display_slots[0]
        ),
    );
    drop(dinnerbone);
    drop(alex);
    rig.wait_ticks(4);

    // 2. F3 DEBUG OVERLAY + F3+B HITBOXES + F3+H ADVANCED TOOLTIPS
    rig.send_cmd("/fill 9 7 5 11 7 7 minecraft:stone"); // Shade canopy so Zombie never burns
    rig.send_cmd("/summon Pig 8 4 6");
    rig.send_cmd("/summon Zombie 10 4 6");
    rig.send_cmd("/summon ArmorStand 12 4 6");
    rig.tp_and_look(10.0, 4.0, 1.4, [10.0, 4.9, 6.0]);
    rig.wait_ticks(6);

    // Toggle F3 debug overlay & F3+B entity hitboxes via real FrameInput key presses
    let mut f3_inp = FrameInput::default();
    f3_inp.f3_pressed = true;
    rig.step_one_tick(f3_inp, None);
    let mut f3b_inp = FrameInput::default();
    f3b_inp.f3_b_pressed = true;
    rig.step_one_tick(f3b_inp, None);
    rig.wait_ticks(2);

    let f3_active = rig.session.f3_debug_open && rig.session.ui_toggles.debug_screen;
    let hitboxes_active = rig.session.ui_toggles.show_entity_hitboxes;
    rig.capture_now("ui_f3_debug_and_hitboxes");

    // Toggle F3 & F3+B off cleanly before opening F3+H inventory tooltips
    let mut f3_off = FrameInput::default();
    f3_off.f3_pressed = true;
    rig.step_one_tick(f3_off, None);
    let mut f3b_off = FrameInput::default();
    f3b_off.f3_b_pressed = true;
    rig.step_one_tick(f3b_off, None);

    // Toggle F3+H Advanced Tooltips ON
    let mut f3h_inp = FrameInput::default();
    f3h_inp.f3_h_pressed = true;
    rig.step_one_tick(f3h_inp, None);
    let advanced_tooltips_on = rig.session.advanced_tooltips;

    // Give Potion (Swiftness 373:8194), Music Disc (2256), Written Book (387), Filled Map (358)
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/gamemode 0 QaHero");
    rig.send_cmd("/give QaHero minecraft:potion 1 8194");
    rig.send_cmd("/give QaHero minecraft:record_13 1");
    rig.send_cmd(
        r#"/give QaHero minecraft:written_book 1 0 {title:"Tome",author:"Notch",pages:["{\"text\":\"Hi\"}"]}"#,
    );
    rig.send_cmd("/give QaHero minecraft:filled_map 1 0");
    rig.wait_ticks(5);

    // Open Survival Player Inventory (`E`) and hover over all 4 items with F3+H active!
    let mut open_inv = FrameInput::default();
    open_inv.toggle_inventory_pressed = true;
    rig.step_one_tick(open_inv, None);
    rig.wait_ticks(3);

    let inv_opened = rig.session.any_screen_open();
    let res = rig.resolution();
    let scale = res.scale_factor as f32;
    let (inv_left, inv_top) = inventory_origin(res);

    let tooltip_slots: [(usize, &str); 4] = [
        (36, "ui_f3h_tooltips"),              // Swiftness Potion ("When Applied:" + #0373/8194)
        (37, "ui_f3h_tooltip_music_disc"),    // Music Disc 13 (2256)
        (38, "ui_f3h_tooltip_written_book"),  // Written Book (387)
        (39, "ui_f3h_tooltip_filled_map"),    // Filled Map (358)
    ];
    for (slot_idx, label) in tooltip_slots {
        let (sx, sy) = INVENTORY_SLOT_POSITIONS[slot_idx];
        let mut hover = FrameInput::default();
        hover.mouse_x_px = (inv_left + sx + 8) as f32 * scale;
        hover.mouse_y_px = (inv_top + sy + 8) as f32 * scale;
        rig.step_one_tick(hover, Some(label));
    }
    rig.close_screen(3);
    let has_all_4_items = rig.session.inventory.slots[36]
        .as_ref()
        .is_some_and(|s| s.item_id == 373)
        && rig.session.inventory.slots[37]
            .as_ref()
            .is_some_and(|s| s.item_id == 2256)
        && rig.session.inventory.slots[38]
            .as_ref()
            .is_some_and(|s| s.item_id == 387)
        && rig.session.inventory.slots[39]
            .as_ref()
            .is_some_and(|s| s.item_id == 358);
    rig.assert_check(
        "ui_f3_hitboxes_and_f3h_tooltips",
        f3_active && hitboxes_active && advanced_tooltips_on && inv_opened && has_all_4_items,
        format!(
            "f3={f3_active}, hitboxes={hitboxes_active}, f3h={advanced_tooltips_on}, inv_open={inv_opened}, items4={has_all_4_items}"
        ),
    );

    // 3. SIGN EDITOR (`C12` >15 NARROW CHARS) + WRITTEN BOOK JSON (`clickEvent`/`hoverEvent`)
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/give QaHero minecraft:sign 1");
    rig.wait_ticks(4);
    rig.select_hotbar(0);
    rig.tp_and_look(20.5, 4.0, 3.8, [20.5, 3.98, 6.5]);
    rig.step_one_real_tick(rmb.clone(), None);
    rig.wait_ticks(5);

    let sign_editor_opened = rig.session.sign_editor.is_some();
    let narrow_18 = "iiiiiiiiiiiiiiiiii"; // 18 narrow 'i' chars (<= 90px vanilla width limit!)
    if sign_editor_opened {
        let mut type_line0 = FrameInput::default();
        type_line0.typed_chars = narrow_18.chars().collect();
        rig.step_one_tick(type_line0, None);
        let mut nl = FrameInput::default();
        nl.enter_pressed = true;
        rig.step_one_tick(nl, None);
        let mut type_line1 = FrameInput::default();
        type_line1.typed_chars = "18 Narrow OK".chars().collect();
        rig.step_one_tick(type_line1, None);
        rig.capture_now("ui_sign_editor_18_narrow_chars");

        // Click `"Done"` button `(sw/2 - 100, sh/4 + 120, 200, 20)` -> sends `C12 UpdateSign`!
        let done_x = (res.scaled_width as i32 / 2) as f32;
        let done_y = (res.scaled_height as i32 / 4 + 130) as f32;
        rig.click_gui_at(done_x, done_y, false, false);
        rig.wait_ticks(6);
    }
    let sign_pos = BlockPos::new(20, 4, 6);
    let sign_line0: Option<String> = match rig.session.tile_entities.get(sign_pos) {
        Some(TileEntityData::Sign { lines }) => Some(lines[0].clone()),
        _ => None,
    };
    rig.tp_and_look(20.5, 4.0, 4.4, [20.5, 4.65, 6.5]);
    rig.capture_now("ui_sign_placed_in_world");
    rig.assert_check(
        "ui_sign_editor_18_narrow_chars_c12",
        sign_editor_opened && sign_line0.as_deref() == Some(narrow_18),
        format!(
            "editor_opened={sign_editor_opened}, line0={sign_line0:?} (len={})",
            sign_line0.as_ref().map_or(0, String::len)
        ),
    );

    // Written Book JSON (`clickEvent` + `hoverEvent`) delivered via Creative `C10` so full JSON is never truncated at 100 chars!
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/gamemode 1 QaHero");
    rig.wait_ticks(3);
    let json_book = make_json_written_book();
    let _ = rig
        .session
        .client
        .send(ClientPacket::CreativeInventoryAction {
            slot: 36,
            item: Some(json_book),
        });
    rig.wait_ticks(5);
    rig.send_cmd("/gamemode 0 QaHero");
    rig.wait_ticks(3);

    // Right-click the held Written Book -> open `BookScreenState` -> hover for `hoverEvent` -> click for `clickEvent`!
    rig.select_hotbar(0);
    rig.set_aim(0.0, -25.0); // Look up into clear sky so right-click uses held Written Book in air
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(3);

    let book_opened = rig.session.book_screen.is_some();
    let has_json_spans = rig
        .session
        .book_screen
        .as_ref()
        .is_some_and(|b| b.current_json_lines().is_some());
    let mut clicked_to_page2 = false;
    if book_opened {
        let book_left = (res.scaled_width as i32 - 192) / 2;
        let span_gx = (book_left + 52) as f32;
        let span_gy = (2 + 32 + 4) as f32;
        // Hover over the JSON span so `hoverEvent` ("Jump to Chapter II!") tooltip renders!
        let mut hover_book = FrameInput::default();
        hover_book.mouse_x_px = span_gx * scale;
        hover_book.mouse_y_px = span_gy * scale;
        rig.step_one_tick(hover_book, Some("ui_written_book_json"));

        // Click the JSON `clickEvent` (`change_page` -> 2) and verify `curr_page` jumps to 1!
        rig.click_gui_at(span_gx, span_gy, false, false);
        rig.wait_ticks(2);
        clicked_to_page2 = rig
            .session
            .book_screen
            .as_ref()
            .is_some_and(|b| b.curr_page == 1);
        rig.capture_now("ui_written_book_json_page2");
        rig.close_screen(3);
    }
    rig.assert_check(
        "ui_written_book_json_hover_and_click",
        book_opened && has_json_spans && clicked_to_page2,
        format!(
            "book_opened={book_opened}, json_spans={has_json_spans}, click_jumped_page2={clicked_to_page2}"
        ),
    );

    // 4. LOCAL PLAYER INVISIBILITY (`Potion 14`)
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/replaceitem entity QaHero slot.armor.head diamond_helmet");
    rig.send_cmd("/replaceitem entity QaHero slot.armor.chest diamond_chestplate");
    rig.send_cmd("/replaceitem entity QaHero slot.armor.legs diamond_leggings");
    rig.send_cmd("/replaceitem entity QaHero slot.armor.feet diamond_boots");
    rig.send_cmd("/give QaHero minecraft:diamond_sword 1 0 {ench:[{id:16,lvl:5}]}");
    rig.send_cmd("/effect QaHero 14 30 0"); // Invisibility (Potion 14)
    rig.wait_ticks(6);

    rig.select_hotbar(0); // Enchanted Diamond Sword
    rig.tp_and_look(25.5, 4.0, 4.0, [25.5, 4.8, 10.0]);
    rig.set_f5(1);
    rig.wait_ticks(3);
    let self_invisible = rig.session.is_self_invisible();
    let has_invis_potion = rig.session.potions.has_effect(14);
    rig.capture_now("ui_invisibility_f5_armor_only");

    // 1st-person empty hand (bare arm hidden when invisible!)
    rig.set_f5(0);
    rig.select_hotbar(8); // Empty hotbar slot
    rig.wait_ticks(3);
    rig.capture_now("ui_invisibility_1st_person_no_arm");

    // Survival Inventory Paper Doll while invisible (floating Diamond Armor on invisible paper doll!)
    let mut open_inv2 = FrameInput::default();
    open_inv2.toggle_inventory_pressed = true;
    rig.step_one_tick(open_inv2, None);
    rig.wait_ticks(3);
    rig.capture_now("ui_invisibility_paper_doll");
    rig.close_screen(3);
    rig.send_cmd("/effect QaHero clear");
    rig.wait_ticks(4);

    rig.assert_check(
        "ui_local_player_invisibility_potion14",
        self_invisible && has_invis_potion,
        format!("is_self_invisible={self_invisible}, has_effect_14={has_invis_potion}"),
    );

    // 5. TESR BREAKING CRACKS + NOTE BLOCK (`S24` + `S29`) + RAIN SPLASHES (`WaterDrop` 39)
    // 5a. Hold left-click on Chest (54) for ~12 ticks -> capture TESR breaking cracks!
    rig.send_cmd("/setblock 30 4 6 minecraft:chest 2");
    rig.wait_ticks(4);
    rig.select_hotbar(8); // Empty hand in Survival so Chest cracks slowly & visibly
    rig.tp_and_look(30.5, 4.0, 3.8, [30.5, 4.45, 6.5]);

    let mut start_crack = FrameInput::default();
    start_crack.left_click_pressed = true;
    start_crack.left_mouse_down = true;
    rig.step_one_real_tick(start_crack, None);
    let mut hold_crack = FrameInput::default();
    hold_crack.left_mouse_down = true;
    for _ in 0..11 {
        rig.step_one_real_tick(hold_crack.clone(), None);
    }
    let active_cracks = rig.session.active_block_cracks();
    let has_chest_crack = active_cracks
        .iter()
        .any(|&(pos, _)| pos == BlockPos::new(30, 4, 6));
    // Capture WITH `left_mouse_down = true` so the live crack overlay stays active on this exact frame!
    rig.step_one_tick(hold_crack, Some("ui_chest_tesr_breaking_cracks"));
    let mut rel_crack = FrameInput::default();
    rel_crack.left_click_released = true;
    rig.step_one_tick(rel_crack, None);
    rig.assert_check(
        "ui_chest_tesr_breaking_cracks",
        !active_cracks.is_empty() && has_chest_crack,
        format!("active_block_cracks={active_cracks:?}"),
    );

    // 5b. Note Block (`25`) on Stone (`1`) -> right-click -> verify `S24` / `EnumParticleTypes::Note` (23)!
    rig.send_cmd("/setblock 34 3 6 minecraft:stone");
    rig.send_cmd("/setblock 34 4 6 minecraft:noteblock");
    rig.send_cmd("/setblock 34 5 6 minecraft:air");
    rig.wait_ticks(4);
    rig.tp_and_look(34.5, 4.0, 3.8, [34.5, 4.5, 6.5]);
    rig.step_one_real_tick(rmb, None);
    let mut saw_note_particle = false;
    for t in 0..6 {
        if rig
            .session
            .vanilla_particles
            .particles()
            .any(|p| p.kind == EnumParticleTypes::Note)
        {
            saw_note_particle = true;
        }
        let lbl = if t == 1 {
            Some("ui_noteblock_s24_note_particle")
        } else {
            None
        };
        rig.step_one_real_tick(FrameInput::default(), lbl);
    }
    rig.assert_check(
        "ui_noteblock_s24_and_note_particle",
        saw_note_particle,
        format!("saw EnumParticleTypes::Note(23) = {saw_note_particle}"),
    );

    // 5c. Trigger `/weather rain`, look at ground/water -> step 60 ticks so rain ramps up & `WaterDrop` (39) splashes!
    rig.send_cmd("/fill 38 3 5 42 3 9 minecraft:water");
    rig.send_cmd("/weather rain");
    rig.tp_and_look(40.5, 4.0, 2.2, [40.5, 3.8, 7.5]);
    let mut saw_water_drop = false;
    for _ in 0..60 {
        rig.step_one_tick(FrameInput::default(), None);
        if rig
            .session
            .vanilla_particles
            .particles()
            .any(|p| p.kind == EnumParticleTypes::WaterDrop)
        {
            saw_water_drop = true;
        }
    }
    let raining = rig.session.weather.raining;
    let rain_strength = rig.session.weather.rain_strength;
    rig.capture_now("ui_rain_splashes_and_clouds");
    rig.assert_check(
        "ui_rain_waterdrop_splashes_and_clouds",
        raining && rain_strength > 0.1 && saw_water_drop,
        format!(
            "raining={raining}, rain_strength={rain_strength:.2}, saw_water_drop_39={saw_water_drop}"
        ),
    );

    rig.finish("ui-menus")
}
