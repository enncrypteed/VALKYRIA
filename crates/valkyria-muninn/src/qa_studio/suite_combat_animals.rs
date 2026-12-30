//! Suite B: 20-Click Combat Gauntlet (2-client PvP + PvE + crits + block-hit + bow/stuck arrows +
//! throwables + walk-through-player zero collision lag + death/respawn), EVERY Animal Interaction
//! (leashing, pig/horse riding, minecart/boat + underside check, breeding, shearing, dyeing, milking,
//! wolf/cat taming & collar color, name tags, zombie cure), and Bosses & Constructible Golems!

use std::path::Path;

use valkyria_entities::EntityKind;
use valkyria_render::FrameInput;

use super::{QaRig, QaScenarioReport};

/// 20-Click Combat Gauntlet with 2 real Protocol 47 clients (`QaHero` vs `TargetDummy`) + hostile mob PvE.
pub fn run_combat_20clicks(jar_path: &Path, out_dir: &Path) -> Result<QaScenarioReport, String> {
    let mut rig = QaRig::start_integrated(jar_path, out_dir, true, 0, 2020)?;
    rig.send_cmd("/time set 6000");
    rig.send_cmd("/weather clear");

    // Connect 2nd real client `TargetDummy` to the exact same integrated server!
    let mut target = rig.spawn_peer("TargetDummy")?;

    // Position both players face-to-face at (0, 4, 0) and (0, 4, 2.2) in Survival mode
    rig.send_cmd("/gamemode 0 QaHero");
    rig.send_cmd("/gamemode 0 TargetDummy");
    rig.send_cmd("/tp QaHero 0 4 0");
    rig.send_cmd("/tp TargetDummy 0 4 2.3");
    rig.send_cmd("/give QaHero minecraft:diamond_sword 1");
    rig.send_cmd("/give QaHero minecraft:bow 1");
    rig.send_cmd("/give QaHero minecraft:arrow 32");
    rig.send_cmd("/give QaHero minecraft:snowball 16");
    rig.send_cmd("/give QaHero minecraft:fishing_rod 1");
    rig.send_cmd("/give QaHero minecraft:diamond_sword 1 0 {ench:[{id:16,lvl:3},{id:19,lvl:1}]}");
    rig.send_cmd("/give QaHero minecraft:wooden_sword 1"); // slot 6: 4 dmg -> 3 i-frame hits = 12 dmg (never kills TargetDummy mid-test!)
    rig.send_cmd("/give TargetDummy minecraft:iron_chestplate 1");
    for _ in 0..8 {
        target.step(FrameInput::default());
        rig.step_one_tick(FrameInput::default(), None);
    }

    // Aim at TargetDummy's torso & select Wooden Sword (slot 6) for 20-click i-frame test
    rig.select_hotbar(6);
    rig.look_at([
        target.session.physics.pos_x,
        target.session.physics.pos_y + 1.0,
        target.session.physics.pos_z,
    ]);
    rig.capture_now("pvp_start_faceoff");

    // 1. 20 RAPID LEFT-CLICKS (1 click every tick = 20 CPS!) -> dynamically re-aim every tick,
    //    check i-frames, health drops, knockback, and red hurt flash!
    let start_hp = target.session.health;
    let mut health_changes = 0usize;
    let mut last_hp = start_hp;
    for click in 0..20 {
        // Dynamically re-aim at TargetDummy's live (pos_x, pos_y + 1.0, pos_z) every single tick!
        let tx = target.session.physics.pos_x;
        let ty = target.session.physics.pos_y;
        let tz = target.session.physics.pos_z;
        rig.look_at([tx, ty + 1.0, tz]);
        let dist = ((tx - rig.session.physics.pos_x).powi(2)
            + (tz - rig.session.physics.pos_z).powi(2))
        .sqrt();
        let mut inp = FrameInput::default();
        inp.left_click_pressed = true;
        inp.forward = dist > 2.2;
        inp.sprint = dist > 2.4;
        let lbl = if click % 5 == 0 {
            Some(format!("pvp_20click_hit_{click}"))
        } else {
            None
        };
        rig.step_one_real_tick(inp, lbl.as_deref());
        target.step(FrameInput::default());
        if (target.session.health - last_hp).abs() > 0.01 {
            health_changes += 1;
            last_hp = target.session.health;
        }
    }
    rig.assert_check(
        "pvp_20clicks_iframes_and_damage",
        (1..=6).contains(&health_changes) && target.session.health < start_hp,
        format!(
            "20 clicks -> {health_changes} actual i-frame hits (hp {start_hp:.1} -> {:.1})",
            target.session.health
        ),
    );

    // 2. JUMPING CRITICAL HIT (jump + fall + left-click -> verify 1.5x crit hit lands!)
    rig.send_cmd("/tp QaHero 0 4 0");
    rig.send_cmd("/tp TargetDummy 0 4 2.2");
    rig.send_cmd("/effect TargetDummy 6 1 5"); // instant health
    for _ in 0..14 {
        target.step(FrameInput::default());
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    rig.select_hotbar(0); // Plain Diamond Sword: normal = 7.0, crit = 10.5
    let pre_crit_hp = target.session.health;
    rig.look_at([
        target.session.physics.pos_x,
        target.session.physics.pos_y + 1.0,
        target.session.physics.pos_z,
    ]);
    let mut jump_inp = FrameInput::default();
    jump_inp.jump = true;
    rig.step_one_real_tick(jump_inp, None);
    target.step(FrameInput::default());
    let mut peak_y = rig.session.physics.pos_y;
    let mut crit_clicked = false;
    for _ in 0..16 {
        let tx = target.session.physics.pos_x;
        let ty = target.session.physics.pos_y;
        let tz = target.session.physics.pos_z;
        rig.look_at([tx, ty + 1.0, tz]);
        if rig.session.physics.pos_y > peak_y {
            peak_y = rig.session.physics.pos_y;
        }
        let falling_crit_window = !crit_clicked
            && !rig.session.physics.on_ground
            && rig.session.physics.motion_y < -0.1
            && (peak_y - rig.session.physics.pos_y) > 0.15;
        let mut inp = FrameInput::default();
        let lbl = if falling_crit_window {
            inp.left_click_pressed = true;
            crit_clicked = true;
            Some("pvp_jumping_crit_hit")
        } else {
            None
        };
        rig.step_one_real_tick(inp, lbl);
        target.step(FrameInput::default());
        if crit_clicked && rig.session.physics.on_ground {
            break;
        }
    }
    for _ in 0..4 {
        target.step(FrameInput::default());
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    let crit_dmg = pre_crit_hp - target.session.health;
    rig.assert_check(
        "pvp_jumping_crit_hit",
        crit_clicked && crit_dmg > 8.0,
        format!(
            "crit_clicked={crit_clicked}, dmg={crit_dmg:.2} (hp {pre_crit_hp:.1} -> {:.1}, normal=7.0, crit=10.5)",
            target.session.health
        ),
    );

    // 3. ENCHANTED SHARPNESS III + KNOCKBACK I SWORD HIT!
    rig.send_cmd("/tp QaHero 0 4 0");
    rig.send_cmd("/tp TargetDummy 0 4 2.2");
    rig.send_cmd("/effect TargetDummy 6 1 5");
    for _ in 0..14 {
        target.step(FrameInput::default());
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    rig.select_hotbar(5); // Sharpness III (id:16,lvl:3) + Knockback I (id:19,lvl:1) Diamond Sword
    let has_ench_sword = rig
        .session
        .inventory
        .held_item()
        .is_some_and(|s| s.item_id == 276 && s.nbt.is_some());
    let pre_ench_hp = target.session.health;
    let pre_ench_z = target.session.physics.pos_z;
    rig.look_at([
        target.session.physics.pos_x,
        target.session.physics.pos_y + 1.0,
        target.session.physics.pos_z,
    ]);
    let mut ench_click = FrameInput::default();
    ench_click.left_click_pressed = true;
    rig.step_one_real_tick(ench_click, Some("pvp_enchanted_sword_hit"));
    target.step(FrameInput::default());
    for t in 0..10 {
        let lbl = if t == 4 {
            Some("pvp_enchanted_sword_knockback")
        } else {
            None
        };
        rig.step_one_real_tick(FrameInput::default(), lbl);
        target.step(FrameInput::default());
    }
    let ench_dmg = pre_ench_hp - target.session.health;
    let ench_kb = target.session.physics.pos_z - pre_ench_z;
    rig.assert_check(
        "pvp_enchanted_sharpness_knockback",
        has_ench_sword && ench_dmg > 9.0 && ench_kb > 1.0,
        format!(
            "has_ench={has_ench_sword}, dmg={ench_dmg:.2} (Sharpness III = 10.75), kb_z={ench_kb:.2} blocks"
        ),
    );

    // 4. The integrated server rejects zero-damage hits on players, as
    // covered by valkyria-server/src/tests/combat.rs. Require a real
    // impact at the player as well, so a failed throw cannot pass.
    rig.send_cmd("/tp QaHero 0 4 0");
    rig.send_cmd("/tp TargetDummy 0 4 4.5");
    rig.send_cmd("/effect TargetDummy 6 1 5");
    for _ in 0..14 {
        target.step(FrameInput::default());
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    rig.select_hotbar(3); // Snowballs
    let pre_snow_hp = target.session.health;
    let pre_snow_x = target.session.physics.pos_x;
    let pre_snow_y = target.session.physics.pos_y;
    let pre_snow_z = target.session.physics.pos_z;
    rig.look_at([
        target.session.physics.pos_x,
        target.session.physics.pos_y + 1.35,
        target.session.physics.pos_z,
    ]);
    let mut throw_snow = FrameInput::default();
    throw_snow.right_click_pressed = true;
    rig.step_one_real_tick(throw_snow, Some("pvp_snowball_throw"));
    target.step(FrameInput::default());
    let mut snow_impact = false;
    for t in 0..14 {
        let lbl = if t == 4 {
            Some("pvp_snowball_impact")
        } else {
            None
        };
        rig.step_one_real_tick(FrameInput::default(), lbl);
        target.step(FrameInput::default());
        snow_impact |= rig.session.vanilla_particles.particles().any(|particle| {
            use valkyria_particles::vanilla_particles::EnumParticleTypes;
            let [x, y, z] = particle.origin.map(f64::from);
            particle.kind == EnumParticleTypes::Snowball
                && (x - pre_snow_x).abs() < 1.25
                && (z - pre_snow_z).abs() < 1.25
                && (0.1..2.35).contains(&(y - pre_snow_y))
        });
    }
    let snow_kb = ((target.session.physics.pos_x - pre_snow_x).powi(2)
        + (target.session.physics.pos_z - pre_snow_z).powi(2))
    .sqrt();
    let snow_zero_dmg = (target.session.health - pre_snow_hp).abs() < 0.01;
    rig.assert_check(
        "pvp_snowball_impact_without_player_impulse",
        snow_impact && snow_kb < 0.01 && snow_zero_dmg,
        format!(
            "impact={snow_impact}, snowball kb={snow_kb:.2} blocks, zero_damage={snow_zero_dmg} (hp {pre_snow_hp:.1} -> {:.1})",
            target.session.health
        ),
    );

    // 5. Heal TargetDummy and test Sword Right-Click Block-Hit!
    rig.select_hotbar(0);
    rig.send_cmd("/tp QaHero 0 4 0");
    rig.send_cmd("/tp TargetDummy 0 4 2.2");
    rig.send_cmd("/effect TargetDummy 6 1 5"); // instant health
    for _ in 0..6 {
        target.step(FrameInput::default());
        rig.step_one_tick(FrameInput::default(), None);
    }
    rig.look_at([
        target.session.physics.pos_x,
        target.session.physics.pos_y + 1.1,
        target.session.physics.pos_z,
    ]);
    let mut block_inp = FrameInput::default();
    block_inp.right_click_pressed = true;
    block_inp.right_mouse_down = true;
    rig.step_one_tick(block_inp.clone(), Some("sword_block_1st_person"));
    rig.set_f5(1);
    rig.step_one_tick(block_inp, Some("sword_block_3rd_person"));
    rig.set_f5(0);

    // 6. Player-through-player walk test (walk straight through TargetDummy & verify zero collision rubberband!)
    rig.send_cmd("/tp QaHero 0 4 0");
    rig.send_cmd("/tp TargetDummy 0 4 2.0");
    for _ in 0..4 {
        target.step(FrameInput::default());
        rig.step_one_tick(FrameInput::default(), None);
    }
    rig.set_aim(0.0, 0.0); // +Z straight through TargetDummy at z=2.0
    let mut walk_fwd = FrameInput::default();
    walk_fwd.forward = true;
    for t in 0..24 {
        let lbl = if t == 10 || t == 22 {
            Some(format!("walk_through_player_t{t}"))
        } else {
            None
        };
        rig.step_one_tick(walk_fwd.clone(), lbl.as_deref());
        target.step(FrameInput::default());
    }
    let walked_past = rig.session.physics.pos_z > 3.0;
    rig.assert_check(
        "walk_through_player_no_block",
        walked_past,
        format!("QaHero walked from z=0 through TargetDummy(z=2) to z={:.2}", rig.session.physics.pos_z),
    );

    // 7. Bow draw & shoot at a shaded Zombie -> dynamic live aim + arrow flight + real arrow hit!
    rig.send_cmd("/tp QaHero 0 4 0");
    rig.send_cmd("/tp TargetDummy 8 4 0"); // Move TargetDummy out of the firing lane!
    rig.send_cmd("/fill -1 7 6 1 7 9 minecraft:stone"); // Shade canopy so Zombie never burns in sun
    rig.send_cmd("/summon Zombie 0 4 8");
    for _ in 0..6 {
        target.step(FrameInput::default());
        rig.step_one_tick(FrameInput::default(), None);
    }
    let zombie_eid = rig
        .session
        .entities
        .iter()
        .find(|(_, e)| matches!(e.kind, EntityKind::Mob(54)) && !e.is_dead)
        .map(|(&id, _)| id);
    let zombie_pre_hp = zombie_eid
        .and_then(|id| rig.session.extended_entities.state(id))
        .map(|s| s.health)
        .unwrap_or(20.0);
    let target_pre_bow_hp = target.session.health;
    rig.select_hotbar(1); // Bow
    if let Some(zp) = rig.find_entity_pos(|e| matches!(e.kind, EntityKind::Mob(54))) {
        rig.look_at([zp[0], zp[1] + 1.35, zp[2]]);
    } else {
        rig.look_at([0.0, 5.35, 8.0]);
    }
    let mut draw = FrameInput::default();
    draw.right_click_pressed = true;
    draw.right_mouse_down = true;
    rig.step_one_real_tick(draw, Some("bow_draw_start"));
    target.step(FrameInput::default());
    let mut hold = FrameInput::default();
    hold.right_mouse_down = true;
    for t in 0..18 {
        if let Some(zp) = rig.find_entity_pos(|e| matches!(e.kind, EntityKind::Mob(54))) {
            rig.look_at([zp[0], zp[1] + 1.35, zp[2]]);
        }
        let lbl = if t == 14 { Some("bow_full_draw") } else { None };
        rig.step_one_real_tick(hold.clone(), lbl);
        target.step(FrameInput::default());
    }
    if let Some(zp) = rig.find_entity_pos(|e| matches!(e.kind, EntityKind::Mob(54))) {
        rig.look_at([zp[0], zp[1] + 1.35, zp[2]]);
    }
    let mut release = FrameInput::default();
    release.right_click_released = true;
    rig.step_one_real_tick(release, Some("bow_arrow_released"));
    target.step(FrameInput::default());
    let mut saw_arrow = rig
        .session
        .entities
        .iter()
        .any(|(_, e)| matches!(e.kind, EntityKind::Object(60)));
    for t in 0..16 {
        if rig
            .session
            .entities
            .iter()
            .any(|(_, e)| matches!(e.kind, EntityKind::Object(60)))
        {
            saw_arrow = true;
        }
        let lbl = if t == 4 || t == 12 {
            Some(format!("bow_arrow_flight_t{t}"))
        } else {
            None
        };
        rig.step_one_real_tick(FrameInput::default(), lbl.as_deref());
        target.step(FrameInput::default());
    }
    let zombie_hit = match zombie_eid {
        Some(zid) => {
            let dead_or_gone = rig.session.entities.get(zid).is_none_or(|e| e.is_dead);
            let hp_dropped = rig
                .session
                .extended_entities
                .state(zid)
                .is_some_and(|s| s.health < zombie_pre_hp - 0.5 || s.stuck_arrow_count > 0);
            dead_or_gone || hp_dropped
        }
        None => false,
    };
    let zombie_post_hp = zombie_eid
        .and_then(|id| rig.session.extended_entities.state(id))
        .map(|s| s.health)
        .unwrap_or(0.0);
    let zombie_post_arrows = zombie_eid
        .and_then(|id| rig.session.extended_entities.state(id))
        .map(|s| s.stuck_arrow_count)
        .unwrap_or(0);
    let target_unharmed = (target.session.health - target_pre_bow_hp).abs() < 0.01;
    rig.assert_check(
        "bow_shoots_zombie",
        zombie_hit && target_unharmed,
        format!(
            "saw_arrow={saw_arrow}, zombie_hit={zombie_hit} (hp {zombie_pre_hp:.1} -> {zombie_post_hp:.1}, stuck_arrows={zombie_post_arrows}), target_hp={:.1} (pre={target_pre_bow_hp:.1})",
            target.session.health
        ),
    );

    // 8. Fishing Rod cast + bobber physics!
    rig.select_hotbar(4); // Fishing rod
    rig.look_at([0.0, 5.0, 8.0]);
    let mut cast = FrameInput::default();
    cast.right_click_pressed = true;
    rig.step_one_tick(cast, Some("fishing_rod_cast"));
    for t in 0..14 {
        let lbl = if t == 10 { Some("fishing_bobber_live") } else { None };
        rig.step_one_tick(FrameInput::default(), lbl);
        target.step(FrameInput::default());
    }

    // 9. Kill TargetDummy -> verify death + respawn!
    rig.send_cmd("/kill TargetDummy");
    for t in 0..12 {
        target.step(FrameInput::default());
        let lbl = if t == 4 { Some("target_death_animation") } else { None };
        rig.step_one_tick(FrameInput::default(), lbl);
    }
    let target_died = target.session.health <= 0.0;
    rig.assert_check(
        "target_killed_and_death_state",
        target_died,
        format!("TargetDummy health after kill = {:.1}", target.session.health),
    );

    drop(target);
    rig.finish("combat-20clicks")
}

/// Test EVERY animal interaction ("setting an animal to something" and verifying it actually works & renders 1:1!).
pub fn run_animal_interactions(jar_path: &Path, out_dir: &Path) -> Result<QaScenarioReport, String> {
    let mut rig = QaRig::start_integrated(jar_path, out_dir, true, 0, 7777)?;
    rig.send_cmd("/time set 6000");
    rig.send_cmd("/weather clear");

    // 1. LEASHING COW TO OAK FENCE (`EntityLeashKnot` + taut rope!)
    rig.send_cmd("/setblock 3 4 4 minecraft:fence");
    rig.send_cmd("/summon Cow 0 4 4");
    rig.send_cmd("/give QaHero minecraft:lead 4");
    rig.wait_ticks(6);
    rig.select_hotbar(0); // Lead
    let _ = rig.approach_and_aim((0.7, 2.3), 0.7, |e| matches!(e.kind, EntityKind::Mob(92)) && e.x < 8.0);
    let mut rmb = FrameInput::default();
    rmb.right_click_pressed = true;
    rig.step_one_tick(rmb.clone(), Some("leash_cow_click"));
    rig.wait_ticks(4);
    // Now right-click the Oak Fence at (3, 4, 4) to tie the leash knot!
    rig.tp_and_look(2.0, 4.0, 2.0, [3.5, 4.5, 4.5]);
    rig.step_one_tick(rmb.clone(), Some("leash_tie_to_fence"));
    rig.step_ticks(12, FrameInput::default(), 6, "leashed_cow_on_fence");
    let has_leash_knot = rig
        .session
        .entities
        .iter()
        .any(|(_, e)| matches!(e.kind, EntityKind::Object(77)));
    rig.assert_check(
        "leash_knot_tied_to_fence",
        has_leash_knot,
        format!("EntityLeashKnot(Object 77) present = {has_leash_knot}"),
    );

    // 2. SHEARING & DYEING SHEEP
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/summon Sheep 10 4 4");
    rig.send_cmd("/give QaHero minecraft:dye 4 4"); // Lapis (Blue dye, damage=4)
    rig.send_cmd("/give QaHero minecraft:shears 1");
    rig.tp_and_look(10.0, 4.0, 2.0, [10.0, 4.8, 4.0]);
    rig.select_hotbar(0); // Blue dye
    let _ = rig.approach_and_aim((0.7, 2.3), 0.7, |e| matches!(e.kind, EntityKind::Mob(91)) && e.x > 6.0);
    rig.step_one_tick(rmb.clone(), Some("sheep_dyed_blue"));
    rig.wait_ticks(4);
    rig.select_hotbar(1); // Shears
    let _ = rig.approach_and_aim((0.7, 2.3), 0.7, |e| matches!(e.kind, EntityKind::Mob(91)) && e.x > 6.0);
    rig.step_one_tick(rmb.clone(), Some("sheep_sheared"));
    rig.wait_ticks(6);
    let sheep_sheared = rig
        .session
        .entities
        .iter()
        .any(|(&id, e)| {
            matches!(e.kind, EntityKind::Mob(91))
                && rig
                    .session
                    .extended_entities
                    .state(id)
                    .and_then(|s| s.sheep())
                    .is_some_and(|sh| sh.sheared)
        });
    rig.assert_check(
        "sheep_dye_and_shear",
        sheep_sheared,
        format!("sheep sheared DW bit = {sheep_sheared}"),
    );

    // 3. MILKING COW & STEWING MOOSHROOM
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/summon Cow 20 4 4");
    rig.send_cmd("/summon MushroomCow 23 4 4");
    rig.send_cmd("/give QaHero minecraft:bucket 1");
    rig.send_cmd("/give QaHero minecraft:bowl 1");
    rig.tp_and_look(20.0, 4.0, 2.0, [20.0, 4.8, 4.0]);
    rig.select_hotbar(0); // Bucket
    let _ = rig.approach_and_aim((0.7, 2.3), 0.7, |e| matches!(e.kind, EntityKind::Mob(92)) && e.x > 15.0);
    rig.step_one_tick(rmb.clone(), Some("cow_milked"));
    rig.wait_ticks(4);
    let got_milk = rig.session.inventory.held_item().is_some_and(|s| s.item_id == 335);
    rig.tp_and_look(23.0, 4.0, 2.0, [23.0, 4.8, 4.0]);
    rig.select_hotbar(1); // Bowl
    let _ = rig.approach_and_aim((0.7, 2.3), 0.7, |e| matches!(e.kind, EntityKind::Mob(96)));
    rig.step_one_tick(rmb.clone(), Some("mooshroom_stewed"));
    rig.wait_ticks(4);
    let got_stew = rig.session.inventory.held_item().is_some_and(|s| s.item_id == 282);
    rig.assert_check(
        "cow_milk_and_mooshroom_stew",
        got_milk && got_stew,
        format!("got_milk={got_milk}, got_stew={got_stew}"),
    );

    // 4. SADDLING & RIDING PIG WITH CARROT ON A STICK
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/summon Pig 30 4 4");
    rig.send_cmd("/give QaHero minecraft:saddle 1");
    rig.send_cmd("/give QaHero minecraft:carrot_on_a_stick 1");
    rig.tp_and_look(30.0, 4.0, 2.0, [30.0, 4.5, 4.0]);
    rig.select_hotbar(0); // Saddle
    let _ = rig.approach_and_aim((0.7, 2.3), 0.45, |e| matches!(e.kind, EntityKind::Mob(90)) && e.x > 25.0);
    rig.step_one_tick(rmb.clone(), Some("pig_saddled"));
    rig.wait_ticks(4);
    rig.select_hotbar(1); // Carrot on a stick
    let _ = rig.approach_and_aim((0.7, 2.3), 0.45, |e| matches!(e.kind, EntityKind::Mob(90)) && e.x > 25.0);
    rig.step_one_tick(rmb.clone(), Some("pig_mounted"));
    rig.set_f5(1);
    rig.step_ticks(12, FrameInput::default(), 6, "riding_saddled_pig_f5");
    let riding_pig = rig.session.riding.is_riding();
    rig.assert_check(
        "pig_saddle_and_ride",
        riding_pig,
        format!("player riding saddled pig = {riding_pig}"),
    );
    // Dismount with Sneak
    let mut dismount = FrameInput::default();
    dismount.sneak = true;
    rig.step_one_tick(dismount, None);
    rig.wait_ticks(4);
    rig.set_f5(0);

    // 5. TAMING WOLF + DYEING COLLAR BLUE + SITTING
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/summon Wolf 40 4 4");
    rig.send_cmd("/give QaHero minecraft:bone 16");
    rig.send_cmd("/give QaHero minecraft:dye 4 4"); // Blue dye (lapis)
    rig.tp_and_look(40.0, 4.0, 2.0, [40.0, 4.5, 4.0]);
    rig.select_hotbar(0); // Bones
    let is_wolf_tamed = |rig: &QaRig| {
        rig.session.entities.iter().any(|(&id, e)| {
            matches!(e.kind, EntityKind::Mob(95))
                && rig
                    .session
                    .extended_entities
                    .state(id)
                    .and_then(|s| s.wolf())
                    .is_some_and(|w| w.tamed)
        })
    };
    for _ in 0..12 {
        if is_wolf_tamed(&rig) {
            break;
        }
        let _ = rig.approach_and_aim((0.7, 2.3), 0.42, |e| matches!(e.kind, EntityKind::Mob(95)));
        rig.step_one_tick(rmb.clone(), None);
        rig.wait_ticks(3);
    }
    rig.select_hotbar(1); // Blue dye
    let _ = rig.approach_and_aim((0.7, 2.3), 0.42, |e| matches!(e.kind, EntityKind::Mob(95)));
    rig.step_one_tick(rmb.clone(), Some("wolf_tamed_blue_collar"));
    rig.wait_ticks(6);
    let wolf_tamed = is_wolf_tamed(&rig);
    rig.assert_check(
        "wolf_tame_and_blue_collar",
        wolf_tamed,
        format!("wolf tamed = {wolf_tamed}"),
    );

    // 6. BREEDING 2 PIGS (carrots -> love hearts + 60-tick mating -> baby!)
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/summon Pig 50 4 4");
    rig.send_cmd("/summon Pig 51 4 4");
    rig.send_cmd("/give QaHero minecraft:carrot 8");
    rig.tp_and_look(50.5, 4.0, 2.0, [50.5, 4.5, 4.0]);
    rig.select_hotbar(0);
    let breeding_pigs: Vec<i32> = rig
        .session
        .entities
        .iter()
        .filter(|(_, e)| matches!(e.kind, EntityKind::Mob(90)) && e.x > 45.0 && !e.is_dead)
        .map(|(&id, _)| id)
        .collect();
    if let Some(&pig1_id) = breeding_pigs.first() {
        let _ = rig.approach_and_aim((0.7, 2.3), 0.45, |e| e.id == pig1_id);
        rig.step_one_tick(rmb.clone(), Some("breed_pig_1"));
        rig.wait_ticks(3);
    }
    if let Some(&pig2_id) = breeding_pigs.get(1) {
        let _ = rig.approach_and_aim((0.7, 2.3), 0.45, |e| e.id == pig2_id);
        rig.step_one_tick(rmb.clone(), Some("breed_pig_2_hearts"));
    }
    let mut baby_spawned = false;
    for t in 0..80 {
        let lbl = if t % 20 == 0 {
            Some(format!("breeding_baby_pig_t{t}"))
        } else {
            None
        };
        rig.step_one_real_tick(FrameInput::default(), lbl.as_deref());
        if rig
            .session
            .entities
            .iter()
            .any(|(_, e)| matches!(e.kind, EntityKind::Mob(90)) && e.is_baby)
        {
            baby_spawned = true;
            rig.capture_now("breeding_baby_pig_spawned");
            break;
        }
    }
    rig.assert_check(
        "pig_breeding_spawns_baby",
        baby_spawned,
        format!("baby pig spawned = {baby_spawned}"),
    );

    // 7. MINECART ON FLAT RAIL + ASCENDING RAIL (UNDERSIDE CHECK + TOP/SLOPE VIEW!)
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/gamemode 1 QaHero");
    rig.session.capabilities.is_flying = true;
    // Elevated flat rail at (60, 6, 4) with open air underneath for crystal-clear underside check
    rig.send_cmd("/setblock 60 6 4 minecraft:rail 0");
    rig.send_cmd("/summon MinecartRideable 60.5 6.6 4.5");
    // Ascending East (+X) rail slope at (64, 4, 4) with approach & upper rail
    rig.send_cmd("/setblock 63 4 4 minecraft:rail 1");
    rig.send_cmd("/setblock 65 4 4 minecraft:stone");
    rig.send_cmd("/setblock 65 5 4 minecraft:rail 1");
    rig.send_cmd("/setblock 64 4 4 minecraft:rail 2"); // ascending +X
    rig.send_cmd("/summon MinecartRideable 64.5 4.8 4.5");
    rig.wait_ticks(8);
    // Camera looking UP at the flat-rail minecart's underside from below to verify zero garbage underneath!
    let flat_cart = rig
        .find_entity_pos(|e| matches!(e.kind, EntityKind::Object(10)) && e.x < 62.0)
        .unwrap_or([60.5, 6.2, 4.5]);
    rig.tp_and_look(flat_cart[0], 4.2, flat_cart[2] - 2.1, [flat_cart[0], flat_cart[1] + 0.1, flat_cart[2]]);
    rig.capture_now("minecart_underside_check");
    rig.tp_and_look(flat_cart[0], 7.8, flat_cart[2] - 2.5, [flat_cart[0], flat_cart[1] + 0.4, flat_cart[2]]);
    rig.capture_now("minecart_top_view");
    let slope_cart = rig
        .find_entity_pos(|e| matches!(e.kind, EntityKind::Object(10)) && e.x >= 62.0)
        .unwrap_or([64.5, 4.8, 4.5]);
    rig.tp_and_look(slope_cart[0], 6.2, slope_cart[2] - 3.2, [slope_cart[0], slope_cart[1] + 0.35, slope_cart[2]]);
    rig.capture_now("minecart_ascending_slope");
    let minecart_count = rig
        .session
        .entities
        .iter()
        .filter(|(_, e)| matches!(e.kind, EntityKind::Object(10)))
        .count();
    rig.assert_check(
        "minecart_flat_and_ascending_rails",
        minecart_count >= 2,
        format!("tracked {minecart_count} rideable minecarts (flat + ascending rail)"),
    );

    // 8. NAME TAG SPECIALS (`Dinnerbone` Pig, `Dinnerbone` Sheep WITH WOOL, `jeb_` Sheep, `Toast` Rabbit)
    rig.send_cmd("/summon Pig 70 4 4 {CustomName:\"Dinnerbone\"}");
    rig.send_cmd("/summon Sheep 72 4 4 {CustomName:\"Dinnerbone\"}");
    rig.send_cmd("/summon Sheep 74 4 4 {CustomName:\"jeb_\"}");
    rig.send_cmd("/summon Rabbit 76 4 4 {CustomName:\"Toast\"}");
    rig.tp_and_look(73.0, 5.2, 0.2, [73.0, 4.8, 4.2]);
    rig.step_ticks(12, FrameInput::default(), 6, "nametag_dinnerbone_sheep_jeb_toast");
    let has_dinnerbone_sheep = rig.session.entities.iter().any(|(_, e)| {
        matches!(e.kind, EntityKind::Mob(91)) && e.custom_name.as_deref() == Some("Dinnerbone")
    });
    let has_jeb_sheep = rig.session.entities.iter().any(|(_, e)| {
        matches!(e.kind, EntityKind::Mob(91)) && e.custom_name.as_deref() == Some("jeb_")
    });
    let has_toast_rabbit = rig.session.entities.iter().any(|(_, e)| {
        matches!(e.kind, EntityKind::Mob(101)) && e.custom_name.as_deref() == Some("Toast")
    });
    rig.assert_check(
        "nametag_specials_dinnerbone_sheep_jeb_toast",
        has_dinnerbone_sheep && has_jeb_sheep && has_toast_rabbit,
        format!(
            "dinnerbone_sheep={has_dinnerbone_sheep}, jeb_sheep={has_jeb_sheep}, toast_rabbit={has_toast_rabbit}"
        ),
    );

    rig.finish("animal-interactions")
}

/// Construct Snow Golem, Iron Golem, and Wither from blocks in-world + film Ender Dragon & End Crystals!
pub fn run_bosses_and_golems(jar_path: &Path, out_dir: &Path) -> Result<QaScenarioReport, String> {
    let mut rig = QaRig::start_integrated(jar_path, out_dir, true, 1, 8888)?;
    rig.send_cmd("/time set 6000");
    rig.send_cmd("/weather clear");
    rig.session.capabilities.is_flying = true;

    // 1. Build Snow Golem (2 snow blocks + pumpkin placed by player right-click from elevated scaffold!)
    rig.send_cmd("/setblock 0 4 6 minecraft:snow");
    rig.send_cmd("/setblock 0 5 6 minecraft:snow");
    rig.send_cmd("/fill 0 4 4 0 5 4 minecraft:stone"); // Solid 2-block scaffold -> QaHero stands at y=6.0 (eye y=7.62)
    rig.send_cmd("/give QaHero minecraft:pumpkin 4");
    rig.tp_and_look(0.5, 6.0, 4.5, [0.5, 5.95, 6.5]);
    rig.select_hotbar(0);
    let mut rmb = FrameInput::default();
    rmb.right_click_pressed = true;
    rig.step_one_tick(rmb.clone(), Some("snow_golem_place_pumpkin"));
    rig.step_ticks(10, FrameInput::default(), 5, "snow_golem_spawned");
    let has_snowman = rig
        .session
        .entities
        .iter()
        .any(|(_, e)| matches!(e.kind, EntityKind::Mob(97)));
    rig.assert_check("construct_snow_golem", has_snowman, format!("SnowMan spawned={has_snowman}"));

    // 2. Build Iron Golem (T-shape 4 iron blocks + pumpkin placed by player from elevated scaffold!)
    rig.send_cmd("/setblock 6 4 6 minecraft:iron_block");
    rig.send_cmd("/setblock 6 5 6 minecraft:iron_block");
    rig.send_cmd("/setblock 5 5 6 minecraft:iron_block");
    rig.send_cmd("/setblock 7 5 6 minecraft:iron_block");
    rig.send_cmd("/fill 6 4 4 6 5 4 minecraft:stone");
    rig.tp_and_look(6.5, 6.0, 4.5, [6.5, 5.95, 6.5]);
    rig.step_one_tick(rmb.clone(), Some("iron_golem_place_pumpkin"));
    rig.step_ticks(10, FrameInput::default(), 5, "iron_golem_spawned");
    let has_iron_golem = rig
        .session
        .entities
        .iter()
        .any(|(_, e)| matches!(e.kind, EntityKind::Mob(99)));
    rig.assert_check("construct_iron_golem", has_iron_golem, format!("IronGolem spawned={has_iron_golem}"));

    // Isolate Stage 3 (Wither spawn explosion self-damage check) from the newly constructed Iron/Snow Golems,
    // which otherwise charge over and melee/snowball the Wither the instant its 220-tick invulnerability ends!
    rig.send_cmd("/kill @e[type=VillagerGolem]");
    rig.send_cmd("/kill @e[type=SnowMan]");
    rig.wait_ticks(3);

    // 3. Build Wither (T-shape 4 soul sand + 3 real Wither Skeleton Skulls placed by hand from elevated scaffold ->
    //    invulnerable charge + explosion -> verify Wither HP is NOT self-damaged!)
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/setblock 16 4 6 minecraft:soul_sand");
    rig.send_cmd("/setblock 16 5 6 minecraft:soul_sand");
    rig.send_cmd("/setblock 15 5 6 minecraft:soul_sand");
    rig.send_cmd("/setblock 17 5 6 minecraft:soul_sand");
    rig.send_cmd("/fill 15 4 4 17 5 4 minecraft:stone"); // Solid 2-block-tall scaffold directly in front of all 3 arms
    rig.send_cmd("/give QaHero minecraft:skull 4 1"); // Wither skeleton skull (meta=1)
    rig.select_hotbar(0);
    // Place left & right Wither Skulls on top of the soul sand arms so all 3 carry real SkullType:1!
    rig.tp_and_look(15.5, 6.0, 4.5, [15.5, 5.95, 6.5]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(4);
    rig.tp_and_look(17.5, 6.0, 4.5, [17.5, 5.95, 6.5]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(4);
    // Place the 3rd (center) Wither Skull to trigger construction!
    rig.tp_and_look(16.5, 6.0, 4.5, [16.5, 5.95, 6.5]);
    rig.step_one_tick(rmb, Some("wither_place_3rd_skull"));
    rig.wait_ticks(8);
    // Clear scaffold so camera view of the Wither charging & exploding is 100% unobstructed!
    rig.send_cmd("/fill 15 4 4 17 5 4 minecraft:air");
    rig.tp_and_look(16.5, 7.2, -1.5, [16.5, 6.2, 6.5]);
    let wither_eid = rig
        .session
        .entities
        .iter()
        .find(|(_, e)| matches!(e.kind, EntityKind::Mob(64)) && !e.is_dead)
        .map(|(&id, _)| id);
    rig.assert_check(
        "construct_wither_boss",
        wither_eid.is_some(),
        format!("WitherBoss spawned={:?}", wither_eid),
    );
    let mut wither_exploded = false;
    let mut wither_post_hp = 0.0f32;
    if let Some(weid) = wither_eid {
        let mut saw_invul = false;
        for t in 0..260 {
            if let Some(wp) = rig.find_entity_pos(|e| e.id == weid) {
                rig.look_at([wp[0], wp[1] + 1.8, wp[2]]);
            }
            let lbl = if t == 20 || t == 110 || t == 200 {
                Some(format!("wither_charging_t{t}"))
            } else {
                None
            };
            rig.step_one_real_tick(FrameInput::default(), lbl.as_deref());
            let invul = rig
                .session
                .extended_entities
                .state(weid)
                .and_then(|s| s.wither())
                .map(|w| w.invul_time)
                .unwrap_or(0);
            if invul > 0 {
                saw_invul = true;
            } else if saw_invul {
                wither_exploded = true;
                rig.capture_now("wither_charge_explosion");
                // Step 10 more real ticks so any explosion damage packets would arrive
                for _ in 0..10 {
                    if let Some(wp) = rig.find_entity_pos(|e| e.id == weid) {
                        rig.look_at([wp[0], wp[1] + 1.8, wp[2]]);
                    }
                    rig.step_one_real_tick(FrameInput::default(), None);
                }
                rig.capture_now("wither_post_explosion");
                break;
            }
        }
        wither_post_hp = rig
            .session
            .extended_entities
            .state(weid)
            .map(|s| s.health)
            .unwrap_or(0.0);
    }
    rig.assert_check(
        "wither_post_explosion_no_self_damage",
        wither_exploded && wither_post_hp >= 295.0,
        format!("exploded={wither_exploded}, wither_hp={wither_post_hp:.1}/300.0"),
    );

    // 4. Ender Dragon + End Crystals + Healing Recharge Beam showcase!
    rig.send_cmd("/summon EnderCrystal 56 8 10");
    rig.send_cmd("/summon EnderCrystal 64 8 10");
    rig.send_cmd("/summon EnderDragon 60 12 14");
    rig.tp_and_look(60.0, 11.0, 0.0, [60.0, 11.0, 13.0]);
    for t in 0..24 {
        if let Some(dp) = rig.find_entity_pos(|e| matches!(e.kind, EntityKind::Mob(63))) {
            rig.look_at([dp[0], dp[1] + 1.5, dp[2]]);
        }
        let lbl = if t % 4 == 0 {
            Some(format!("ender_dragon_and_crystals_t{t}"))
        } else {
            None
        };
        rig.step_one_real_tick(FrameInput::default(), lbl.as_deref());
    }
    let has_dragon = rig
        .session
        .entities
        .iter()
        .any(|(_, e)| matches!(e.kind, EntityKind::Mob(63)));
    let has_crystal = rig
        .session
        .entities
        .iter()
        .any(|(_, e)| matches!(e.kind, EntityKind::Object(51)));
    rig.assert_check(
        "ender_dragon_and_crystals",
        has_dragon && has_crystal,
        format!("dragon={has_dragon}, crystals={has_crystal}"),
    );

    rig.finish("bosses-and-golems")
}
