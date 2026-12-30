//! Suite D: Wave 4 Showcase Mechanics — Lightning Conversions (Pig->PigZombie, Creeper->Charged,
//! Villager->Witch), Horse Taming + Sneak+Right-Click Horse GUI + Saddle & Diamond Armor + Ride/Jump,
//! Minecart Mob Auto-Seating + Survival Hit Wobble (`shaking_power > 0` without 1-hit break),
//! Fishing Rod Entity Hooking + Bow Stuck Arrows (`DW 9`), and Custom Patterned Banner (`425`
//! `BlockEntityTag`) + Trapped Chest (`146`) Redstone Wire (`55`) Activation!

use crate::session::WindowKind;
use std::path::Path;

use valkyria_core::BlockPos;
use valkyria_entities::living_state::HorseArmor;
use valkyria_entities::EntityKind;
use valkyria_protocol::ClientPacket;
use valkyria_render::FrameInput;
use valkyria_ui::extra_containers_ui::{horse_origin, horse_slot_pos};
use valkyria_world::tile_entity_store::TileEntityData;

use super::{QaRig, QaScenarioReport};

/// Showcase & verify all Wave 4 gameplay & rendering features end-to-end.
pub fn run_wave4_showcase(jar_path: &Path, out_dir: &Path) -> Result<QaScenarioReport, String> {
    // Start in Creative mode for Stage 1 (so Creeper/Witch/Lightning never aggro or damage QaHero),
    // then switch to Survival mode for Stages 2..5!
    let mut rig = QaRig::start_integrated(jar_path, out_dir, true, 1, 40404)?;
    rig.send_cmd("/time set 6000");
    rig.send_cmd("/weather clear");

    let mut rmb = FrameInput::default();
    rmb.right_click_pressed = true;

    // 1. LIGHTNING CONVERSIONS (Pig -> PigZombie 57, Creeper -> Charged, Villager -> Witch 66)
    rig.send_cmd("/summon Pig -0.8 4 6");
    rig.send_cmd("/summon Creeper 0.0 4 6");
    rig.send_cmd("/summon Villager 0.8 4 6");
    rig.tp_and_look(0.0, 4.0, 0.5, [0.0, 5.2, 6.0]);
    rig.capture_now("wave4_lightning_before");

    // Strike right at the live Creeper centroid so all 3 mobs are well inside vanilla's 3-block radius,
    // and send the chat command directly (without skipping 3 ticks) so we capture the live bolt flash!
    let strike = rig
        .find_entity_pos(|e| matches!(e.kind, EntityKind::Mob(50)) && e.x.abs() < 6.0)
        .unwrap_or([0.0, 4.0, 6.0]);
    let _ = rig.session.client.send(ClientPacket::ChatMessage(format!(
        "/summon LightningBolt {:.2} {:.2} {:.2}",
        strike[0], strike[1], strike[2]
    )));
    let mut saw_lightning = false;
    for t in 0..5 {
        let lbl = format!("wave4_lightning_strike_t{t}");
        rig.step_one_real_tick(FrameInput::default(), Some(&lbl));
        if rig
            .session
            .entities
            .iter()
            .any(|(_, e)| matches!(e.kind, EntityKind::Lightning))
        {
            saw_lightning = true;
        }
    }
    rig.wait_ticks(4);
    rig.capture_now("wave4_lightning_converted_trio");

    let has_charged_creeper = rig.session.entities.iter().any(|(&id, e)| {
        matches!(e.kind, EntityKind::Mob(50))
            && !e.is_dead
            && rig
                .session
                .extended_entities
                .state(id)
                .and_then(|s| s.creeper())
                .is_some_and(|c| c.powered)
    });
    let has_pigzombie = rig
        .session
        .entities
        .iter()
        .any(|(_, e)| matches!(e.kind, EntityKind::Mob(57)) && !e.is_dead);
    let has_witch = rig
        .session
        .entities
        .iter()
        .any(|(_, e)| matches!(e.kind, EntityKind::Mob(66)) && !e.is_dead);
    rig.assert_check(
        "wave4_lightning_conversions",
        has_charged_creeper && has_pigzombie && has_witch,
        format!(
            "saw_lightning={saw_lightning}, charged_creeper={has_charged_creeper}, pigzombie={has_pigzombie}, witch={has_witch}"
        ),
    );

    // 2. HORSE TAME + SNEAK+RIGHT-CLICK HORSE GUI + SADDLE & DIAMOND ARMOR + RIDE & JUMP
    rig.send_cmd("/gamemode 0 QaHero");
    rig.session.capabilities.is_flying = false;
    rig.send_cmd("/clear QaHero");
    // The local server's EntityHorse can randomly be a donkey or a foal.
    // Its command NBT uses CatType for the shared mob variant. Only an
    // adult regular horse can exercise the armor slot and mounted jump.
    rig.send_cmd("/summon EntityHorse 25 4 6 {Age:0,CatType:0}");
    rig.send_cmd("/give QaHero minecraft:golden_apple 12"); // +10 temper per Golden Apple in vanilla 1.8.9 -> 10x guarantees 100 temper!
    rig.send_cmd("/give QaHero minecraft:saddle 1");
    rig.send_cmd("/give QaHero minecraft:diamond_horse_armor 1");
    rig.tp_and_look(25.0, 4.0, 4.0, [25.0, 4.9, 6.0]);

    // Feed 10 Golden Apples to raise temper to 100 (Hay Bale gives 0 temper in vanilla 1.8.9)
    rig.select_hotbar(0);
    for _ in 0..10 {
        let _ = rig.approach_and_aim((0.7, 2.3), 0.9, |e| {
            matches!(e.kind, EntityKind::Mob(100)) && e.x > 15.0
        });
        rig.step_one_tick(rmb.clone(), None);
        rig.wait_ticks(3);
    }

    // Mount with empty hand (hotbar slot 3) until tamed!
    rig.select_hotbar(3);
    let is_horse_tamed = |rig: &QaRig| {
        rig.session.entities.iter().any(|(&id, e)| {
            matches!(e.kind, EntityKind::Mob(100))
                && e.x > 15.0
                && !e.is_dead
                && rig
                    .session
                    .extended_entities
                    .state(id)
                    .and_then(|s| s.horse())
                    .is_some_and(|h| h.is_tamed())
        })
    };
    for attempt in 0..3 {
        if is_horse_tamed(&rig) {
            break;
        }
        if !rig.session.riding.is_riding() {
            let _ = rig.approach_and_aim((0.7, 2.3), 0.9, |e| {
                matches!(e.kind, EntityKind::Mob(100)) && e.x > 15.0
            });
            rig.step_one_tick(
                rmb.clone(),
                if attempt == 0 {
                    Some("wave4_horse_mount_to_tame")
                } else {
                    None
                },
            );
            rig.wait_ticks(4);
        }
        for _ in 0..60 {
            if is_horse_tamed(&rig) || !rig.session.riding.is_riding() {
                break;
            }
            rig.step_one_real_tick(FrameInput::default(), None);
        }
    }
    let horse_tamed = is_horse_tamed(&rig);
    rig.capture_now("wave4_horse_tamed");

    // Dismount so we can open the Horse GUI via Sneak + Right-Click!
    if rig.session.riding.is_riding() {
        let mut dismount = FrameInput::default();
        dismount.sneak = true;
        rig.step_one_tick(dismount, None);
        rig.wait_ticks(5);
    }

    // Sneak + Right-Click Horse -> open Horse Inventory GUI (`WindowKind::Horse`)
    rig.select_hotbar(3); // Empty hand
    let _ = rig.approach_and_aim((0.7, 2.3), 0.9, |e| {
        matches!(e.kind, EntityKind::Mob(100)) && e.x > 15.0
    });
    // Hold sneak for 2 real ticks first so the server receives C0B StartSneaking before C02 UseEntity!
    let mut crouch = FrameInput::default();
    crouch.sneak = true;
    rig.step_one_real_tick(crouch.clone(), None);
    rig.step_one_real_tick(crouch, None);
    if let Some(hp) = rig.find_entity_pos(|e| matches!(e.kind, EntityKind::Mob(100)) && e.x > 15.0) {
        rig.look_at([hp[0], hp[1] + 0.9, hp[2]]);
    }
    let mut sneak_rmb = FrameInput::default();
    sneak_rmb.sneak = true;
    sneak_rmb.right_click_pressed = true;
    rig.step_one_real_tick(sneak_rmb, None);
    rig.wait_ticks(6);
    let horse_gui_open = matches!(rig.session.window_kind(), Some(WindowKind::Horse));
    rig.capture_now("wave4_horse_gui_open");

    if horse_gui_open {
        let res = rig.resolution();
        let (gui_left, gui_top) = horse_origin(res);
        let has_chest = rig.session.horse_state.has_chest;
        let (saddle_slot, armor_slot) = rig
            .session
            .open_container()
            .map(|cont| {
                let saddle = (2..cont.slots.len())
                    .find(|&i| cont.slots[i].as_ref().is_some_and(|st| st.item_id == 329));
                let armor = (2..cont.slots.len())
                    .find(|&i| cont.slots[i].as_ref().is_some_and(|st| st.item_id == 419));
                (saddle, armor)
            })
            .unwrap_or((None, None));
        if let (Some(ss), Some((dst_x, dst_y))) = (saddle_slot, horse_slot_pos(has_chest, 0))
            && let Some((sx, sy)) = horse_slot_pos(has_chest, ss)
        {
            rig.click_gui_at(
                (gui_left + sx + 8) as f32,
                (gui_top + sy + 8) as f32,
                false,
                false,
            );
            rig.wait_ticks(2);
            rig.click_gui_at(
                (gui_left + dst_x + 8) as f32,
                (gui_top + dst_y + 8) as f32,
                false,
                false,
            );
            rig.wait_ticks(4);
        }
        if let (Some(aslot), Some((dst_x, dst_y))) = (armor_slot, horse_slot_pos(has_chest, 1))
            && let Some((ax, ay)) = horse_slot_pos(has_chest, aslot)
        {
            rig.click_gui_at(
                (gui_left + ax + 8) as f32,
                (gui_top + ay + 8) as f32,
                false,
                false,
            );
            rig.wait_ticks(2);
            rig.click_gui_at(
                (gui_left + dst_x + 8) as f32,
                (gui_top + dst_y + 8) as f32,
                false,
                false,
            );
            rig.wait_ticks(5);
        }
        rig.capture_now("wave4_horse_gui_equipped");
        let mut esc = FrameInput::default();
        esc.escape_pressed = true;
        rig.step_one_tick(esc, None);
        rig.wait_ticks(5);
    }

    let horse_equipped = rig.session.entities.iter().any(|(&id, e)| {
        matches!(e.kind, EntityKind::Mob(100))
            && e.x > 15.0
            && !e.is_dead
            && rig
                .session
                .extended_entities
                .state(id)
                .and_then(|s| s.horse())
                .is_some_and(|h| h.is_saddled() && h.armor == HorseArmor::Diamond)
    });

    // Mount the saddled + diamond-armored Horse in F5 and charge the Horse Jump Bar!
    rig.select_hotbar(3); // Empty hand
    let _ = rig.approach_and_aim((0.7, 2.3), 0.9, |e| {
        matches!(e.kind, EntityKind::Mob(100)) && e.x > 15.0
    });
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(5);
    let mounted_horse = rig.session.riding.is_riding();
    rig.set_f5(1);
    rig.capture_now("wave4_horse_mounted_diamond_f5");
    let mut charge_jump = FrameInput::default();
    charge_jump.jump = true;
    let mut max_jump_bar = 0.0f32;
    for t in 0..10 {
        let lbl = if t == 7 {
            Some("wave4_horse_jump_bar_charged")
        } else {
            None
        };
        rig.step_one_real_tick(charge_jump.clone(), lbl);
        max_jump_bar = max_jump_bar.max(rig.session.riding.horse_jump_bar_progress());
    }
    let mut ride_fwd = FrameInput::default();
    ride_fwd.forward = true;
    rig.step_one_real_tick(ride_fwd.clone(), Some("wave4_horse_jump_launch_f5"));
    for t in 0..8 {
        let lbl = if t == 3 {
            Some("wave4_horse_jump_airborne_f5")
        } else {
            None
        };
        rig.step_one_real_tick(ride_fwd.clone(), lbl);
    }
    if rig.session.riding.is_riding() {
        let mut dismount = FrameInput::default();
        dismount.sneak = true;
        rig.step_one_tick(dismount, None);
        rig.wait_ticks(4);
    }
    rig.set_f5(0);

    rig.assert_check(
        "wave4_horse_tame_gui_armor_jump",
        horse_tamed && horse_gui_open && horse_equipped && mounted_horse && max_jump_bar > 0.3,
        format!(
            "tamed={horse_tamed}, gui_open={horse_gui_open}, saddled_diamond={horse_equipped}, mounted={mounted_horse}, max_jump_bar={max_jump_bar:.2}"
        ),
    );

    // 3. MINECART MOB AUTO-SEATING + SURVIVAL HIT WOBBLE (`shaking_power > 0`)
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/setblock 50 4 6 minecraft:stone"); // West launch backstop bumper
    for rx in 51..=58 {
        rig.send_cmd(&format!("/setblock {rx} 4 6 minecraft:golden_rail 9"));
    }
    rig.send_cmd("/setblock 59 4 6 minecraft:stone"); // East bounce backstop bumper
    rig.send_cmd("/setblock 52 4 7 minecraft:redstone_torch 5");
    rig.send_cmd("/setblock 56 4 7 minecraft:redstone_torch 5");
    rig.tp_and_look(54.5, 4.0, 2.2, [54.5, 4.5, 6.5]);
    rig.send_cmd("/summon Pig 54.5 4.1 6.5");
    rig.send_cmd("/summon MinecartRideable 51.5 4.1 6.5");

    let mut pig_seated = false;
    let mut seated_pig_id: Option<i32> = None;
    for t in 0..35 {
        let lbl = if t == 2 || t == 12 {
            Some(format!("wave4_minecart_track_t{t}"))
        } else {
            None
        };
        rig.step_one_real_tick(FrameInput::default(), lbl.as_deref());
        let found_seated = rig
            .session
            .entities
            .iter()
            .find(|&(&id, e)| {
                matches!(e.kind, EntityKind::Mob(90))
                    && e.x > 48.0
                    && e.x < 62.0
                    && !e.is_dead
                    && rig.session.extended_entities.riding().is_riding(id)
            })
            .map(|(&pid, _)| pid);
        if let Some(pid) = found_seated {
            pig_seated = true;
            seated_pig_id = Some(pid);
            if let Some(pp) = rig.find_entity_pos(|e| e.id == pid) {
                rig.look_at([pp[0], pp[1] + 0.5, pp[2]]);
            }
            rig.capture_now("wave4_minecart_pig_auto_seated");
            break;
        }
    }

    // Punch an empty Minecart in Survival -> verify hit wobble (`shaking_power > 0`) without 1-hit breaking!
    rig.send_cmd("/setblock 64 4 6 minecraft:rail 0");
    rig.send_cmd("/summon MinecartRideable 64.5 4.1 6.5");
    rig.wait_ticks(5);
    let empty_cart_id = rig
        .session
        .entities
        .iter()
        .find(|(_, e)| matches!(e.kind, EntityKind::Object(10)) && e.x > 62.0 && !e.is_dead)
        .map(|(&id, _)| id);
    let empty_cart_pos = empty_cart_id
        .and_then(|id| rig.find_entity_pos(|e| e.id == id))
        .unwrap_or([64.5, 4.1, 6.5]);
    rig.tp_and_look(
        empty_cart_pos[0],
        4.0,
        empty_cart_pos[2] - 2.0,
        [empty_cart_pos[0], empty_cart_pos[1] + 0.35, empty_cart_pos[2]],
    );
    rig.select_hotbar(0); // Empty hand in Survival
    let mut punch = FrameInput::default();
    punch.left_click_pressed = true;
    rig.step_one_real_tick(punch, Some("wave4_minecart_punch_wobble_t0"));
    let mut max_shaking_power = 0i32;
    if let Some(cid) = empty_cart_id
        && let Some(sp) = rig
            .session
            .extended_entities
            .state(cid)
            .and_then(|s| s.minecart())
            .map(|m| m.shaking_power)
    {
        max_shaking_power = max_shaking_power.max(sp);
    }
    for t in 0..4 {
        let lbl = if t == 0 {
            Some("wave4_minecart_punch_wobble_t1")
        } else {
            None
        };
        rig.step_one_real_tick(FrameInput::default(), lbl);
        if let Some(cid) = empty_cart_id
            && let Some(sp) = rig
                .session
                .extended_entities
                .state(cid)
                .and_then(|s| s.minecart())
                .map(|m| m.shaking_power)
        {
            max_shaking_power = max_shaking_power.max(sp);
        }
    }
    let cart_survived_punch = empty_cart_id
        .is_some_and(|cid| rig.session.entities.get(cid).is_some_and(|e| !e.is_dead));
    rig.assert_check(
        "wave4_minecart_mob_autoseat_and_wobble",
        pig_seated && cart_survived_punch && max_shaking_power > 0,
        format!(
            "pig_seated={pig_seated} (pig_id={seated_pig_id:?}), cart_survived={cart_survived_punch}, max_shaking_power={max_shaking_power}"
        ),
    );

    // 4. FISHING ROD HOOKING A PIG & BOW STUCK ARROWS (`DW 9`)
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/give QaHero minecraft:fishing_rod 1");
    rig.send_cmd("/summon Pig 85 4 9");
    rig.tp_and_look(85.0, 4.0, 5.0, [85.0, 4.55, 9.0]);
    rig.select_hotbar(0);
    let hook_pig_id = rig
        .session
        .entities
        .iter()
        .find(|(_, e)| matches!(e.kind, EntityKind::Mob(90)) && e.x > 80.0 && !e.is_dead)
        .map(|(&id, _)| id);
    let mut saw_bobber = false;
    let mut pig_pulled = false;
    let mut pull_detail = String::from("pig not found");
    if let Some(pid) = hook_pig_id {
        for attempt in 0..2 {
            if pig_pulled {
                break;
            }
            if let Some(pp) = rig.find_entity_pos(|e| e.id == pid) {
                rig.tp_and_look(pp[0], 4.0, pp[2] - 4.0, [pp[0], pp[1] + 0.55, pp[2]]);
            }
            if let Some(pp) = rig.find_entity_pos(|e| e.id == pid) {
                rig.look_at([pp[0], pp[1] + 0.55, pp[2]]);
            }
            rig.step_one_real_tick(
                rmb.clone(),
                if attempt == 0 {
                    Some("wave4_fishing_cast_at_pig")
                } else {
                    None
                },
            );
            for t in 0..8 {
                if rig
                    .session
                    .entities
                    .iter()
                    .any(|(_, e)| matches!(e.kind, EntityKind::Object(90)))
                {
                    saw_bobber = true;
                }
                let lbl = if attempt == 0 && t == 4 {
                    Some("wave4_fishing_bobber_hooked_pig")
                } else {
                    None
                };
                rig.step_one_real_tick(FrameInput::default(), lbl);
            }
            let dist_before = rig
                .find_entity_pos(|e| e.id == pid)
                .map(|pp| {
                    ((pp[0] - rig.session.physics.pos_x).powi(2)
                        + (pp[2] - rig.session.physics.pos_z).powi(2))
                    .sqrt()
                })
                .unwrap_or(0.0);
            rig.step_one_real_tick(
                rmb.clone(),
                if attempt == 0 {
                    Some("wave4_fishing_reel_pull")
                } else {
                    None
                },
            );
            let mut min_dist_after = dist_before;
            for t in 0..12 {
                let lbl = if attempt == 0 && t == 4 {
                    Some("wave4_fishing_pig_pulled")
                } else {
                    None
                };
                rig.step_one_real_tick(FrameInput::default(), lbl);
                if let Some(pp) = rig.find_entity_pos(|e| e.id == pid) {
                    let d = ((pp[0] - rig.session.physics.pos_x).powi(2)
                        + (pp[2] - rig.session.physics.pos_z).powi(2))
                    .sqrt();
                    min_dist_after = min_dist_after.min(d);
                }
            }
            let delta = dist_before - min_dist_after;
            pull_detail = format!(
                "attempt={}, saw_bobber={saw_bobber}, dist {dist_before:.2} -> {min_dist_after:.2} (pulled {delta:.2} blocks)",
                attempt + 1
            );
            if delta > 0.35 {
                pig_pulled = true;
            }
        }
    }
    rig.assert_check(
        "wave4_fishing_rod_hooks_and_pulls_pig",
        saw_bobber && pig_pulled,
        pull_detail,
    );

    // Shoot shaded Zombie 2× with medium-draw Bow -> assert `stuck_arrow_count >= 1` (`DW 9`) & capture!
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/give QaHero minecraft:bow 1");
    rig.send_cmd("/give QaHero minecraft:arrow 32");
    rig.send_cmd("/fill 103 7 6 107 7 12 minecraft:stone"); // Shade canopy so Zombie never burns
    rig.send_cmd("/summon Zombie 105 4 11");
    rig.tp_and_look(105.0, 4.0, 4.0, [105.0, 5.35, 11.0]);
    rig.select_hotbar(0); // Bow
    let zombie_id = rig
        .session
        .entities
        .iter()
        .find(|(_, e)| matches!(e.kind, EntityKind::Mob(54)) && e.x > 100.0 && !e.is_dead)
        .map(|(&id, _)| id);
    for shot in 0..2 {
        if let Some(zid) = zombie_id
            && let Some(zp) = rig.find_entity_pos(|e| e.id == zid)
        {
            if (zp[2] - rig.session.physics.pos_z).abs() < 3.5 {
                rig.tp_and_look(zp[0], 4.0, zp[2] - 6.0, [zp[0], zp[1] + 1.35, zp[2]]);
            } else {
                rig.look_at([zp[0], zp[1] + 1.35, zp[2]]);
            }
        }
        let mut draw = FrameInput::default();
        draw.right_click_pressed = true;
        draw.right_mouse_down = true;
        rig.step_one_real_tick(draw, None);
        let mut hold = FrameInput::default();
        hold.right_mouse_down = true;
        for _ in 0..10 {
            if let Some(zid) = zombie_id
                && let Some(zp) = rig.find_entity_pos(|e| e.id == zid)
            {
                rig.look_at([zp[0], zp[1] + 1.35, zp[2]]);
            }
            rig.step_one_real_tick(hold.clone(), None);
        }
        if let Some(zid) = zombie_id
            && let Some(zp) = rig.find_entity_pos(|e| e.id == zid)
        {
            rig.look_at([zp[0], zp[1] + 1.35, zp[2]]);
        }
        let mut release = FrameInput::default();
        release.right_click_released = true;
        let shot_lbl = format!("wave4_bow_stuck_shot_{shot}");
        rig.step_one_real_tick(release, Some(&shot_lbl));
        for _ in 0..14 {
            rig.step_one_real_tick(FrameInput::default(), None);
        }
    }
    let (stuck_arrows, zombie_hp) = zombie_id
        .and_then(|zid| rig.session.extended_entities.state(zid))
        .map(|s| (s.stuck_arrow_count, s.health))
        .unwrap_or((0, 0.0));
    if let Some(zid) = zombie_id
        && let Some(zp) = rig.find_entity_pos(|e| e.id == zid)
    {
        rig.tp_and_look(zp[0], 4.0, zp[2] - 2.6, [zp[0], zp[1] + 1.15, zp[2]]);
    }
    rig.capture_now("wave4_zombie_stuck_arrows_closeup");
    rig.assert_check(
        "wave4_bow_stuck_arrows_dw9",
        stuck_arrows >= 1,
        format!("zombie stuck_arrow_count={stuck_arrows} (expected >= 1), hp={zombie_hp:.1}"),
    );

    // 5. BANNER CUSTOM PATTERNS (`425` `BlockEntityTag`) + TRAPPED CHEST (`146`) REDSTONE (`55`)
    rig.send_cmd("/clear QaHero");
    // Deliver custom patterned Banner via C10 CreativeInventoryAction (avoids Protocol 47's 100-char C01 chat limit!)
    rig.send_cmd("/gamemode 1 QaHero");
    let mut banner_be = valkyria_nbt::NbtCompound::new();
    banner_be.set_int("Base", 4);
    let mut pat_bo = valkyria_nbt::NbtCompound::new();
    pat_bo.set_string("Pattern", "bo");
    pat_bo.set_int("Color", 11);
    let mut pat_cre = valkyria_nbt::NbtCompound::new();
    pat_cre.set_string("Pattern", "cre");
    pat_cre.set_int("Color", 15);
    banner_be.set_list(
        "Patterns",
        vec![
            valkyria_nbt::NbtTag::Compound(pat_bo),
            valkyria_nbt::NbtTag::Compound(pat_cre),
        ],
    );
    let mut banner_nbt = valkyria_nbt::NbtCompound::new();
    banner_nbt.set_compound("BlockEntityTag", banner_be);
    let banner_stack = valkyria_nbt::ItemStack::with_nbt(425, 1, 4, banner_nbt);
    let _ = rig
        .session
        .client
        .send(ClientPacket::CreativeInventoryAction {
            slot: 36,
            item: Some(banner_stack),
        });
    rig.wait_ticks(4);
    rig.send_cmd("/gamemode 0 QaHero");
    rig.session.capabilities.is_flying = false;
    rig.send_cmd("/setblock 132 4 6 minecraft:trapped_chest 2");
    rig.send_cmd("/setblock 133 4 6 minecraft:redstone_wire");
    rig.send_cmd("/setblock 134 4 6 minecraft:redstone_lamp");
    rig.select_hotbar(0);
    rig.tp_and_look(130.5, 4.0, 4.2, [130.5, 3.95, 6.5]);
    rig.capture_now("wave4_banner_held_custom_pattern");
    // Place Standing Banner (176) onto top of ground block (130, 3, 6) -> lands at (130, 4, 6)!
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(6);
    let banner_pos = BlockPos::new(130, 4, 6);
    let banner_bid = valkyria_world::blocks::block_id(rig.world.get_block(130, 4, 6));
    let banner_patterns = match rig.session.tile_entities.get(banner_pos) {
        Some(TileEntityData::Banner {
            base_color,
            patterns,
        }) => (*base_color, patterns.len()),
        _ => (255, 0),
    };
    rig.tp_and_look(132.0, 4.0, 3.2, [132.0, 4.7, 6.5]);
    rig.capture_now("wave4_banner_placed_and_trapped_chest_closed");

    // Open Trapped Chest at (132, 4, 6) -> assert adjacent Redstone Wire (133, 4, 6) powers on!
    rig.tp_and_look(132.5, 4.0, 4.2, [132.5, 4.45, 6.5]);
    let wire_before_power = rig.world.get_block(133, 4, 6) & 0x0F;
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(6);
    let trapped_chest_open = rig.session.any_screen_open();
    let wire_open_st = rig.world.get_block(133, 4, 6);
    let wire_open_bid = valkyria_world::blocks::block_id(wire_open_st);
    let wire_open_power = wire_open_st & 0x0F;
    rig.capture_now("wave4_trapped_chest_open_redstone_lit");
    if trapped_chest_open {
        let mut esc = FrameInput::default();
        esc.escape_pressed = true;
        rig.step_one_tick(esc, None);
        rig.wait_ticks(6);
    }
    let wire_closed_power = rig.world.get_block(133, 4, 6) & 0x0F;
    rig.capture_now("wave4_trapped_chest_closed_redstone_off");
    rig.assert_check(
        "wave4_banner_patterns_and_trapped_chest_redstone",
        banner_bid == 176
            && banner_patterns.0 == 4
            && banner_patterns.1 >= 2
            && trapped_chest_open
            && wire_open_bid == 55
            && wire_open_power > 0
            && wire_closed_power == 0,
        format!(
            "banner_bid={banner_bid}, banner_base={}, patterns={}, trapped_open={trapped_chest_open}, wire_power: {wire_before_power} -> {wire_open_power} -> {wire_closed_power}",
            banner_patterns.0, banner_patterns.1
        ),
    );

    // =========================================================================
    // 6. WAVE 4B: ITEM FRAME (`389`) + ROTATE + COMPARATOR (`149`/`150`),
    //    PAINTING (`321`, `S10`), AND LIVE MAP (`395 -> 358`, `S34` HELD + FRAMED)
    // =========================================================================
    rig.send_cmd("/clear QaHero");
    rig.send_cmd("/fill 150 4 6 158 7 6 minecraft:stone");
    // Comparator at (151, 4, 7) facing North (meta=2 -> reads stone wall (151,4,6) + ItemFrame at (151,4,5), outputs South to (151,4,8))
    rig.send_cmd("/setblock 151 4 7 minecraft:unpowered_comparator 2");
    rig.send_cmd("/setblock 151 4 8 minecraft:redstone_wire");
    rig.send_cmd("/give QaHero minecraft:item_frame 2"); // hotbar 0
    rig.send_cmd("/give QaHero minecraft:diamond_sword 1"); // hotbar 1
    rig.send_cmd("/give QaHero minecraft:painting 1"); // hotbar 2
    rig.send_cmd("/give QaHero minecraft:map 1"); // hotbar 3 (Empty Map 395)

    // Place Item Frame onto -Z (North) face of stone block (151, 4, 6) -> hangs at (151, 4, 5)!
    rig.select_hotbar(0);
    rig.tp_and_look(151.5, 4.0, 3.8, [151.5, 4.5, 6.02]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(6);
    let frame1_id = rig
        .session
        .entities
        .iter()
        .find(|(_, e)| {
            matches!(e.kind, EntityKind::Object(71)) && (e.x - 151.5).abs() < 1.2 && !e.is_dead
        })
        .map(|(&id, _)| id);

    // Insert Diamond Sword into Item Frame, then rotate it twice (rotation 0 -> 2 -> comparator wire power 1 -> 3)!
    // Use real 50ms server ticks so the Comparator's 2-tick scheduled delay settles cleanly!
    rig.select_hotbar(1);
    rig.tp_and_look(151.5, 4.0, 4.0, [151.5, 4.5, 5.95]);
    rig.step_one_real_tick(rmb.clone(), None);
    for _ in 0..5 {
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    let wire_after_insert = rig.world.get_block(151, 4, 8) & 0x0F;
    rig.step_one_real_tick(rmb.clone(), None);
    for _ in 0..3 {
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    rig.step_one_real_tick(rmb.clone(), None);
    for _ in 0..5 {
        rig.step_one_real_tick(FrameInput::default(), None);
    }
    let wire_after_rotate = rig.world.get_block(151, 4, 8) & 0x0F;
    let frame1_item_id = frame1_id
        .and_then(|fid| rig.session.extended_entities.item_frame_item(fid))
        .map(|st| st.item_id)
        .unwrap_or(0);
    let frame1_rot = frame1_id
        .map(|fid| rig.session.extended_entities.item_frame_rotation(fid))
        .unwrap_or(0);
    rig.capture_now("wave4_item_frame_rotated_comparator");

    // Place Painting (`321`, `S10`) onto -Z (North) face of stone wall at (156, 5, 6)!
    rig.select_hotbar(2);
    rig.tp_and_look(156.5, 4.0, 3.2, [156.5, 5.5, 6.02]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(6);
    let painting_title = rig.session.entities.iter().find_map(|(_, e)| {
        if let EntityKind::Painting { ref title, .. } = e.kind
            && e.x > 148.0
            && !e.is_dead
        {
            Some(title.clone())
        } else {
            None
        }
    });
    rig.capture_now("wave4_painting_placed");

    // Activate Empty Map (`395` -> Filled Map `358`), verify `S34` live terrain + cursor, then mount in 2nd Item Frame!
    rig.select_hotbar(3);
    rig.tp_and_look(153.5, 4.0, 3.2, [153.5, 5.5, 6.02]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(12);
    let filled_map_slot = (36..45).find(|&s| {
        rig.session
            .inventory
            .slots
            .get(s)
            .and_then(|o| o.as_ref())
            .is_some_and(|st| st.item_id == 358)
    });
    let filled_map_id = filled_map_slot
        .and_then(|s| rig.session.inventory.slots.get(s).and_then(|o| o.as_ref()))
        .map(|st| i32::from(st.damage));
    if let Some(slot) = filled_map_slot {
        rig.select_hotbar((slot - 36) as u8);
        rig.wait_ticks(10);
    }
    let map_nonzero_pixels = filled_map_id
        .and_then(|mid| rig.session.client_maps.get(&mid))
        .map(|ms| ms.colors.iter().filter(|&&c| c != 0).count())
        .unwrap_or(0);
    rig.capture_now("wave4_live_map_held");

    // Place 2nd Item Frame at (153, 5, 5) and mount the live Filled Map inside it!
    rig.select_hotbar(0);
    rig.tp_and_look(153.5, 4.0, 3.6, [153.5, 5.5, 6.02]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(5);
    if let Some(slot) = filled_map_slot {
        rig.select_hotbar((slot - 36) as u8);
        rig.tp_and_look(153.5, 4.0, 3.9, [153.5, 5.5, 5.95]);
        rig.step_one_tick(rmb, None);
        rig.wait_ticks(14);
    }
    let framed_map_ok = rig.session.entities.iter().any(|(&eid, e)| {
        matches!(e.kind, EntityKind::Object(71))
            && (e.x - 153.5).abs() < 1.2
            && rig
                .session
                .extended_entities
                .item_frame_item(eid)
                .is_some_and(|st| st.item_id == 358)
    });
    rig.tp_and_look(154.0, 4.0, 1.8, [154.0, 5.2, 6.0]);
    rig.capture_now("wave4_gallery_frame_map_painting");

    rig.assert_check(
        "wave4b_item_frame_painting_and_live_map",
        frame1_id.is_some()
            && frame1_item_id == 276
            && frame1_rot == 2
            && wire_after_insert == 1
            && wire_after_rotate == 3
            && painting_title.is_some()
            && map_nonzero_pixels > 100
            && framed_map_ok,
        format!(
            "frame1={frame1_id:?} (item={frame1_item_id}, rot={frame1_rot}, wire={wire_after_insert}->{wire_after_rotate}), painting={painting_title:?}, map={filled_map_id:?} (pixels={map_nonzero_pixels}, framed={framed_map_ok})"
        ),
    );

    rig.finish("wave4-showcase")
}
