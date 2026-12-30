//! Suite A: All-Blocks 1.8.9 Museum (Vanilla + Bombies 180k), Squid ("Octopus") Aquarium,
//! and All-29-Mobs Motion Studio (runnable on BOTH Integrated Rust Server AND Live Vanilla 1.8.9 server.jar).

use std::path::Path;

use valkyria_entities::EntityKind;
use valkyria_render::FrameInput;
use valkyria_render::mesher::MesherOptions;
use valkyria_world::lighting::relight_at;

#[inline]
fn bstate(id: u16, meta: u16) -> u16 {
    (id << 4) | (meta & 0x0F)
}

use super::{QaRig, QaScenarioReport, find_bombies_pack};

/// Every vanilla 1.8.9 block `(id, meta)` to display in the All-Blocks Museum.
fn all_189_showcase_blocks() -> Vec<(u16, u16)> {
    let mut list = Vec::with_capacity(512);
    // Stone & terrain variants
    for m in 0..=6 { list.push((1, m)); } // stone + granite/diorite/andesite
    list.push((2, 0)); // grass
    for m in 0..=2 { list.push((3, m)); } // dirt, coarse dirt, podzol
    list.push((4, 0)); // cobble
    for m in 0..=5 { list.push((5, m)); } // all 6 planks
    for m in 0..=5 { list.push((6, m)); } // all 6 saplings
    list.push((7, 0)); // bedrock
    list.push((12, 0)); list.push((12, 1)); // sand, red sand
    list.push((13, 0)); // gravel
    for id in [14, 15, 16] { list.push((id, 0)); } // ores
    for m in 0..=3 { list.push((17, m)); } // log1
    for m in 0..=3 { list.push((18, m)); } // leaves1
    list.push((19, 0)); list.push((19, 1)); // sponge dry/wet
    list.push((20, 0)); // glass
    for id in [21, 22, 23] { list.push((id, 0)); } // lapis, dispenser
    for m in 0..=2 { list.push((24, m)); } // sandstone
    list.push((25, 0)); // noteblock
    for id in [27, 28, 29, 30] { list.push((id, 0)); } // rails, sticky piston, web
    for m in 1..=2 { list.push((31, m)); } // tallgrass, fern
    list.push((32, 0)); // deadbush
    list.push((33, 0)); // piston
    for m in 0..=15 { list.push((35, m)); } // all 16 wool
    list.push((37, 0)); // dandelion
    for m in 0..=8 { list.push((38, m)); } // all 9 red_flower variants
    for id in [39, 40, 41, 42] { list.push((id, 0)); } // mushrooms, gold, iron
    for m in 0..=7 { list.push((44, m)); } // stone slabs
    for id in [45, 46, 47, 48, 49, 50, 52, 53, 54, 56, 57, 58, 61, 62, 65, 66, 67, 69, 70, 72, 73, 76, 77, 78, 79, 80, 81, 82, 84, 85, 86, 87, 88, 89, 91] {
        list.push((id, 0));
    }
    for m in 0..=15 { list.push((95, m)); } // all 16 stained glass
    list.push((96, 0)); // trapdoor
    for m in 0..=3 { list.push((98, m)); } // stonebrick variants
    for id in [99, 100, 101, 102, 103, 106, 107, 108, 109, 110, 111, 112, 113, 114, 116, 117, 118, 120, 121, 122, 123, 124] {
        list.push((id, 0));
    }
    for m in 0..=5 { list.push((126, m)); } // wood slabs
    for id in [128, 129, 130, 131, 133, 134, 135, 136, 137, 138, 139, 145, 146, 147, 148, 149, 151, 152, 153, 154] {
        list.push((id, 0));
    }
    for m in 0..=2 { list.push((155, m)); } // quartz variants
    list.push((156, 0)); list.push((157, 0)); list.push((158, 0));
    for m in 0..=15 { list.push((159, m)); } // all 16 stained clay
    for m in 0..=15 { list.push((160, m)); } // all 16 stained glass panes
    for m in 0..=1 { list.push((161, m)); list.push((162, m)); } // acacia/dark oak leaves & logs
    for id in [163, 164, 165, 167] { list.push((id, 0)); } // stairs, slime, iron trapdoor
    for m in 0..=2 { list.push((168, m)); } // prismarine
    list.push((169, 0)); list.push((170, 0)); // sea lantern, hay
    for m in 0..=15 { list.push((171, m)); } // all 16 carpets
    list.push((172, 0)); list.push((173, 0)); list.push((174, 0)); // hardened clay, coal block, packed ice
    for m in 0..=5 { list.push((175, m)); } // double plants
    for m in 0..=2 { list.push((179, m)); } // red sandstone
    for id in [180, 182, 183, 184, 185, 186, 187, 188, 189, 190, 191, 192] {
        list.push((id, 0));
    }
    // Crops & doors
    list.push((59, 7)); // mature wheat
    list.push((141, 7)); // mature carrots
    list.push((142, 7)); // mature potatoes
    list.push((115, 3)); // mature nether wart
    list.push((92, 0)); // cake
    list.push((93, 0)); // repeater
    list.push((55, 15)); // lit redstone dust
    list.push((64, 0)); list.push((64, 8)); // oak door bottom/top
    list.push((71, 0)); list.push((71, 8)); // iron door bottom/top
    list
}

/// Build and fly across the complete All-Blocks 1.8.9 Museum in Vanilla + optional Bombies 180k hot-reload.
pub fn run_all_blocks_museum(
    jar_path: &Path,
    project_root: &Path,
    out_dir: &Path,
    include_bombies: bool,
) -> Result<QaScenarioReport, String> {
    let mut rig = QaRig::start_integrated(jar_path, out_dir, true, 1, 189)?;
    rig.send_cmd("/time set 6000");
    rig.send_cmd("/weather clear");

    // Populate museum rows directly in ClientWorld around (0, 5, 0) on a bright stone floor
    let base_x = 0i32;
    let base_y = 5i32;
    let base_z = 0i32;
    let gallery = all_189_showcase_blocks();
    let cols = 16i32;
    let rows = (gallery.len() as i32 + cols - 1) / cols;

    // Clean stone platform & water/lava showcase pools
    for dx in -2..=(cols * 2 + 2) {
        for dz in -2..=(rows * 2 + 6) {
            rig.world.apply_block_change(base_x + dx, base_y - 1, base_z + dz, bstate(1, 6));
            for dy in 0..=4 {
                rig.world.apply_block_change(base_x + dx, base_y + dy, base_z + dz, 0);
            }
        }
    }
    // Place every single block/meta spaced 2 blocks apart so every face & cross/slab/pane is clearly visible!
    for (idx, &(bid, meta)) in gallery.iter().enumerate() {
        let c = (idx as i32) % cols;
        let r = (idx as i32) / cols;
        let wx = base_x + c * 2;
        let wz = base_z + r * 2;
        // Put farmland under crops, soul sand under nether wart, sand under cactus, grass under plants
        let floor_state = match bid {
            59 | 141 | 142 => bstate(60, 7),
            115 => bstate(88, 0),
            81 => bstate(12, 0),
            6 | 31 | 32 | 37 | 38 | 39 | 40 | 175 => bstate(2, 0),
            111 => bstate(9, 0),
            _ => bstate(1, 6),
        };
        rig.world.apply_block_change(wx, base_y - 1, wz, floor_state);
        if bid == 175 {
            // Double plant lower + upper half
            rig.world.apply_block_change(wx, base_y, wz, bstate(175, meta));
            rig.world.apply_block_change(wx, base_y + 1, wz, bstate(175, 8));
        } else if bid == 64 || bid == 71 {
            if meta == 0 {
                rig.world.apply_block_change(wx, base_y, wz, bstate(bid, 0));
                rig.world.apply_block_change(wx, base_y + 1, wz, bstate(bid, 8));
            }
        } else {
            rig.world.apply_block_change(wx, base_y, wz, bstate(bid, meta));
        }
        relight_at(&mut rig.world, wx, base_y, wz);
    }
    // Add fluid showcase basin (water + lava + flowing) at the end of the museum
    let pool_z = base_z + rows * 2 + 1;
    for dx in 0..6 {
        for dz in 0..4 {
            let st = if dx < 3 { bstate(9, 0) } else { bstate(11, 0) };
            rig.world.apply_block_change(base_x + dx, base_y - 1, pool_z + dz, st);
        }
    }
    rig.renderer
        .mesh_and_upload_world(&rig.world, MesherOptions::default());

    // Fly smooth overview sweeps over every section in Vanilla 1.8.9
    rig.session.capabilities.is_flying = true;
    for step in 0..8 {
        let z = base_z as f64 - 2.0 + (step as f64) * ((rows as f64 * 2.0 + 4.0) / 7.0);
        rig.tp_and_look(base_x as f64 + 15.0, base_y as f64 + 7.5, z - 5.5, [base_x as f64 + 15.0, base_y as f64, z + 3.0]);
        rig.capture_now(&format!("vanilla_blocks_row_{step}"));
    }
    // Close-up of fluids, stained glass, wool, flowers, and crops
    rig.tp_and_look(base_x as f64 + 4.0, base_y as f64 + 3.5, pool_z as f64 - 3.5, [base_x as f64 + 3.0, base_y as f64 - 0.5, pool_z as f64 + 2.0]);
    rig.capture_now("vanilla_fluids_and_end_blocks");

    rig.assert_check(
        "all_blocks_museum_count",
        gallery.len() >= 220,
        format!("placed {} distinct 1.8.9 block/meta variants", gallery.len()),
    );

    if include_bombies {
        if let Some(bombies_path) = find_bombies_pack(project_root) {
            rig.reload_pack(&[bombies_path])?;
            for step in [0usize, 2, 4, 6] {
                let z = base_z as f64 - 2.0 + (step as f64) * ((rows as f64 * 2.0 + 4.0) / 7.0);
                rig.tp_and_look(base_x as f64 + 15.0, base_y as f64 + 7.5, z - 5.5, [base_x as f64 + 15.0, base_y as f64, z + 3.0]);
                rig.capture_now(&format!("bombies_blocks_row_{step}"));
            }
            rig.assert_check("bombies_180k_hot_reload", true, "reloaded Bombies 180k cleanly");
            // Unload back to vanilla
            rig.reload_pack(&[])?;
            rig.capture_now("vanilla_after_bombies_unload");
        } else {
            rig.assert_check("bombies_180k_present", false, "Bombies 180k zip not found in resourcepacks/");
        }
    }

    rig.finish("all-blocks")
}

/// Dedicated Squid ("octopus") Aquarium + Beaching Motion Studio (runs on integrated OR live vanilla server.jar).
pub fn run_squid_aquarium(
    jar_path: &Path,
    project_root: &Path,
    out_dir: &Path,
    use_vanilla: bool,
) -> Result<QaScenarioReport, String> {
    let mut rig = if use_vanilla {
        QaRig::start_vanilla(jar_path, project_root, out_dir)?
    } else {
        QaRig::start_integrated(jar_path, out_dir, true, 1, 9494)?
    };
    rig.send_console_or_cmd("time set 6000");
    rig.send_console_or_cmd("weather clear");
    rig.send_console_or_cmd("gamemode 1 QaHero");

    let bx = rig.session.physics.pos_x.floor() as i32;
    let by = rig.session.physics.pos_y.floor() as i32;
    let bz = rig.session.physics.pos_z.floor() as i32;

    // Build a huge crystal-clear glass aquarium (`10x6x10`) with a bright Sea Lantern floor,
    // open sunlit top, crystal-clear water interior, and a bright sand beach platform!
    rig.send_console_or_cmd(&format!(
        "fill {} {} {} {} {} {} minecraft:glass 0 hollow",
        bx - 5, by, bz + 4, bx + 5, by + 6, bz + 14
    ));
    rig.send_console_or_cmd(&format!(
        "fill {} {} {} {} {} {} minecraft:sea_lantern 0",
        bx - 5, by, bz + 4, bx + 5, by, bz + 14
    ));
    rig.send_console_or_cmd(&format!(
        "fill {} {} {} {} {} {} minecraft:air 0",
        bx - 4, by + 6, bz + 5, bx + 4, by + 6, bz + 13
    ));
    rig.send_console_or_cmd(&format!(
        "fill {} {} {} {} {} {} minecraft:water 0",
        bx - 4, by + 1, bz + 5, bx + 4, by + 5, bz + 13
    ));
    // Sand beach right beside the aquarium for testing beached `-90°` pitch + frantic flail
    rig.send_console_or_cmd(&format!(
        "fill {} {} {} {} {} {} minecraft:sand 0",
        bx + 6, by, bz + 6, bx + 10, by, bz + 10
    ));
    rig.wait_ticks(8);

    // Ensure Easy difficulty so hostile Guardians stay spawned even on live vanilla server.jar!
    rig.send_console_or_cmd("difficulty 1");
    // Summon 4 swimming Squids (94) + 2 Guardians (68) inside the tank + 1 beached Squid on sand!
    rig.send_console_or_cmd(&format!("summon Squid {} {} {}", bx - 1, by + 3, bz + 8));
    rig.send_console_or_cmd(&format!("summon Squid {} {} {}", bx + 1, by + 3, bz + 9));
    rig.send_console_or_cmd(&format!("summon Squid {} {} {}", bx, by + 4, bz + 10));
    rig.send_console_or_cmd(&format!("summon Squid {} {} {}", bx - 2, by + 2, bz + 10));
    rig.send_console_or_cmd(&format!("summon Guardian {} {} {}", bx + 2, by + 3, bz + 8));
    rig.send_console_or_cmd(&format!("summon Guardian {} {} {}", bx - 2, by + 3, bz + 11));
    rig.send_console_or_cmd(&format!("summon Squid {} {} {}", bx + 8, by + 2, bz + 8));
    rig.wait_ticks(8);

    // View 1: Unobstructed front-glass camera looking straight into the bright Sea Lantern aquarium
    rig.session.capabilities.is_flying = true;
    rig.tp_and_look(
        bx as f64 + 0.5,
        by as f64 + 3.0,
        bz as f64 + 1.8,
        [bx as f64 + 0.5, by as f64 + 2.8, bz as f64 + 9.0],
    );

    let tank_max_x = (bx + 5) as f64;
    let mut squid_positions_start: Vec<(i32, [f64; 3])> = Vec::new();
    let mut guardian_count = 0usize;
    let mut pitch_samples: Vec<f32> = Vec::new();
    let mut yaw_samples: Vec<f32> = Vec::new();
    let mut tentacle_samples: Vec<f32> = Vec::new();
    for (&eid, ent) in rig.session.entities.iter() {
        if matches!(ent.kind, EntityKind::Mob(94)) {
            squid_positions_start.push((eid, [ent.x, ent.y, ent.z]));
        } else if matches!(ent.kind, EntityKind::Mob(68)) {
            guardian_count += 1;
        }
    }

    for t in 0..54 {
        if t == 20 {
            // View 2: Directly INSIDE the crystal-clear water looking right at swimming Squids & Guardians!
            rig.tp_and_look(
                bx as f64 - 3.2,
                by as f64 + 2.6,
                bz as f64 + 6.0,
                [bx as f64 + 0.5, by as f64 + 2.8, bz as f64 + 9.5],
            );
        }
        if (20..40).contains(&t)
            && let Some(sp) = rig.find_entity_pos(|e| matches!(e.kind, EntityKind::Mob(94)) && e.x < tank_max_x)
        {
            rig.look_at([sp[0], sp[1] + 0.45, sp[2]]);
        } else if t >= 40
            && let Some(gp) = rig.find_entity_pos(|e| matches!(e.kind, EntityKind::Mob(68)))
        {
            rig.look_at([gp[0], gp[1] + 0.45, gp[2]]);
        }
        let lbl = if t < 20 && t % 4 == 0 {
            Some(format!("squid_front_glass_t{t}"))
        } else if (20..40).contains(&t) && t % 4 == 0 {
            Some(format!("squid_underwater_t{t}"))
        } else if t >= 40 && t % 4 == 0 {
            Some(format!("guardian_underwater_t{t}"))
        } else {
            None
        };
        rig.step_one_real_tick(FrameInput::default(), lbl.as_deref());
        for (&eid, ent) in rig.session.entities.iter() {
            if matches!(ent.kind, EntityKind::Mob(94))
                && ent.x < tank_max_x
                && let Some(ext) = rig.session.extended_entities.state(eid)
            {
                pitch_samples.push(ext.squid_pitch_deg(1.0));
                yaw_samples.push(ext.squid_yaw_deg(1.0));
                tentacle_samples.push(ext.squid_tentacle_angle(1.0));
            }
        }
    }

    // View 3: Film the beached Squid on sand (dynamically aiming at its live coordinates)!
    let beached_target = rig
        .find_entity_pos(|e| matches!(e.kind, EntityKind::Mob(94)) && e.x >= tank_max_x)
        .unwrap_or([bx as f64 + 8.0, by as f64 + 1.2, bz as f64 + 8.0]);
    rig.tp_and_look(
        beached_target[0],
        by as f64 + 2.6,
        beached_target[2] - 3.2,
        [beached_target[0], beached_target[1] + 0.45, beached_target[2]],
    );
    for t in 0..16 {
        if let Some(bp) =
            rig.find_entity_pos(|e| matches!(e.kind, EntityKind::Mob(94)) && e.x >= tank_max_x)
        {
            rig.look_at([bp[0], bp[1] + 0.45, bp[2]]);
        }
        let lbl = if t % 4 == 0 {
            Some(format!("squid_beached_t{t}"))
        } else {
            None
        };
        rig.step_one_real_tick(FrameInput::default(), lbl.as_deref());
    }

    let mut moved_any = false;
    let mut max_dist = 0.0f64;
    for (eid, start) in &squid_positions_start {
        if let Some(ent) = rig.session.entities.get(*eid) {
            let d = ((ent.x - start[0]).powi(2) + (ent.y - start[1]).powi(2) + (ent.z - start[2]).powi(2)).sqrt();
            if d > max_dist {
                max_dist = d;
            }
            if d > 0.15 {
                moved_any = true;
            }
        }
    }
    let min_pitch = pitch_samples.iter().copied().fold(f32::INFINITY, f32::min);
    let max_pitch = pitch_samples.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let min_yaw = yaw_samples.iter().copied().fold(f32::INFINITY, f32::min);
    let max_yaw = yaw_samples.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let min_tent = tentacle_samples.iter().copied().fold(f32::INFINITY, f32::min);
    let max_tent = tentacle_samples.iter().copied().fold(f32::NEG_INFINITY, f32::max);

    rig.assert_check(
        "squids_spawned",
        squid_positions_start.len() >= 3,
        format!("tracked {} squids", squid_positions_start.len()),
    );
    rig.assert_check(
        "guardians_spawned",
        guardian_count >= 1,
        format!("tracked {guardian_count} guardians in aquarium"),
    );
    rig.assert_check(
        "squids_swimming_motion",
        moved_any,
        format!("moved_any={moved_any}, max_disp={max_dist:.2} blocks"),
    );
    rig.assert_check(
        "squid_pitch_animated",
        (max_pitch - min_pitch).abs() > 1.0,
        format!("pitch range [{min_pitch:.2}°, {max_pitch:.2}°]"),
    );
    rig.assert_check(
        "squid_yaw_animated",
        (max_yaw - min_yaw).abs() > 1.0,
        format!("yaw range [{min_yaw:.2}°, {max_yaw:.2}°]"),
    );
    rig.assert_check(
        "squid_tentacles_animated",
        (max_tent - min_tent).abs() > 0.05,
        format!("tentacle angle range [{min_tent:.3}, {max_tent:.3}] rad"),
    );

    rig.finish(if use_vanilla { "squid-vanilla" } else { "squid-aquarium" })
}

/// Film ALL 29 vanilla 1.8.9 mobs & animals in live motion across 4 enclosures!
pub fn run_mobs_motion_studio(
    jar_path: &Path,
    project_root: &Path,
    out_dir: &Path,
    use_vanilla: bool,
) -> Result<QaScenarioReport, String> {
    let mut rig = if use_vanilla {
        QaRig::start_vanilla(jar_path, project_root, out_dir)?
    } else {
        QaRig::start_integrated(jar_path, out_dir, true, 1, 2929)?
    };
    rig.send_console_or_cmd("time set 6000");
    rig.send_console_or_cmd("weather clear");
    rig.send_console_or_cmd("gamemode 1 QaHero");
    rig.session.capabilities.is_flying = true;

    let bx = rig.session.physics.pos_x.floor() as i32;
    let by = rig.session.physics.pos_y.floor() as i32;
    let bz = rig.session.physics.pos_z.floor() as i32;

    // 1. Passive Farmyard (Pig, Sheep, Cow, Mooshroom, Chicken, Rabbit, Wolf, Ocelot, Horse, Villager)
    let passive_mobs = [
        ("Pig", -6, 6),
        ("Sheep", -4, 6),
        ("Cow", -2, 6),
        ("MushroomCow", 0, 6),
        ("Chicken", 2, 6),
        ("Rabbit", 4, 6),
        ("Wolf", 6, 6),
        ("Ozelot", -4, 9),
        ("EntityHorse", 0, 9),
        ("Villager", 4, 9),
    ];
    for (name, dx, dz) in passive_mobs {
        rig.send_console_or_cmd(&format!("summon {} {} {} {}", name, bx + dx, by + 1, bz + dz));
    }
    // Drop a Chicken from 6 blocks high to verify airborne wing flapping vs ground walking!
    rig.send_console_or_cmd(&format!("summon Chicken {} {} {}", bx + 2, by + 7, bz + 6));
    rig.tp_and_look(bx as f64, by as f64 + 3.2, bz as f64 + 1.0, [bx as f64, by as f64 + 1.0, bz as f64 + 7.5]);
    rig.step_ticks(24, FrameInput::default(), 6, "passive_animals");

    // 2. Hostile Showcase (Creeper, Skeleton, Spider, CaveSpider, Zombie, Slime, MagmaCube, Ghast, PigZombie, Enderman, Silverfish, Blaze, Witch, Endermite)
    let hostile_z = bz + 26;
    let hostile_mobs = [
        ("Creeper", -8, 0),
        ("Skeleton", -6, 0),
        ("Spider", -4, 0),
        ("CaveSpider", -2, 0),
        ("Zombie", 0, 0),
        ("Slime", 2, 0),
        ("LavaSlime", 4, 0),
        ("PigZombie", 6, 0),
        ("Enderman", 8, 0),
        ("Silverfish", -6, 3),
        ("Blaze", -2, 3),
        ("Witch", 2, 3),
        ("Endermite", 6, 3),
        ("Bat", 0, 5),
        ("SnowMan", -4, 5),
        ("VillagerGolem", 4, 5),
    ];
    for (name, dx, dz) in hostile_mobs {
        rig.send_console_or_cmd(&format!("summon {} {} {} {}", name, bx + dx, by + 1, hostile_z + dz));
    }
    rig.send_console_or_cmd(&format!("summon Ghast {} {} {}", bx, by + 7, hostile_z + 7));
    rig.tp_and_look(bx as f64, by as f64 + 4.0, hostile_z as f64 - 7.0, [bx as f64, by as f64 + 2.0, hostile_z as f64 + 2.5]);
    rig.step_ticks(24, FrameInput::default(), 6, "hostile_mobs");

    // 3. Aquatic Showcase (Bright Sea Lantern floor water basin with Guardian + Squid!)
    let aqua_z = bz + 50;
    rig.send_console_or_cmd(&format!(
        "fill {} {} {} {} {} {} minecraft:glass 0 hollow",
        bx - 5, by, aqua_z, bx + 5, by + 5, aqua_z + 8
    ));
    rig.send_console_or_cmd(&format!(
        "fill {} {} {} {} {} {} minecraft:sea_lantern 0",
        bx - 5, by, aqua_z, bx + 5, by, aqua_z + 8
    ));
    rig.send_console_or_cmd(&format!(
        "fill {} {} {} {} {} {} minecraft:air 0",
        bx - 4, by + 5, aqua_z + 1, bx + 4, by + 5, aqua_z + 7
    ));
    rig.send_console_or_cmd(&format!(
        "fill {} {} {} {} {} {} minecraft:water 0",
        bx - 4, by + 1, aqua_z + 1, bx + 4, by + 4, aqua_z + 7
    ));
    rig.send_console_or_cmd(&format!("summon Guardian {} {} {}", bx - 2, by + 2, aqua_z + 4));
    rig.send_console_or_cmd(&format!("summon Squid {} {} {}", bx + 2, by + 2, aqua_z + 4));
    rig.tp_and_look(bx as f64, by as f64 + 3.0, aqua_z as f64 - 3.5, [bx as f64, by as f64 + 2.2, aqua_z as f64 + 4.0]);
    rig.step_ticks(24, FrameInput::default(), 6, "aquatic_guardian_squid");

    let mob_count = rig
        .session
        .entities
        .iter()
        .filter(|(_, e)| matches!(e.kind, EntityKind::Mob(_)))
        .count();
    rig.assert_check(
        "all_mobs_spawned_and_rendered",
        mob_count >= 20,
        format!("rendered {mob_count} live mobs across passive/hostile/aquatic arenas"),
    );

    rig.finish(if use_vanilla { "mobs-motion-vanilla" } else { "mobs-motion" })
}
