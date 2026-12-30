//! Run `--qa-studio persistence-reload` to compare a world across a cold restart.
//! Check the following 1.8.9 save files.
//! - Anvil `.mca` chunks (`region/r.0.0.mca`), `level.dat`, `world_state.dat`,
//!   `playerdata/<uuid>.dat` (+ `ActiveEffects` & `EnderItems`), `data/map_<id>.dat` +
//!   `idcounts.dat`, and `stats/<uuid>.json`.
//!
//! Capture eight views, stop the server, then start a new server and client
//! using the same save directory. Repeat the views in the same order so each
//! filmstrip column lines up across the before and after rows.

use crate::session::WindowKind;
use std::fs;
use std::path::{Path, PathBuf};

use valkyria_core::BlockPos;
use valkyria_entities::living_state::HorseArmor;
use valkyria_entities::EntityKind;
use valkyria_nbt::{ItemStack, NbtCompound, NbtTag};
use valkyria_protocol::ClientPacket;
use valkyria_render::FrameInput;
use valkyria_ui::extra_containers_ui::{
    horse_origin, horse_slot_pos,
};
use valkyria_world::tile_entity_store::TileEntityData;

use super::{QaRig, QaScenarioReport};

/// Build custom Blue (`4`) + White Border (`bo`) + White Creeper (`cre`) Banner `ItemStack`.
fn make_blue_creeper_banner() -> ItemStack {
    let mut be = NbtCompound::new();
    be.set_int("Base", 4); // Blue base
    let mut pat_bo = NbtCompound::new();
    pat_bo.set_string("Pattern", "bo");
    pat_bo.set_int("Color", 15); // White border
    let mut pat_cre = NbtCompound::new();
    pat_cre.set_string("Pattern", "cre");
    pat_cre.set_int("Color", 15); // White Creeper charge
    be.set_list(
        "Patterns",
        vec![NbtTag::Compound(pat_bo), NbtTag::Compound(pat_cre)],
    );
    let mut nbt = NbtCompound::new();
    nbt.set_compound("BlockEntityTag", be);
    ItemStack::with_nbt(425, 1, 4, nbt)
}

/// Snapshot of observed world & player state returned by the mirrored 8-view capture pass
/// so Before Restart and After Restart are verified identically!
#[derive(Debug, Default)]
struct PersistenceSnapshot {
    sign_line0: Option<String>,
    banner_base: u8,
    banner_patterns: usize,
    chest_has_diamond_sword: bool,
    brewing_has_bottle: bool,
    brewing_has_ingredient: bool,
    brewing_time: u16,
    frame_has_map: bool,
    map_pixels_nonzero: usize,
    painting_title: Option<String>,
    leash_knot_exists: bool,
    sheep_leashed_to_knot: bool,
    horse_tamed_saddled_diamond: bool,
    villager_exists: bool,
    armor_stand_diamond_pieces: usize,
    has_speed_2: bool,
    has_night_vision: bool,
    ender_has_diamond_block: bool,
    ender_has_emerald: bool,
    ach_mine_wood: bool,
}

/// Capture the same eight views before and after the restart and collect state observations.
fn capture_mirrored_8_views(rig: &mut QaRig, phase: &str) -> PersistenceSnapshot {
    let mut snap = PersistenceSnapshot::default();
    let mut rmb = FrameInput::default();
    rmb.right_click_pressed = true;

    // View 0 (f000 / f008): Sign ("Persist OK") + Blue Creeper Banner + Chest + Brewing Stand plaza
    rig.tp_and_look(5.0, 4.6, 2.2, [5.0, 4.5, 6.5]);
    rig.wait_ticks(3);
    rig.capture_now(&format!("{phase}_0_sign_banner_chest_plaza"));
    snap.sign_line0 = match rig.session.tile_entities.get(BlockPos::new(2, 4, 6)) {
        Some(TileEntityData::Sign { lines }) => Some(lines[0].clone()),
        _ => None,
    };
    if let Some(TileEntityData::Banner {
        base_color,
        patterns,
    }) = rig.session.tile_entities.get(BlockPos::new(4, 4, 6))
    {
        snap.banner_base = *base_color;
        snap.banner_patterns = patterns.len();
    }

    // View 1 (f001 / f009): Chest GUI open showing Enchanted Diamond Sword inside!
    rig.tp_and_look(6.5, 4.0, 4.0, [6.5, 4.45, 6.5]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(6);
    snap.chest_has_diamond_sword = rig
        .session
        .open_container()
        .is_some_and(|c| {
            c.slots
                .iter()
                .take(27)
                .flatten()
                .any(|st| st.item_id == 276)
        });
    rig.capture_now(&format!("{phase}_1_chest_diamond_sword_gui"));
    rig.close_screen(4);

    // View 2 (f002 / f010): Brewing Stand GUI open mid-brew (Water Bottles + Nether Wart, brew_time > 0)!
    rig.tp_and_look(8.5, 4.0, 4.0, [8.5, 4.25, 6.5]);
    rig.step_one_tick(rmb.clone(), None);
    rig.wait_ticks(6);
    if let Some(cont) = rig.session.open_container() {
        snap.brewing_has_bottle = (0..3).any(|i| {
            cont.slots
                .get(i)
                .and_then(Option::as_ref)
                .is_some_and(|st| st.item_id == 373)
        });
        snap.brewing_has_ingredient = cont
            .slots
            .get(3)
            .and_then(Option::as_ref)
            .is_some_and(|st| matches!(st.item_id, 372 | 377));
    }
    snap.brewing_time = rig.session.brewing_state.brew_time;
    rig.capture_now(&format!("{phase}_2_brewing_stand_midbrew_gui"));
    rig.close_screen(4);

    // View 3 (f003 / f011): Item Frame with Live Map (`358`) + Painting (`S10`) on Stone Wall
    rig.tp_and_look(12.5, 4.2, 2.8, [12.5, 5.4, 6.8]);
    rig.wait_ticks(6);
    rig.capture_now(&format!("{phase}_3_item_frame_map_and_painting"));
    let framed_map_id = rig.session.entities.iter().find_map(|(&fid, e)| {
        if matches!(e.kind, EntityKind::Object(71)) && (e.x - 11.5).abs() < 2.0 && !e.is_dead {
            rig.session
                .extended_entities
                .item_frame_item(fid)
                .filter(|st| st.item_id == 358)
                .map(|st| i32::from(st.damage))
        } else {
            None
        }
    });
    snap.frame_has_map = framed_map_id.is_some();
    snap.map_pixels_nonzero = framed_map_id
        .and_then(|mid| rig.session.client_maps.get(&mid))
        .map(|ms| ms.colors.iter().filter(|&&c| c != 0).count())
        .unwrap_or(0);
    snap.painting_title = rig.session.entities.iter().find_map(|(_, e)| {
        if let EntityKind::Painting { ref title, .. } = e.kind
            && e.x > 10.0
            && e.x < 17.0
            && !e.is_dead
        {
            Some(title.clone())
        } else {
            None
        }
    });

    // View 4 (f004 / f012): LeashKnot on Oak Fence holding a Sheep
    rig.tp_and_look(17.5, 4.6, 1.8, [17.5, 4.5, 5.8]);
    rig.wait_ticks(4);
    rig.capture_now(&format!("{phase}_4_leash_knot_fence_sheep"));
    let knot_id = rig
        .session
        .entities
        .iter()
        .find(|(_, e)| {
            matches!(e.kind, EntityKind::Object(77)) && (e.x - 17.5).abs() < 2.0 && !e.is_dead
        })
        .map(|(&id, _)| id);
    snap.leash_knot_exists = knot_id.is_some();
    snap.sheep_leashed_to_knot = knot_id.is_some_and(|kid| {
        rig.session.entities.iter().any(|(&sid, e)| {
            matches!(e.kind, EntityKind::Mob(91))
                && !e.is_dead
                && rig.session.leashed_entities.get(&sid).copied() == Some(kid)
        })
    });

    // View 5 (f005 / f013): Armored & Saddled Horse + Villager in tidy open-front corral
    rig.tp_and_look(21.5, 5.2, 2.0, [21.5, 4.9, 6.5]);
    rig.wait_ticks(4);
    rig.capture_now(&format!("{phase}_5_armored_horse_and_villager"));
    snap.horse_tamed_saddled_diamond = rig.session.entities.iter().any(|(&id, e)| {
        matches!(e.kind, EntityKind::Mob(100))
            && !e.is_dead
            && rig
                .session
                .extended_entities
                .state(id)
                .and_then(|s| s.horse())
                .is_some_and(|h| h.is_tamed() && h.is_saddled() && h.armor == HorseArmor::Diamond)
    });
    snap.villager_exists = rig
        .session
        .entities
        .iter()
        .any(|(_, e)| matches!(e.kind, EntityKind::Mob(120)) && !e.is_dead);

    // View 6 (f006 / f014): ArmorStand wearing full Diamond Armor
    rig.tp_and_look(25.5, 4.4, 3.4, [25.5, 4.9, 6.5]);
    rig.wait_ticks(4);
    rig.capture_now(&format!("{phase}_6_armorstand_diamond_armor"));
    snap.armor_stand_diamond_pieces = rig
        .session
        .entities
        .iter()
        .filter(|(_, e)| {
            matches!(e.kind, EntityKind::Object(78)) && (e.x - 25.5).abs() < 2.0 && !e.is_dead
        })
        .map(|(&id, _)| {
            rig.session
                .extended_entities
                .equipment(id)
                .map(|eq| {
                    eq.slots
                        .iter()
                        .flatten()
                        .filter(|st| matches!(st.item_id, 310..=313))
                        .count()
                })
                .unwrap_or(0)
        })
        .max()
        .unwrap_or(0);

    // View 7 (f007 / f015): Ender Chest GUI open (`EnderItems`) + Active Effects (Speed II + Night Vision)
    rig.tp_and_look(28.5, 4.0, 4.0, [28.5, 4.45, 6.5]);
    rig.step_one_tick(rmb, None);
    rig.wait_ticks(6);
    if let Some(cont) = rig.session.open_container() {
        snap.ender_has_diamond_block = cont
            .slots
            .iter()
            .take(27)
            .flatten()
            .any(|st| st.item_id == 57);
        snap.ender_has_emerald = cont
            .slots
            .iter()
            .take(27)
            .flatten()
            .any(|st| st.item_id == 388);
    }
    snap.has_speed_2 = rig
        .session
        .potions
        .get(1)
        .is_some_and(|eff| eff.amplifier >= 1 && eff.duration_ticks > 0);
    snap.has_night_vision = rig.session.potions.has_effect(16);
    snap.ach_mine_wood = rig.session.stats_store.has_achievement_unlocked("mineWood");
    rig.capture_now(&format!("{phase}_7_ender_chest_and_potions_gui"));
    rig.close_screen(4);

    snap
}

/// Run the full Save -> Cold Shutdown -> Restart -> Reconnect persistence suite (`--qa-studio persistence-reload`).
pub fn run_persistence_reload(jar_path: &Path, out_dir: &Path) -> Result<QaScenarioReport, String> {
    let save_dir: PathBuf = std::env::temp_dir().join("valkyria_qa_persistence_reload");
    let _ = fs::remove_dir_all(&save_dir);
    fs::create_dir_all(&save_dir)
        .map_err(|e| format!("create temp save dir {}: {e}", save_dir.display()))?;

    // PHASE 1: START SERVER #1, BUILD RICH WORLD, CAPTURE `frame_0000..frame_0007`
    let mut rig1 = QaRig::start_integrated_with_save_dir(
        jar_path,
        out_dir,
        save_dir.clone(),
        true,
        1,
        90909,
    )?;
    rig1.send_cmd("/time set 6000");
    rig1.send_cmd("/weather clear");
    rig1.send_cmd("/gamerule doDaylightCycle false");

    let mut rmb = FrameInput::default();
    rmb.right_click_pressed = true;

    // 1. Place Standing Sign at (2, 4, 6) & write "Persist OK" via real Sign Editor -> C12
    rig1.send_cmd("/clear QaHero");
    rig1.send_cmd("/gamemode 0 QaHero");
    rig1.session.capabilities.is_flying = false;
    rig1.send_cmd("/give QaHero minecraft:sign 1");
    rig1.wait_ticks(4);
    rig1.select_hotbar(0);
    rig1.tp_and_look(2.5, 4.0, 3.8, [2.5, 3.98, 6.5]);
    rig1.step_one_real_tick(rmb.clone(), None);
    rig1.wait_ticks(5);
    if rig1.session.sign_editor.is_some() {
        let mut l0 = FrameInput::default();
        l0.typed_chars = "Persist OK".chars().collect();
        rig1.step_one_tick(l0, None);
        let mut nl = FrameInput::default();
        nl.enter_pressed = true;
        rig1.step_one_tick(nl, None);
        let mut l1 = FrameInput::default();
        l1.typed_chars = "Anvil + NBT".chars().collect();
        rig1.step_one_tick(l1, None);
        let res = rig1.resolution();
        let done_x = (res.scaled_width as i32 / 2) as f32;
        let done_y = (res.scaled_height as i32 / 4 + 130) as f32;
        rig1.click_gui_at(done_x, done_y, false, false);
        rig1.wait_ticks(6);
    }

    // 2. Place Custom Blue + White Creeper Banner (`425` `BlockEntityTag`) at (4, 4, 6)
    rig1.send_cmd("/clear QaHero");
    rig1.send_cmd("/gamemode 1 QaHero");
    let _ = rig1
        .session
        .client
        .send(ClientPacket::CreativeInventoryAction {
            slot: 36,
            item: Some(make_blue_creeper_banner()),
        });
    rig1.wait_ticks(4);
    rig1.send_cmd("/gamemode 0 QaHero");
    rig1.session.capabilities.is_flying = false;
    rig1.select_hotbar(0);
    rig1.tp_and_look(4.5, 4.0, 4.0, [4.5, 3.98, 6.5]);
    rig1.step_one_tick(rmb.clone(), None);
    rig1.wait_ticks(6);

    // 3. Place Chest at (6, 4, 6) and load Enchanted Diamond Sword + Blaze Powder via GUI clicks!
    rig1.send_cmd("/clear QaHero");
    rig1.send_cmd("/setblock 6 4 6 minecraft:chest 2");
    rig1.send_cmd("/give QaHero minecraft:diamond_sword 1 0 {ench:[{id:16,lvl:5}]}");
    rig1.send_cmd("/give QaHero minecraft:blaze_powder 4");
    rig1.wait_ticks(4);
    rig1.tp_and_look(6.5, 4.0, 4.0, [6.5, 4.45, 6.5]);
    rig1.step_one_tick(rmb.clone(), None);
    rig1.wait_ticks(5);
    let _ = rig1.move_to_chest_slot(276, 13); // Center slot of chest!
    let _ = rig1.move_to_chest_slot(377, 14); // Blaze Powder beside it
    rig1.close_screen(4);

    // 4. Stone Wall at X=10..15, Y=4..7, Z=7 with Item Frame + Live Map (11,5,6) and Painting (14,5,6)
    rig1.send_cmd("/clear QaHero");
    rig1.send_cmd("/fill 10 4 7 15 7 7 minecraft:stone");
    rig1.send_cmd("/give QaHero minecraft:item_frame 1"); // slot 0
    rig1.send_cmd("/give QaHero minecraft:painting 1");   // slot 1
    rig1.send_cmd("/give QaHero minecraft:map 1");        // slot 2 (Empty Map 395)
    rig1.wait_ticks(4);

    // Activate Empty Map -> Filled Map (358:0) and let S34 terrain pixels render
    rig1.select_hotbar(2);
    rig1.tp_and_look(12.5, 4.0, 3.5, [12.5, 5.5, 7.02]);
    rig1.step_one_tick(rmb.clone(), None);
    rig1.wait_ticks(12);
    let filled_map_slot = (36..45).find(|&s| {
        rig1.session
            .inventory
            .slots
            .get(s)
            .and_then(|o| o.as_ref())
            .is_some_and(|st| st.item_id == 358)
    });
    if let Some(mslot) = filled_map_slot {
        rig1.select_hotbar((mslot - 36) as u8);
        rig1.wait_ticks(10);
    }
    // Place Item Frame at (11, 5, 6) onto North face of (11, 5, 7) and insert Live Map!
    rig1.select_hotbar(0);
    rig1.tp_and_look(11.5, 4.0, 4.4, [11.5, 5.5, 7.02]);
    rig1.step_one_tick(rmb.clone(), None);
    rig1.wait_ticks(5);
    if let Some(mslot) = filled_map_slot {
        rig1.select_hotbar((mslot - 36) as u8);
        rig1.tp_and_look(11.5, 4.0, 4.6, [11.5, 5.5, 6.95]);
        rig1.step_one_real_tick(rmb.clone(), None);
        rig1.wait_ticks(8);
    }
    // Place Painting onto North face of (14, 5, 7) -> hangs at (14, 5, 6)!
    rig1.select_hotbar(1);
    rig1.tp_and_look(14.5, 4.0, 4.0, [14.5, 5.5, 7.02]);
    rig1.step_one_tick(rmb.clone(), None);
    rig1.wait_ticks(6);

    // 5. LeashKnot on Oak Fence (17, 4, 6) holding a Sheep!
    rig1.send_cmd("/clear QaHero");
    rig1.send_cmd("/setblock 17 4 6 minecraft:fence");
    rig1.send_cmd("/give QaHero minecraft:lead 2");
    rig1.send_cmd("/summon Sheep 16.0 4.0 4.6");
    rig1.wait_ticks(5);
    rig1.select_hotbar(0);
    let sheep_id = rig1
        .session
        .entities
        .iter()
        .find(|(_, e)| matches!(e.kind, EntityKind::Mob(91)) && (e.x - 16.0).abs() < 4.0 && !e.is_dead)
        .map(|(&id, _)| id);
    if let Some(sid) = sheep_id {
        for _ in 0..3 {
            if rig1.session.leashed_entities.contains_key(&sid) {
                break;
            }
            let _ = rig1.approach_and_aim((0.6, 2.4), 0.7, |e| e.id == sid);
            rig1.step_one_real_tick(rmb.clone(), None);
            rig1.wait_ticks(5);
        }
    }
    // Stand cleanly on the +Z side of the Fence (17, 4, 6) with unobstructed raycast to the fence post!
    rig1.tp_and_look(17.5, 4.0, 7.8, [17.5, 4.5, 6.5]);
    rig1.step_one_real_tick(rmb.clone(), None);
    rig1.wait_ticks(6);

    // 6. Armored & Saddled Horse (20.5, 4, 6.5) + Villager (22.5, 4, 6.5) in neat low-fence pen!
    rig1.send_cmd("/clear QaHero");
    // Build back & side fence rails first so front stays wide open while taming & equipping Horse!
    rig1.send_cmd("/fill 19 4 5 19 4 8 minecraft:fence");
    rig1.send_cmd("/fill 23 4 5 23 4 8 minecraft:fence");
    rig1.send_cmd("/fill 19 4 8 23 4 8 minecraft:fence");
    // The local server's EntityHorse also covers donkeys and foals.
    // Pin the adult armor-bearing variant before testing save and reload.
    rig1.send_cmd("/summon EntityHorse 20.5 4.0 6.5 {Age:0,CatType:0}");
    rig1.send_cmd("/summon Villager 22.2 4.0 6.8");
    rig1.send_cmd("/give QaHero minecraft:golden_apple 12");
    rig1.send_cmd("/give QaHero minecraft:saddle 1");
    rig1.send_cmd("/give QaHero minecraft:diamond_horse_armor 1");
    rig1.wait_ticks(5);

    // Tame Horse with Golden Apples (10x -> 100 temper -> guaranteed tame on mount!)
    rig1.select_hotbar(0);
    for _ in 0..10 {
        let _ = rig1.approach_and_aim((0.6, 2.4), 0.9, |e| {
            matches!(e.kind, EntityKind::Mob(100))
        });
        rig1.step_one_tick(rmb.clone(), None);
        rig1.wait_ticks(2);
    }
    rig1.select_hotbar(3); // Empty hand
    let is_horse_tamed = |rig: &QaRig| {
        rig.session.entities.iter().any(|(&id, e)| {
            matches!(e.kind, EntityKind::Mob(100))
                && !e.is_dead
                && rig
                    .session
                    .extended_entities
                    .state(id)
                    .and_then(|s| s.horse())
                    .is_some_and(|h| h.is_tamed())
        })
    };
    for _ in 0..3 {
        if is_horse_tamed(&rig1) {
            break;
        }
        if !rig1.session.riding.is_riding() {
            let _ = rig1.approach_and_aim((0.6, 2.4), 0.9, |e| {
                matches!(e.kind, EntityKind::Mob(100))
            });
            rig1.step_one_tick(rmb.clone(), None);
            rig1.wait_ticks(4);
        }
        for _ in 0..60 {
            if is_horse_tamed(&rig1) || !rig1.session.riding.is_riding() {
                break;
            }
            rig1.step_one_real_tick(FrameInput::default(), None);
        }
    }
    if rig1.session.riding.is_riding() {
        let mut dismount = FrameInput::default();
        dismount.sneak = true;
        rig1.step_one_tick(dismount, None);
        rig1.wait_ticks(4);
    }
    // Open Horse GUI via Sneak+Right-Click and equip Saddle (329) + Diamond Horse Armor (419)!
    rig1.select_hotbar(3);
    let _ = rig1.approach_and_aim((0.6, 2.4), 0.9, |e| matches!(e.kind, EntityKind::Mob(100)));
    let mut crouch = FrameInput::default();
    crouch.sneak = true;
    rig1.step_one_real_tick(crouch.clone(), None);
    rig1.step_one_real_tick(crouch, None);
    if let Some(hp) = rig1.find_entity_pos(|e| matches!(e.kind, EntityKind::Mob(100))) {
        rig1.look_at([hp[0], hp[1] + 0.9, hp[2]]);
    }
    let mut sneak_rmb = FrameInput::default();
    sneak_rmb.sneak = true;
    sneak_rmb.right_click_pressed = true;
    rig1.step_one_real_tick(sneak_rmb, None);
    rig1.wait_ticks(6);
    if matches!(rig1.session.window_kind(), Some(WindowKind::Horse)) {
        let res = rig1.resolution();
        let (gui_left, gui_top) = horse_origin(res);
        let has_chest = rig1.session.horse_state.has_chest;
        let (saddle_slot, armor_slot) = rig1
            .session
            .open_container()
            .map(|cont| {
                let s = (2..cont.slots.len())
                    .find(|&i| cont.slots[i].as_ref().is_some_and(|st| st.item_id == 329));
                let a = (2..cont.slots.len())
                    .find(|&i| cont.slots[i].as_ref().is_some_and(|st| st.item_id == 419));
                (s, a)
            })
            .unwrap_or((None, None));
        if let (Some(ss), Some((dx, dy))) = (saddle_slot, horse_slot_pos(has_chest, 0))
            && let Some((sx, sy)) = horse_slot_pos(has_chest, ss)
        {
            rig1.click_gui_at((gui_left + sx + 8) as f32, (gui_top + sy + 8) as f32, false, false);
            rig1.wait_ticks(2);
            rig1.click_gui_at((gui_left + dx + 8) as f32, (gui_top + dy + 8) as f32, false, false);
            rig1.wait_ticks(4);
        }
        if let (Some(aslot), Some((dx, dy))) = (armor_slot, horse_slot_pos(has_chest, 1))
            && let Some((ax, ay)) = horse_slot_pos(has_chest, aslot)
        {
            rig1.click_gui_at((gui_left + ax + 8) as f32, (gui_top + ay + 8) as f32, false, false);
            rig1.wait_ticks(2);
            rig1.click_gui_at((gui_left + dx + 8) as f32, (gui_top + dy + 8) as f32, false, false);
            rig1.wait_ticks(5);
        }
        rig1.close_screen(4);
    }
    // Keep Horse & Villager tidily inside the corral & close front fence rail!
    rig1.send_cmd("/tp @e[type=EntityHorse,r=12] 20.5 4.0 6.5");
    rig1.send_cmd("/tp @e[type=Villager,r=12] 22.1 4.0 6.8");
    rig1.send_cmd("/fill 20 4 5 22 4 5 minecraft:fence");
    rig1.send_cmd("/clear QaHero");
    rig1.send_cmd("/give QaHero minecraft:armor_stand 1");
    rig1.wait_ticks(4);
    rig1.select_hotbar(0);
    rig1.tp_and_look(25.5, 4.0, 3.8, [25.5, 3.98, 6.5]);
    rig1.step_one_real_tick(rmb.clone(), None);
    rig1.wait_ticks(5);

    // Dispenser at (25, 4, 7) facing North (meta=2 -> front = (25, 4, 6)) equips all 4 Diamond Armor pieces!
    rig1.send_cmd("/setblock 25 4 7 minecraft:dispenser 2");
    rig1.send_cmd("/setblock 26 4 7 minecraft:lever 5");
    rig1.send_cmd("/clear QaHero");
    rig1.send_cmd("/give QaHero minecraft:diamond_helmet 1");
    rig1.send_cmd("/give QaHero minecraft:diamond_chestplate 1");
    rig1.send_cmd("/give QaHero minecraft:diamond_leggings 1");
    rig1.send_cmd("/give QaHero minecraft:diamond_boots 1");
    rig1.wait_ticks(4);
    for armor_id in [310i16, 311, 312, 313] {
        rig1.tp_and_look(25.5, 4.0, 9.2, [25.5, 4.5, 7.5]);
        rig1.step_one_tick(rmb.clone(), None);
        rig1.wait_ticks(4);
        let _ = rig1.load_dispenser(armor_id);
        rig1.close_screen(4);
        // Pulse Lever ON then OFF
        rig1.tp_and_look(26.5, 4.0, 9.2, [26.5, 4.2, 7.5]);
        rig1.step_one_real_tick(rmb.clone(), None);
        for _ in 0..7 {
            rig1.step_one_real_tick(FrameInput::default(), None);
        }
        rig1.step_one_real_tick(rmb.clone(), None);
        for _ in 0..4 {
            rig1.step_one_real_tick(FrameInput::default(), None);
        }
    }
    // Remove temporary Dispenser + Lever so ArmorStand stands cleanly in the open!
    rig1.send_cmd("/setblock 25 4 7 minecraft:air");
    rig1.send_cmd("/setblock 26 4 7 minecraft:air");

    // 8. Ender Chest at (28, 4, 6) with Diamond Block + Emerald + Player ActiveEffects + Achievement!
    rig1.send_cmd("/clear QaHero");
    rig1.send_cmd("/setblock 28 4 6 minecraft:ender_chest 2");
    rig1.send_cmd("/give QaHero minecraft:diamond_block 16");
    rig1.send_cmd("/give QaHero minecraft:emerald 32");
    rig1.send_cmd("/effect QaHero 1 600 1");   // Speed II (600s -> plenty of duration across restart!)
    rig1.send_cmd("/effect QaHero 16 600 0");  // Night Vision (600s)
    rig1.send_cmd("/achievement give openInventory QaHero");
    rig1.send_cmd("/achievement give mineWood QaHero");
    rig1.wait_ticks(5);

    rig1.tp_and_look(28.5, 4.0, 4.0, [28.5, 4.45, 6.5]);
    rig1.step_one_tick(rmb.clone(), None);
    rig1.wait_ticks(5);
    let _ = rig1.move_to_chest_slot(57, 12);
    let _ = rig1.move_to_chest_slot(388, 14);
    rig1.close_screen(4);

    // 9. Start Brewing Stand at (8, 4, 6) RIGHT BEFORE capturing so `brew_time` stays cleanly mid-brew (~250..390 ticks)
    //    both before AND after cold restart!
    rig1.send_cmd("/clear QaHero");
    rig1.send_cmd("/setblock 8 4 6 minecraft:brewing_stand");
    rig1.send_cmd("/give QaHero minecraft:potion 1 0"); // Water Bottle 1
    rig1.send_cmd("/give QaHero minecraft:potion 1 0"); // Water Bottle 2
    rig1.send_cmd("/give QaHero minecraft:potion 1 0"); // Water Bottle 3
    rig1.send_cmd("/give QaHero minecraft:nether_wart 4");
    rig1.wait_ticks(4);
    rig1.tp_and_look(8.5, 4.0, 4.0, [8.5, 4.25, 6.5]);
    rig1.step_one_tick(rmb, None);
    rig1.wait_ticks(5);
    let _ = rig1.move_to_brewing_slot(373, 0);
    let _ = rig1.move_to_brewing_slot(373, 1);
    let _ = rig1.move_to_brewing_slot(373, 2);
    let _ = rig1.move_to_brewing_slot(372, 3);
    for _ in 0..6 {
        rig1.step_one_real_tick(FrameInput::default(), None);
    }
    rig1.close_screen(4);

    // Record frames 0–7 before restarting.
    let before = capture_mirrored_8_views(&mut rig1, "before");
    rig1.assert_check(
        "persist_before_world_setup_complete",
        before.sign_line0.as_deref() == Some("Persist OK")
            && before.banner_base == 4
            && before.banner_patterns >= 2
            && before.chest_has_diamond_sword
            && before.brewing_has_bottle
            && before.brewing_has_ingredient
            && before.brewing_time > 0
            && before.frame_has_map
            && before.map_pixels_nonzero > 100
            && before.painting_title.is_some()
            && before.leash_knot_exists
            && before.sheep_leashed_to_knot
            && before.horse_tamed_saddled_diamond
            && before.villager_exists
            && before.armor_stand_diamond_pieces == 4
            && before.has_speed_2
            && before.has_night_vision
            && before.ender_has_diamond_block
            && before.ender_has_emerald
            && before.ach_mine_wood,
        format!("{before:?}"),
    );

    // PHASE 2: EXPLICIT WORLD SAVE + CLEAN CLIENT DISCONNECT + COLD SERVER SHUTDOWN
    rig1.save_world_now();
    for _ in 0..10 {
        rig1.step_one_real_tick(FrameInput::default(), None);
    }
    // Completely drop QaRig #1 AND shut down IntegratedServer #1 (flushing all files to disk!)
    let carry = rig1.shutdown_and_carry();

    // Verify all vanilla 1.8.9 persistence files exist on disk before restarting Server #2!
    let has_level_dat = save_dir.join("level.dat").is_file();
    let has_world_state = save_dir.join("world_state.dat").is_file();
    let has_region_mca = save_dir.join("region").join("r.0.0.mca").is_file();
    let has_map_dat = save_dir.join("data").join("map_0.dat").is_file();
    let has_playerdata = fs::read_dir(save_dir.join("playerdata"))
        .ok()
        .is_some_and(|mut it| it.any(|e| e.ok().is_some_and(|f| f.path().extension().is_some_and(|x| x == "dat"))));
    let has_stats_json = fs::read_dir(save_dir.join("stats"))
        .ok()
        .is_some_and(|mut it| it.any(|e| e.ok().is_some_and(|f| f.path().extension().is_some_and(|x| x == "json"))));

    // PHASE 3: BRAND-NEW `IntegratedServer` #2 + BRAND-NEW `QaRig` #2 ON SAME `save_dir`
    let mut rig2 = QaRig::start_integrated_with_save_dir(
        jar_path,
        out_dir,
        save_dir.clone(),
        true,
        0,
        90909,
    )?;
    rig2.adopt_carry(carry);
    rig2.assert_check(
        "persist_disk_files_flushed",
        has_level_dat
            && has_world_state
            && has_region_mca
            && has_map_dat
            && has_playerdata
            && has_stats_json,
        format!(
            "level.dat={has_level_dat}, world_state.dat={has_world_state}, r.0.0.mca={has_region_mca}, map_0.dat={has_map_dat}, playerdata={has_playerdata}, stats_json={has_stats_json}"
        ),
    );

    // Request restored stats/achievements via `C16 ClientStatus(1)` and allow chunks/entities/maps to settle!
    let _ = rig2.session.client.send(ClientPacket::ClientStatus(1));
    for _ in 0..12 {
        rig2.step_one_real_tick(FrameInput::default(), None);
    }

    // Record matching frames 8–15 after restarting.
    let after = capture_mirrored_8_views(&mut rig2, "after");

    rig2.assert_check(
        "persist_after_sign_banner_chest_brewing",
        after.sign_line0 == before.sign_line0
            && after.banner_base == 4
            && after.banner_patterns >= 2
            && after.chest_has_diamond_sword
            && after.brewing_has_bottle
            && after.brewing_has_ingredient
            && after.brewing_time > 0,
        format!(
            "sign={:?}, banner=({}, {}), chest_sword={}, brew=(bottle={}, ing={}, time={})",
            after.sign_line0,
            after.banner_base,
            after.banner_patterns,
            after.chest_has_diamond_sword,
            after.brewing_has_bottle,
            after.brewing_has_ingredient,
            after.brewing_time
        ),
    );

    rig2.assert_check(
        "persist_after_map_frame_painting_leash_entities",
        after.frame_has_map
            && after.map_pixels_nonzero > 100
            && after.painting_title == before.painting_title
            && after.leash_knot_exists
            && after.sheep_leashed_to_knot
            && after.horse_tamed_saddled_diamond
            && after.villager_exists
            && after.armor_stand_diamond_pieces == 4,
        format!(
            "frame_map={} (px={}), painting={:?} (was {:?}), knot={}, sheep_leashed={}, horse_diamond={}, villager={}, armorstand_pieces={}",
            after.frame_has_map,
            after.map_pixels_nonzero,
            after.painting_title,
            before.painting_title,
            after.leash_knot_exists,
            after.sheep_leashed_to_knot,
            after.horse_tamed_saddled_diamond,
            after.villager_exists,
            after.armor_stand_diamond_pieces
        ),
    );

    rig2.assert_check(
        "persist_after_player_effects_ender_and_stats",
        after.has_speed_2
            && after.has_night_vision
            && after.ender_has_diamond_block
            && after.ender_has_emerald
            && after.ach_mine_wood,
        format!(
            "speed2={}, night_vision={}, ender_diamond_block={}, ender_emerald={}, ach_mineWood={}",
            after.has_speed_2,
            after.has_night_vision,
            after.ender_has_diamond_block,
            after.ender_has_emerald,
            after.ach_mine_wood
        ),
    );

    let report = rig2.finish("persistence-reload")?;
    let _ = fs::remove_dir_all(&save_dir);
    Ok(report)
}
