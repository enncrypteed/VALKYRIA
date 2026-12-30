//! Run `--qa-studio wave9-mechanics` against the integrated server over protocol 47.
//! The ten stages cover the following interactions.
//! 1. **Textured Sign Editor (`textures/entity/sign.png`) & 3D Formatted Sign** (`§l§4Wave 10` / `§oCP437 £°█`).
//! 2. **Piston vs Placed Anvil (`145`, immovable) & Red Carpet (`171:14`, pushed intact)**.
//! 3. **Dry Sponge (`19:0`) -> Wet Sponge (`19:1`) Absorption & Dispenser Water Bucket Washing Torch**.
//! 4. **Dispenser Firework Rocket (`401`) Launch + `FIREWORKS_SPARK` Trail/Burst & Falling Anvil (`145`) Mid-Air Model**.
//! 5. **Minecart Special Visuals** (Hopper `data=5` 7-cuboid funnel, Spawner `bid=52` spinning mini-mob, TNT `data=3`).
//! 6. **Ghast "Return to Sender" (`achievement.ghast` toast!)** — reflect live Ghast Fireball back into Ghast.
//! 7. **Silverfish Monster Egg (`97:2`) Reinforcements** — punch Silverfish -> Monster Eggs break & spawn reinforcements.
//! 8. **Spider Wall Climbing (`DW 16`)** — aggro Spider climbs 4-high Stone wall with `climbing == true`.
//! 9. **Iron Golem `0.8` Mob Fling** — Iron Golem attacks & launches Zombie high upward.
//! 10. **Small Posed ArmorStand (`Small:1, ShowArms:1`) with Enchanted Armor/Skull/Sword + Fishing Line (1st & F5 3rd) + Active Beacon Fullbright Beam**.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use valkyria_core::{BlockPos, ChunkPos};
use valkyria_entities::EntityKind;
use valkyria_nbt::{ItemStack, NbtCompound, NbtTag};
use valkyria_particles::vanilla_particles::EnumParticleTypes;
use valkyria_protocol::ClientPacket;
use valkyria_region::anvil_writer::{item_stack_to_nbt, save_world_chunks_in_dim_with_extras};
use valkyria_render::FrameInput;
use valkyria_world::tile_entity_store::TileEntityData;
use valkyria_world::worldgen::{generate_flat_chunk, parse_flat_preset};

use crate::singleplayer_sim::DEFAULT_FLAT_PRESET;
use super::{QaRig, QaScenarioReport};

/// Build an enchanted item stack (`ItemStack` with `ench:[{id, lvl}]` NBT for enchantment glint).
fn enchanted_item(item_id: i16, ench_id: i16, lvl: i16) -> ItemStack {
    let mut e = NbtCompound::new();
    e.set_short("id", ench_id);
    e.set_short("lvl", lvl);
    let mut nbt = NbtCompound::new();
    nbt.set_list("ench", vec![NbtTag::Compound(e)]);
    ItemStack::with_nbt(item_id, 1, 0, nbt)
}

/// Build a vibrant multi-color Firework Rocket (`401`) with `Flight: 1`, `Trail: 1`, `Flicker: 1`.
fn make_colorful_firework() -> ItemStack {
    let mut exp = NbtCompound::new();
    exp.set_byte("Type", 1); // Large Ball
    exp.set_byte("Flicker", 1);
    exp.set_byte("Trail", 1);
    exp.set_int_array("Colors", vec![0xFF2020, 0x20FF40, 0x3080FF, 0xFFE020]);
    exp.set_int_array("FadeColors", vec![0xFF60FF, 0xFFFFFF]);

    let mut fw = NbtCompound::new();
    fw.set_byte("Flight", 1);
    fw.set_list("Explosions", vec![NbtTag::Compound(exp)]);

    let mut nbt = NbtCompound::new();
    nbt.set_compound("Fireworks", fw);
    ItemStack::with_nbt(401, 2, 0, nbt)
}

fn pose_vec3(v: [f32; 3]) -> Vec<NbtTag> {
    vec![NbtTag::Float(v[0]), NbtTag::Float(v[1]), NbtTag::Float(v[2])]
}

/// Pre-seed two superflat Anvil `.mca` chunks in `save_dir` inside the initial synchronous
/// `5×5` login chunk ring (`(-2..=2, -2..=2)` so `player.rs` syncs them immediately on join!):
/// - Chunk `(-1, 0)`: Rail at `(-10, 4, 6)` + Spawner Minecart (`CustomDisplayTile: 1, DisplayTile: 52, DisplayOffset: 6`).
/// - Chunk `(-2, 0)`: Small Posed ArmorStand (`Small: 1, ShowArms: 1`) at `(-23.5, 4.0, 6.5)`
///   equipped with Enchanted Diamond Armor, Creeper Skull, and Enchanted Diamond Sword.
fn preseed_wave9_mca_entities(save_dir: &Path) -> Result<(), String> {
    let _ = fs::remove_dir_all(save_dir);
    fs::create_dir_all(save_dir)
        .map_err(|e| format!("create wave9 save_dir {}: {e}", save_dir.display()))?;

    let flat_info = parse_flat_preset(DEFAULT_FLAT_PRESET);

    // Chunk (-1, 0): X=-16..-1, Z=0..15 -> rail at world (-10, 4, 6) -> local (6, 4, 6)
    let mut c_cart = generate_flat_chunk(&flat_info, -1, 0);
    c_cart.set_block(6, 4, 6, 66 << 4); // Regular rail (meta 0)

    let mut spawner_cart = NbtCompound::new();
    spawner_cart.set_string("id", "MinecartRideable");
    spawner_cart.set_list(
        "Pos",
        vec![NbtTag::Double(-9.5), NbtTag::Double(4.1), NbtTag::Double(6.5)],
    );
    spawner_cart.set_list(
        "Motion",
        vec![NbtTag::Double(0.0), NbtTag::Double(0.0), NbtTag::Double(0.0)],
    );
    spawner_cart.set_list("Rotation", vec![NbtTag::Float(0.0), NbtTag::Float(0.0)]);
    spawner_cart.set_bool("CustomDisplayTile", true);
    spawner_cart.set_int("DisplayTile", 52); // mob_spawner cage + rotating mini-mob!
    spawner_cart.set_int("DisplayData", 0);
    spawner_cart.set_int("DisplayOffset", 6);

    // Chunk (-2, 0): X=-32..-17, Z=0..15 -> Small Posed ArmorStand at (-23.5, 4.0, 6.5) facing North (180°)
    let c_stand = generate_flat_chunk(&flat_info, -2, 0);
    let mut armor_stand = NbtCompound::new();
    armor_stand.set_string("id", "ArmorStand");
    armor_stand.set_list(
        "Pos",
        vec![NbtTag::Double(-23.5), NbtTag::Double(4.0), NbtTag::Double(6.5)],
    );
    armor_stand.set_list(
        "Motion",
        vec![NbtTag::Double(0.0), NbtTag::Double(0.0), NbtTag::Double(0.0)],
    );
    armor_stand.set_list("Rotation", vec![NbtTag::Float(180.0), NbtTag::Float(0.0)]);
    armor_stand.set_bool("Small", true);
    armor_stand.set_bool("ShowArms", true);
    armor_stand.set_bool("NoBasePlate", false);
    armor_stand.set_bool("Marker", false);
    armor_stand.set_bool("Invisible", false);
    armor_stand.set_bool("NoGravity", false);

    let mut pose = NbtCompound::new();
    pose.set_list("Head", pose_vec3([8.0, -14.0, 0.0]));
    pose.set_list("Body", pose_vec3([0.0, 4.0, 0.0]));
    pose.set_list("LeftArm", pose_vec3([-28.0, 12.0, -14.0]));
    pose.set_list("RightArm", pose_vec3([-52.0, -10.0, 10.0]));
    pose.set_list("LeftLeg", pose_vec3([12.0, 0.0, -4.0]));
    pose.set_list("RightLeg", pose_vec3([-14.0, 0.0, 4.0]));
    armor_stand.set_compound("Pose", pose);

    let equip_items = [
        enchanted_item(276, 16, 5), // Slot 0: Enchanted Diamond Sword (Sharpness V)
        enchanted_item(313, 0, 4),  // Slot 1: Enchanted Diamond Boots
        enchanted_item(312, 0, 4),  // Slot 2: Enchanted Diamond Leggings
        enchanted_item(311, 0, 4),  // Slot 3: Enchanted Diamond Chestplate
        ItemStack::new(397, 1, 4),  // Slot 4: Creeper Skull
    ];
    let eq_nbt: Vec<NbtTag> = equip_items
        .iter()
        .map(|st| NbtTag::Compound(item_stack_to_nbt(st)))
        .collect();
    armor_stand.set_list("Equipment", eq_nbt);

    let mut entities_map: HashMap<ChunkPos, Vec<NbtCompound>> = HashMap::new();
    entities_map.insert(ChunkPos::new(-1, 0), vec![spawner_cart]);
    entities_map.insert(ChunkPos::new(-2, 0), vec![armor_stand]);

    save_world_chunks_in_dim_with_extras(
        save_dir,
        0,
        [(ChunkPos::new(-1, 0), &c_cart), (ChunkPos::new(-2, 0), &c_stand)],
        None,
        None,
        Some(&entities_map),
    )
    .map_err(|e| format!("preseed wave9 chunks: {e}"))?;

    Ok(())
}

/// Run the Wave 9 & 10 10-stage mechanics & visuals showcase (`--qa-studio wave9-mechanics`).
pub fn run_wave9_mechanics(jar_path: &Path, out_dir: &Path) -> Result<QaScenarioReport, String> {
    let save_dir: PathBuf = std::env::temp_dir().join("valkyria_qa_wave9_mechanics");
    preseed_wave9_mca_entities(&save_dir)?;

    let mut rig =
        QaRig::start_integrated_with_save_dir(jar_path, out_dir, save_dir.clone(), true, 1, 91011)?;
    rig.send_cmd("/time set 6000");
    rig.send_cmd("/weather clear");
    rig.send_cmd("/gamerule doDaylightCycle false");
    rig.send_cmd("/gamerule mobGriefing true");
    rig.send_cmd("/gamerule doTileDrops true");

    let mut rmb = FrameInput::default();
    rmb.right_click_pressed = true;
    let mut lmb = FrameInput::default();
    lmb.left_click_pressed = true;

    // STAGE 1: REAL TEXTURED SIGN EDITOR (`sign.png`) & 3D FORMATTED SIGN
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/gamemode 0 QaHero");
    rig.session.capabilities.is_flying = false;
    rig.send_cmd("/give QaHero minecraft:sign 1");
    rig.wait_ticks(4);
    rig.select_hotbar(0);
    rig.tp_and_look(4.5, 4.0, 3.8, [4.5, 3.98, 6.5]);
    rig.step_one_real_tick(rmb.clone(), None);
    rig.wait_ticks(5);

    let sign_editor_opened = rig.session.sign_editor.is_some();
    if sign_editor_opened {
        let mut line0 = FrameInput::default();
        line0.typed_chars = "Wave 10".chars().collect();
        rig.step_one_tick(line0, None);
        let mut nl = FrameInput::default();
        nl.enter_pressed = true;
        rig.step_one_tick(nl, None);
        let mut line1 = FrameInput::default();
        line1.typed_chars = "CP437 £°█".chars().collect();
        rig.step_one_tick(line1, None);
        // Capture real wood-grain `textures/entity/sign.png` Sign Editor UI!
        rig.capture_now("wave9_01a_sign_editor_textured");

        let res = rig.resolution();
        let done_x = (res.scaled_width as i32 / 2) as f32;
        let done_y = (res.scaled_height as i32 / 4 + 130) as f32;
        rig.click_gui_at(done_x, done_y, false, false);
        rig.wait_ticks(6);
    }
    let sign_pos = BlockPos::new(4, 4, 6);
    let c12_saved_ok = matches!(
        rig.session.tile_entities.get(sign_pos),
        Some(TileEntityData::Sign { lines })
            if lines[0] == "Wave 10" && lines[1] == "CP437 £°█"
    );

    // Apply rich vanilla JSON formatting (`§4§lWave 10` / `§oCP437 £°█`) via `/blockdata`
    // (two concise commands stay well under Protocol 47's 100-char C01 chat limit!).
    rig.send_cmd(r#"/blockdata 4 4 6 {Text1:"{\"text\":\"Wave 10\",\"color\":\"dark_red\",\"bold\":true}"}"#);
    rig.send_cmd(r#"/blockdata 4 4 6 {Text2:"{\"text\":\"CP437 £°█\",\"italic\":true}"}"#);
    rig.wait_ticks(5);

    let formatted_lines = match rig.session.tile_entities.get(sign_pos) {
        Some(TileEntityData::Sign { lines }) => Some(lines.clone()),
        _ => None,
    };
    let formatted_ok = formatted_lines.as_ref().is_some_and(|l| {
        l[0].contains("§4")
            && l[0].contains("§l")
            && l[0].contains("Wave 10")
            && l[1].contains("§o")
            && l[1].contains("CP437 £°█")
    });
    rig.tp_and_look(4.5, 4.0, 4.5, [4.5, 4.7, 6.5]);
    rig.capture_now("wave9_01b_sign_3d_formatted_closeup");
    rig.assert_check(
        "wave9_01_sign_editor_and_3d_formatted",
        sign_editor_opened && c12_saved_ok && formatted_ok,
        format!(
            "editor={sign_editor_opened}, c12_ok={c12_saved_ok}, formatted_lines={formatted_lines:?}"
        ),
    );

    // Prime `stats_store` with non-empty stats via C16 RequestStats (so Stage 6's `achievement.ghast`
    // transitions cleanly into `apply_statistics_with_toast` and renders the live toast!).
    let _ = rig.session.client.send(ClientPacket::ClientStatus(1));
    rig.wait_ticks(4);

    // STAGE 2: PISTON VS PLACED ANVIL (`145`) & RED CARPET (`171:14`)
    rig.send_cmd("/gamemode 1 QaHero");
    // Rig A: Piston facing East (meta=5) against Anvil (145)
    rig.send_cmd("/setblock 17 4 6 minecraft:lever 5");
    rig.send_cmd("/setblock 18 4 6 minecraft:piston 5");
    rig.send_cmd("/setblock 19 4 6 minecraft:anvil 0");
    rig.send_cmd("/setblock 20 4 6 minecraft:air");
    // Rig B: Piston facing East (meta=5) against Red Carpet (171:14) on grass floor
    rig.send_cmd("/setblock 22 4 6 minecraft:lever 5");
    rig.send_cmd("/setblock 23 4 6 minecraft:piston 5");
    rig.send_cmd("/setblock 24 4 6 minecraft:carpet 14");
    rig.send_cmd("/setblock 25 4 6 minecraft:air");
    rig.wait_ticks(5);

    rig.tp_and_look(21.0, 5.2, 1.8, [21.0, 4.3, 6.5]);
    rig.capture_now("wave9_02a_piston_anvil_carpet_before");

    // Toggle Lever A (17, 4, 6) -> Piston must NOT extend; Anvil must stay at (19, 4, 6)!
    rig.tp_and_look(17.5, 4.0, 4.3, [17.5, 4.2, 6.5]);
    rig.step_one_real_tick(rmb.clone(), None);
    for _ in 0..8 {
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    let lever_a_on = (rig.world.get_block(17, 4, 6) & 8) != 0;
    let piston_a_extended = (rig.world.get_block(18, 4, 6) & 8) != 0;
    let anvil_still_at_19 = valkyria_world::blocks::block_id(rig.world.get_block(19, 4, 6)) == 145;
    let air_at_20 = valkyria_world::blocks::block_id(rig.world.get_block(20, 4, 6)) == 0;

    // Toggle Lever B (22, 4, 6) -> Piston MUST extend; Red Carpet (171:14) slides intact to (25, 4, 6)!
    rig.tp_and_look(22.5, 4.0, 4.3, [22.5, 4.2, 6.5]);
    rig.step_one_real_tick(rmb.clone(), None);
    for _ in 0..8 {
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    let lever_b_on = (rig.world.get_block(22, 4, 6) & 8) != 0;
    let piston_b_st = rig.world.get_block(23, 4, 6);
    let piston_b_extended =
        valkyria_world::blocks::block_id(piston_b_st) == 33 && (piston_b_st & 8) != 0;
    let head_at_24 = valkyria_world::blocks::block_id(rig.world.get_block(24, 4, 6)) == 34;
    let carpet_at_25_st = rig.world.get_block(25, 4, 6);
    let carpet_slid_intact = valkyria_world::blocks::block_id(carpet_at_25_st) == 171
        && (carpet_at_25_st & 0x0F) == 14;

    rig.tp_and_look(21.0, 5.2, 1.8, [21.0, 4.3, 6.5]);
    rig.capture_now("wave9_02b_piston_anvil_blocked_carpet_slid");

    rig.assert_check(
        "wave9_02_piston_vs_anvil_and_red_carpet",
        lever_a_on
            && !piston_a_extended
            && anvil_still_at_19
            && air_at_20
            && lever_b_on
            && piston_b_extended
            && head_at_24
            && carpet_slid_intact,
        format!(
            "anvil: lever={lever_a_on}, ext={piston_a_extended}, anvil19={anvil_still_at_19}, air20={air_at_20} | carpet: lever={lever_b_on}, ext={piston_b_extended}, head24={head_at_24}, carpet25_st=0x{carpet_at_25_st:X}"
        ),
    );

    // STAGE 3: DRY SPONGE (`19:0`) ABSORPTION & DISPENSER WATER BUCKET WASHING TORCH
    // 3a. Water pool basin at X=34..38, Z=4..8 -> place Dry Sponge (19:0) at (36, 4, 6)
    rig.send_cmd("/fill 34 4 4 38 4 8 minecraft:stone");
    rig.send_cmd("/fill 35 4 5 37 4 7 minecraft:water 0");
    // 3b. Dispenser at (43, 4, 6) facing East (meta=5) aimed at Torch (44, 4, 6)
    rig.send_cmd("/setblock 42 4 6 minecraft:lever 5");
    rig.send_cmd("/setblock 43 4 6 minecraft:dispenser 5");
    rig.send_cmd("/setblock 44 4 6 minecraft:torch 5");
    rig.wait_ticks(5);

    rig.tp_and_look(39.5, 6.2, 1.4, [39.5, 4.2, 6.5]);
    rig.capture_now("wave9_03a_sponge_pool_and_dispenser_torch_before");

    // Place Dry Sponge (19:0) inside water pool -> turns Wet Sponge (19:1) & absorbs adjacent water!
    rig.send_cmd("/setblock 36 4 6 minecraft:sponge 0");
    for _ in 0..6 {
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    let sponge_st = rig.world.get_block(36, 4, 6);
    let sponge_is_wet =
        valkyria_world::blocks::block_id(sponge_st) == 19 && (sponge_st & 0x0F) == 1;
    let water_absorbed = valkyria_world::blocks::block_id(rig.world.get_block(35, 4, 6)) == 0
        && valkyria_world::blocks::block_id(rig.world.get_block(37, 4, 6)) == 0;

    // Load Dispenser (43, 4, 6) with Water Bucket (`326`) via real container GUI clicks!
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/gamemode 0 QaHero");
    rig.session.capabilities.is_flying = false;
    rig.send_cmd("/give QaHero minecraft:water_bucket 1");
    rig.wait_ticks(4);
    rig.tp_and_look(43.5, 4.0, 4.2, [43.5, 4.5, 6.5]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(5);
    let bucket_loaded = rig.load_dispenser(326);
    rig.close_screen(3);

    // Toggle Lever (42, 4, 6) -> Dispenser fires Water Bucket after 4-tick delay -> washes Torch away!
    rig.tp_and_look(42.5, 4.0, 4.2, [42.5, 4.2, 6.5]);
    rig.step_one_real_tick(rmb.clone(), None);
    for _ in 0..10 {
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    let washed_bid = valkyria_world::blocks::block_id(rig.world.get_block(44, 4, 6));
    let torch_washed_into_water = matches!(washed_bid, 8 | 9);

    rig.tp_and_look(39.5, 6.2, 1.4, [39.5, 4.2, 6.5]);
    rig.capture_now("wave9_03b_sponge_wet_and_dispenser_water_wash");
    rig.assert_check(
        "wave9_03_dry_sponge_and_dispenser_wash_torch",
        sponge_is_wet && water_absorbed && bucket_loaded && torch_washed_into_water,
        format!(
            "sponge_st=0x{sponge_st:X} (wet={sponge_is_wet}), water_absorbed={water_absorbed}, bucket_loaded={bucket_loaded}, cell44_bid={washed_bid}"
        ),
    );

    // STAGE 4: DISPENSER FIREWORK ROCKET (`401`) LAUNCH + FALLING ANVIL (`145`)
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/gamemode 1 QaHero");
    rig.send_cmd("/setblock 57 4 6 minecraft:lever 5");
    rig.send_cmd("/setblock 58 4 6 minecraft:dispenser 2"); // Facing North (-Z) -> launches at (58.5, 4.2, 5.5)
    rig.wait_ticks(4);

    // Deliver rich multi-color Firework Rocket (`401`) via C10 CreativeInventoryAction
    let fw_stack = make_colorful_firework();
    let _ = rig
        .session
        .client
        .send(ClientPacket::CreativeInventoryAction {
            slot: 36,
            item: Some(fw_stack),
        });
    rig.wait_ticks(4);

    // Switch to Survival and load Firework Rocket into Dispenser slot 0 via real container clicks!
    rig.send_cmd("/gamemode 0 QaHero");
    rig.session.capabilities.is_flying = false;
    rig.tp_and_look(58.5, 4.0, 3.8, [58.5, 4.5, 6.5]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(5);
    let fw_loaded = rig.load_dispenser(401);
    rig.close_screen(3);

    // Trigger Dispenser Lever (57, 4, 6), then look up to capture ascending rocket + trail + burst!
    rig.tp_and_look(57.5, 4.0, 3.8, [57.5, 4.2, 6.5]);
    rig.step_one_real_tick(rmb.clone(), None);
    rig.tp_and_look(58.5, 4.0, -2.5, [58.5, 11.5, 5.5]);
    let mut saw_rocket_entity = false;
    let mut saw_fw_sparks = false;
    let mut captured_ascent = false;
    let mut captured_burst = false;
    let mut peak_spark_count = 0usize;
    for t in 0..48 {
        if let Some(rp) = rig.find_entity_pos(|e| matches!(e.kind, EntityKind::Object(76))) {
            saw_rocket_entity = true;
            rig.look_at([rp[0], rp[1] + 0.5, rp[2]]);
        }
        let spark_count = rig
            .session
            .vanilla_particles
            .particles()
            .filter(|p| p.kind == EnumParticleTypes::FireworksSpark)
            .count();
        if spark_count > 0 {
            saw_fw_sparks = true;
            peak_spark_count = peak_spark_count.max(spark_count);
        }
        let lbl = if !captured_ascent && saw_rocket_entity && t >= 7 {
            captured_ascent = true;
            Some("wave9_04a_dispenser_firework_ascent_trail")
        } else if !captured_burst && saw_rocket_entity && spark_count >= 12 {
            captured_burst = true;
            Some("wave9_04b_firework_colorful_burst")
        } else {
            None
        };
        rig.step_one_real_tick(FrameInput::default(), lbl);
    }
    if !captured_burst {
        rig.capture_now("wave9_04b_firework_colorful_burst");
    }

    // 4b. Falling Anvil (`145`) from Y+6 landing onto Torch (`50`) -> capture real 4-cuboid Falling Anvil mid-air!
    rig.send_cmd("/gamemode 1 QaHero");
    rig.send_cmd("/setblock 65 4 6 minecraft:torch 5");
    rig.tp_and_look(65.5, 6.2, 2.2, [65.5, 7.2, 6.5]);
    let _ = rig
        .session
        .client
        .send(ClientPacket::ChatMessage("/setblock 65 10 6 minecraft:anvil 0".to_owned()));
    let mut saw_falling_anvil = false;
    let mut captured_falling_anvil = false;
    for _ in 0..28 {
        let anvil_ent = rig.find_entity_pos(|e| {
            matches!(e.kind, EntityKind::Object(70))
                && e.falling_block_id_and_meta().is_some_and(|(bid, _)| bid == 145)
        });
        if let Some(ap) = anvil_ent {
            saw_falling_anvil = true;
            rig.look_at([ap[0], ap[1] + 0.4, ap[2]]);
            if !captured_falling_anvil && ap[1] < 9.2 && ap[1] > 4.6 {
                captured_falling_anvil = true;
                rig.step_one_real_tick(FrameInput::default(), Some("wave9_04c_falling_anvil_midair"));
                continue;
            }
        }
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    if !captured_falling_anvil {
        rig.capture_now("wave9_04c_falling_anvil_midair");
    }
    let anvil_left_y10 = valkyria_world::blocks::block_id(rig.world.get_block(65, 10, 6)) == 0;
    rig.assert_check(
        "wave9_04_dispenser_firework_and_falling_anvil",
        fw_loaded && saw_rocket_entity && saw_fw_sparks && saw_falling_anvil && anvil_left_y10,
        format!(
            "fw_loaded={fw_loaded}, rocket={saw_rocket_entity}, sparks={saw_fw_sparks} (peak={peak_spark_count}), falling_anvil={saw_falling_anvil}, left_y10={anvil_left_y10}"
        ),
    );

    // STAGE 5: MINECART SPECIAL VISUALS (HOPPER `data=5`, SPAWNER `bid=52`, TNT `data=3`)
    // Placed in Chunk (-1, 0) right alongside our login-loaded Spawner Minecart at (-9.5, 4.1, 6.5)!
    rig.send_cmd("/setblock -12 4 6 minecraft:rail 0");
    rig.send_cmd("/setblock -8 4 6 minecraft:rail 0");
    rig.send_cmd("/summon MinecartHopper -11.5 4.1 6.5");
    rig.send_cmd("/summon MinecartTNT -7.5 4.1 6.5");
    rig.tp_and_look(-9.5, 5.1, 2.8, [-9.5, 4.4, 6.5]);
    for _ in 0..10 {
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    rig.capture_now("wave9_05_minecart_hopper_spawner_tnt");

    let has_hopper_cart = rig.session.entities.iter().any(|(_, e)| {
        matches!(e.kind, EntityKind::Object(10))
            && e.object_data == 5
            && (e.x - (-11.5)).abs() < 2.0
            && !e.is_dead
    });
    let has_spawner_cart = rig.session.entities.iter().any(|(&id, e)| {
        matches!(e.kind, EntityKind::Object(10))
            && (e.x - (-9.5)).abs() < 2.0
            && !e.is_dead
            && (e.object_data == 4
                || rig
                    .session
                    .extended_entities
                    .state(id)
                    .and_then(|s| s.minecart())
                    .is_some_and(|m| m.show_display_block && (m.display_block_state & 0x0FFF) == 52))
    });
    let has_tnt_cart = rig.session.entities.iter().any(|(_, e)| {
        matches!(e.kind, EntityKind::Object(10))
            && e.object_data == 3
            && (e.x - (-7.5)).abs() < 2.0
            && !e.is_dead
    });
    rig.assert_check(
        "wave9_05_minecart_special_visuals",
        has_hopper_cart && has_spawner_cart && has_tnt_cart,
        format!(
            "hopper(data=5)={has_hopper_cart}, spawner(bid=52)={has_spawner_cart}, tnt(data=3)={has_tnt_cart}"
        ),
    );

    // STAGE 6: GHAST "RETURN TO SENDER" (`achievement.ghast` TOAST!)
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/gamemode 0 QaHero");
    rig.session.capabilities.is_flying = false;
    // Grant Resistance V briefly so any near-miss splash cannot kill QaHero during deflection!
    rig.send_cmd("/effect QaHero 11 25 4");
    // Ensure `stats_store` is non-empty so `achievement.ghast` fires the live Achievement Toast!
    if rig.session.stats_store.raw_stats().is_empty() {
        let _ = rig.session.client.send(ClientPacket::ClientStatus(2));
        rig.wait_ticks(4);
    }
    rig.tp_and_look(105.0, 4.0, 4.0, [105.0, 8.0, 17.0]);
    rig.send_cmd("/summon Ghast 105 6 17");
    rig.wait_ticks(4);

    let ghast_id = rig
        .session
        .entities
        .iter()
        .find(|(_, e)| matches!(e.kind, EntityKind::Mob(56)) && !e.is_dead)
        .map(|(&id, _)| id);

    let mut reflected_fireball = false;
    let mut ghast_killed = false;
    let mut saw_ghast_toast = false;
    let mut captured_reflect = false;
    let mut captured_toast = false;

    for _ in 0..140 {
        let ghast_pos = ghast_id.and_then(|gid| rig.find_entity_pos(|e| e.id == gid));
        if let Some(gp) = ghast_pos {
            // Aim straight at Ghast's center so reflecting any incoming fireball sends it dead-center into the Ghast!
            rig.look_at([gp[0], gp[1] + 2.0, gp[2]]);
        } else if ghast_id.is_some() {
            ghast_killed = true;
        }

        // Look for any live incoming Ghast Large Fireball (`Object(63)`) within punch range (<= 5.5 blocks)
        let near_fb = rig
            .session
            .entities
            .iter()
            .find_map(|(&fid, e)| {
                if matches!(e.kind, EntityKind::Object(63)) && !e.is_dead {
                    let dx = e.x - rig.session.physics.pos_x;
                    let dy = e.y - (rig.session.physics.pos_y + 1.0);
                    let dz = e.z - rig.session.physics.pos_z;
                    let d2 = dx * dx + dy * dy + dz * dz;
                    (d2 <= 5.4 * 5.4).then_some((fid, d2.sqrt()))
                } else {
                    None
                }
            });

        if !reflected_fireball
            && let Some((fb_eid, _dist)) = near_fb
            && let Some(gp) = ghast_pos
        {
            rig.look_at([gp[0], gp[1] + 2.0, gp[2]]);
            // Send a real sync tick first so server knows our exact yaw/pitch aiming straight at the Ghast,
            // then punch + send C02 Attack (`action=1`) on the Fireball!
            rig.step_one_real_tick(FrameInput::default(), None);
            let _ = rig.session.client.send(ClientPacket::UseEntity {
                target_id: fb_eid,
                action: 1,
            });
            reflected_fireball = true;
            rig.step_one_real_tick(lmb.clone(), Some("wave9_06a_ghast_fireball_reflected"));
            captured_reflect = true;
            continue;
        }

        if rig.session.stats_store.has_achievement_unlocked("ghast")
            && rig
                .session
                .achievement_toast
                .active
                .is_some_and(|a| a.key == "ghast")
        {
            saw_ghast_toast = true;
            if !captured_toast {
                // Let the toast slide fully into view.
                for _ in 0..10 {
                    rig.step_one_real_tick(FrameInput::default(), None);
                }
                captured_toast = true;
                rig.step_one_real_tick(
                    FrameInput::default(),
                    Some("wave9_06b_ghast_return_to_sender_toast"),
                );
                break;
            }
        }

        if ghast_killed && rig.session.stats_store.has_achievement_unlocked("ghast") {
            if !captured_toast {
                captured_toast = true;
                if rig.session.achievement_toast.active.is_some() {
                    saw_ghast_toast = true;
                }
                rig.step_one_real_tick(
                    FrameInput::default(),
                    Some("wave9_06b_ghast_return_to_sender_toast"),
                );
            }
            break;
        }

        rig.step_one_real_tick(FrameInput::default(), None);
    }
    if !captured_reflect {
        rig.capture_now("wave9_06a_ghast_fireball_reflected");
    }
    if !captured_toast {
        rig.capture_now("wave9_06b_ghast_return_to_sender_toast");
    }
    let ghast_ach_unlocked = rig.session.stats_store.has_achievement_unlocked("ghast");
    rig.send_cmd("/effect QaHero clear");
    rig.assert_check(
        "wave9_06_ghast_return_to_sender",
        reflected_fireball && ghast_killed && ghast_ach_unlocked,
        format!(
            "reflected={reflected_fireball}, ghast_killed={ghast_killed}, ach_ghast={ghast_ach_unlocked}, toast_active={saw_ghast_toast}"
        ),
    );

    // STAGE 7: SILVERFISH MONSTER EGG (`97:2`) REINFORCEMENTS
    rig.send_cmd("/gamemode 0 QaHero");
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/effect QaHero 11 20 4");
    for x in 124..=126 {
        rig.send_cmd(&format!("/setblock {x} 4 6 minecraft:monster_egg 2"));
        rig.send_cmd(&format!("/setblock {x} 5 6 minecraft:monster_egg 2"));
    }
    rig.send_cmd("/summon Silverfish 125.5 4.0 4.6");
    rig.wait_ticks(4);

    let sf_before = rig
        .session
        .entities
        .iter()
        .filter(|(_, e)| matches!(e.kind, EntityKind::Mob(60)) && e.x > 118.0 && !e.is_dead)
        .count();
    let sf_target_id = rig
        .session
        .entities
        .iter()
        .find(|(_, e)| matches!(e.kind, EntityKind::Mob(60)) && e.x > 118.0 && !e.is_dead)
        .map(|(&id, _)| id);

    // Punch Silverfish once bare-handed (1.0 dmg out of 8.0 HP -> triggers 20-tick reinforcement summon!)
    if let Some(sid) = sf_target_id
        && let Some(sp) = rig.find_entity_pos(|e| e.id == sid)
    {
        rig.tp_and_look(sp[0], 4.0, sp[2] - 2.0, [sp[0], sp[1] + 0.2, sp[2]]);
        let _ = rig.session.client.send(ClientPacket::UseEntity {
            target_id: sid,
            action: 1,
        });
        rig.step_one_real_tick(lmb.clone(), None);
    }
    rig.tp_and_look(125.5, 4.8, 1.8, [125.5, 4.5, 5.8]);
    let mut peak_sf = sf_before;
    for _ in 0..32 {
        rig.step_one_real_tick(FrameInput::default(), None);
        let cur_sf = rig
            .session
            .entities
            .iter()
            .filter(|(_, e)| matches!(e.kind, EntityKind::Mob(60)) && e.x > 118.0 && !e.is_dead)
            .count();
        peak_sf = peak_sf.max(cur_sf);
        if peak_sf >= 2 {
            break;
        }
    }
    let broken_eggs = (124..=126)
        .flat_map(|x| [BlockPos::new(x, 4, 6), BlockPos::new(x, 5, 6)])
        .filter(|p| valkyria_world::blocks::block_id(rig.world.get_block(p.x, p.y, p.z)) == 0)
        .count();
    rig.capture_now("wave9_07_silverfish_reinforcements");
    rig.assert_check(
        "wave9_07_silverfish_monster_egg_reinforcements",
        peak_sf >= 2 && broken_eggs >= 1,
        format!("silverfish_count {sf_before} -> {peak_sf}, broken_monster_eggs={broken_eggs}/6"),
    );

    // STAGE 8: SPIDER WALL CLIMBING (`DW 16`)
    // Build a wide 4-high Stone wall at X=133..141, Y=4..7, Z=8 (no side obstructions) so the Spider climbs straight up the front face!
    rig.send_cmd("/fill 133 4 8 141 7 8 minecraft:stone");
    rig.send_cmd("/summon Spider 137.5 4.0 6.8");
    rig.wait_ticks(4);

    let spider_id = rig
        .session
        .entities
        .iter()
        .find(|(_, e)| matches!(e.kind, EntityKind::Mob(52)) && e.x > 130.0 && !e.is_dead)
        .map(|(&id, _)| id);

    // Lightly aggro Spider with bare-hand punch, then stand atop the wall edge at (137.5, 8.0, 8.4)
    // so the Spider paths straight into the Stone wall face and climbs vertically (`DW 16 = 1`)!
    if let Some(sid) = spider_id
        && let Some(sp) = rig.find_entity_pos(|e| e.id == sid)
    {
        rig.tp_and_look(sp[0], 4.0, sp[2] - 2.0, [sp[0], sp[1] + 0.5, sp[2]]);
        let _ = rig.session.client.send(ClientPacket::UseEntity {
            target_id: sid,
            action: 1,
        });
        rig.step_one_real_tick(lmb, None);
    }
    rig.tp_and_look(137.5, 8.0, 8.2, [137.5, 5.5, 7.2]);
    let mut saw_spider_dw16_climbing = false;
    let mut max_spider_y = 4.0f64;
    let mut captured_climb = false;
    for _ in 0..70 {
        if let Some(sid) = spider_id {
            let climbing = rig
                .session
                .extended_entities
                .state(sid)
                .and_then(|s| s.spider())
                .is_some_and(|sp| sp.climbing);
            if climbing {
                saw_spider_dw16_climbing = true;
            }
            if let Some(sp) = rig.find_entity_pos(|e| e.id == sid) {
                max_spider_y = max_spider_y.max(sp[1]);
                rig.look_at([sp[0], sp[1] + 0.45, sp[2]]);
                if !captured_climb && climbing && sp[1] > 4.9 {
                    captured_climb = true;
                    rig.step_one_real_tick(
                        FrameInput::default(),
                        Some("wave9_08_spider_wall_climbing"),
                    );
                    continue;
                }
            }
        }
        rig.step_one_real_tick(FrameInput::default(), None);
        if captured_climb && max_spider_y > 5.8 {
            break;
        }
    }
    if !captured_climb {
        rig.capture_now("wave9_08_spider_wall_climbing");
    }
    rig.send_cmd("/effect QaHero clear");
    rig.assert_check(
        "wave9_08_spider_wall_climbing_dw16",
        saw_spider_dw16_climbing && max_spider_y > 5.0,
        format!("dw16_climbing={saw_spider_dw16_climbing}, max_spider_y={max_spider_y:.2}"),
    );

    // STAGE 9: IRON GOLEM `0.8` MOB FLING
    rig.send_cmd("/gamemode 1 QaHero");
    // High shade canopy at Y=11 so Zombie never burns AND has full headroom to get flung upward!
    rig.send_cmd("/fill 158 11 4 164 11 9 minecraft:stone");
    rig.send_cmd("/summon VillagerGolem 160.0 4.0 6.2");
    rig.send_cmd("/summon Zombie 160.0 4.0 7.4");
    // Side-profile view so Iron Golem is on left and soaring Zombie is clearly unobstructed on right!
    rig.tp_and_look(155.5, 5.2, 6.8, [160.0, 5.8, 6.8]);

    let fling_zombie_id = rig
        .session
        .entities
        .iter()
        .find(|(_, e)| matches!(e.kind, EntityKind::Mob(54)) && e.x > 155.0 && !e.is_dead)
        .map(|(&id, _)| id);

    let mut max_zombie_y = 4.0f64;
    let mut captured_fling = false;
    for _ in 0..50 {
        if let Some(zid) = fling_zombie_id
            && let Some(zp) = rig.find_entity_pos(|e| e.id == zid)
        {
            max_zombie_y = max_zombie_y.max(zp[1]);
            if !captured_fling && zp[1] >= 5.2 {
                rig.look_at([zp[0], zp[1] + 0.8, zp[2]]);
                captured_fling = true;
                rig.step_one_real_tick(FrameInput::default(), Some("wave9_09_iron_golem_mob_fling"));
                continue;
            }
        }
        rig.step_one_real_tick(FrameInput::default(), None);
        if captured_fling && max_zombie_y >= 5.8 {
            break;
        }
    }
    if !captured_fling {
        rig.capture_now("wave9_09_iron_golem_mob_fling");
    }
    rig.assert_check(
        "wave9_09_iron_golem_mob_fling",
        max_zombie_y >= 5.2,
        format!("zombie peak Y={max_zombie_y:.2} (ground=4.0, expected >= 5.2 from 0.8 fling)"),
    );

    // STAGE 10: SMALL POSED ARMORSTAND + FISHING LINE (1ST & F5 3RD) + BEACON FULLBRIGHT BEAM
    // 10a. Small Posed ArmorStand (`Small:1, ShowArms:1`) loaded at login from Chunk (-2, 0) at (-23.5, 4.0, 6.5)!
    rig.tp_and_look(-23.5, 4.0, 4.5, [-23.5, 4.55, 6.5]);
    for _ in 0..8 {
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    rig.capture_now("wave9_10a_small_armorstand_enchanted_closeup");

    let small_stand_ok = rig.session.entities.iter().any(|(&id, e)| {
        if !matches!(e.kind, EntityKind::Object(78)) || (e.x - (-23.5)).abs() > 2.0 || e.is_dead {
            return false;
        }
        let meta_ok = rig
            .session
            .extended_entities
            .state(id)
            .and_then(|s| s.armor_stand())
            .is_some_and(|a| a.is_small && a.has_arms);
        let equip_cnt = rig
            .session
            .extended_entities
            .equipment(id)
            .map(|eq| eq.slots.iter().filter(|sl| sl.is_some()).count())
            .unwrap_or(0);
        meta_ok && equip_cnt >= 5
    });

    // 10b. Active Beacon Pyramid + Magenta Stained Glass + Cast Fishing Line in 1st-Person AND F5 3rd-Person!
    rig.send_cmd("/fill 175 3 9 177 3 11 minecraft:iron_block");
    rig.send_cmd("/setblock 176 4 10 minecraft:beacon");
    rig.send_cmd("/setblock 176 6 10 minecraft:stained_glass 2"); // Magenta beam tint!
    rig.send_cmd("/fill 175 3 5 177 3 7 minecraft:water");
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/give QaHero minecraft:fishing_rod 1");
    rig.wait_ticks(4);
    rig.select_hotbar(0);
    rig.tp_and_look(176.5, 4.0, 2.2, [176.5, 4.6, 7.5]);

    // Wait for Beacon pyramid activation + beam ramp, then cast Fishing Rod!
    for _ in 0..20 {
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    rig.step_one_real_tick(rmb, None);
    for _ in 0..8 {
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    let fishing_bobber_active = rig.session.local_fishing_bobber_id.is_some();
    let beacon_pos = BlockPos::new(176, 4, 10);
    let beacon_beam_active = rig
        .session
        .beacon_beam_scale
        .get(&beacon_pos)
        .is_some_and(|&(_, cur)| cur > 0.05);
    rig.capture_now("wave9_10b_fishing_1st_person_and_beacon");

    // In F5, angle slightly right so the held rod tip + parabolic fishing line + Beacon beam are all unobstructed!
    rig.set_f5(1);
    rig.set_aim(rig.yaw_deg + 24.0, 12.0);
    rig.wait_ticks(3);
    rig.capture_now("wave9_10c_fishing_f5_3rd_person_and_beacon");

    rig.set_f5(0);
    rig.tp_and_look(176.5, 5.6, 5.2, [176.5, 8.2, 10.5]);
    rig.wait_ticks(4);
    rig.capture_now("wave9_10d_beacon_fullbright_beam_closeup");

    rig.assert_check(
        "wave9_10_small_armorstand_fishing_and_beacon",
        small_stand_ok && fishing_bobber_active && beacon_beam_active,
        format!(
            "small_stand_5eq={small_stand_ok}, fishing_bobber={fishing_bobber_active}, beacon_beam_active={beacon_beam_active}"
        ),
    );

    let report = rig.finish("wave9-mechanics")?;
    let _ = fs::remove_dir_all(&save_dir);
    Ok(report)
}
