use super::*;
use crate::box_mesh::{BOX_INDEX_COUNT, BOX_VERTEX_COUNT};

use crate::tests::mesh::mesh_bounds;

#[test]
fn distinct_mob_texture_mappings_for_pig_zombie_cave_spider_mooshroom_magma_cube_endermite() {
    assert_eq!(mob_extra_texture(MOB_ID_PIG_ZOMBIE), ExtraEntityTexture::PigZombie);
    assert_eq!(mob_extra_texture(MOB_ID_CAVE_SPIDER), ExtraEntityTexture::CaveSpider);
    assert_eq!(mob_extra_texture(MOB_ID_MOOSHROOM), ExtraEntityTexture::Mooshroom);
    assert_eq!(mob_extra_texture(MOB_ID_MAGMA_CUBE), ExtraEntityTexture::MagmaCube);
    assert_eq!(mob_extra_texture(MOB_ID_ENDERMITE), ExtraEntityTexture::Endermite);

    assert_eq!(
        ExtraEntityTexture::PigZombie.texture_path(),
        "assets/minecraft/textures/entity/zombie_pigman.png"
    );
    assert_eq!(
        ExtraEntityTexture::CaveSpider.texture_path(),
        "assets/minecraft/textures/entity/spider/cave_spider.png"
    );
    assert_eq!(
        ExtraEntityTexture::Mooshroom.texture_path(),
        "assets/minecraft/textures/entity/cow/mooshroom.png"
    );
    assert_eq!(
        ExtraEntityTexture::MagmaCube.texture_path(),
        "assets/minecraft/textures/entity/slime/magmacube.png"
    );
    assert_eq!(
        ExtraEntityTexture::Endermite.texture_path(),
        "assets/minecraft/textures/entity/endermite.png"
    );
}

#[test]
fn baby_mob_scaling_shrinks_body_while_keeping_feet_grounded() {
    let anim = PlayerAnimState::default();
    let adult = MobVariantVisual::default();
    let baby = MobVariantVisual {
        is_baby: true,
        ..Default::default()
    };

    for mob_id in [MOB_ID_ZOMBIE, MOB_ID_PIG, MOB_ID_COW, MOB_ID_SHEEP, MOB_ID_WOLF] {
        let mut av = Vec::new();
        let mut ai = Vec::new();
        let mut bv = Vec::new();
        let mut bi = Vec::new();
        build_mob_mesh_with_variant(mob_id, [0.0, 64.0, 0.0], &anim, &adult, &mut av, &mut ai);
        build_mob_mesh_with_variant(mob_id, [0.0, 64.0, 0.0], &anim, &baby, &mut bv, &mut bi);

        let (amin, amax) = mesh_bounds(&av);
        let (bmin, bmax) = mesh_bounds(&bv);
        let adult_h = amax.y - amin.y;
        let baby_h = bmax.y - bmin.y;
        assert!(
            baby_h < adult_h * 0.78,
            "mob {mob_id}: baby height {baby_h} should be notably shorter than adult {adult_h}"
        );
        assert!(
            (bmin.y - 64.0).abs() < 0.05,
            "mob {mob_id}: baby feet should stay grounded near 64.0, got {}",
            bmin.y
        );
    }
}

#[test]
fn slime_and_magma_cube_size_scaling_and_translucent_gel_layer() {
    let anim = PlayerAnimState::default();
    let small = MobVariantVisual {
        slime_size: 1,
        ..Default::default()
    };
    let big = MobVariantVisual {
        slime_size: 4,
        ..Default::default()
    };

    let mut sv = Vec::new();
    let mut si = Vec::new();
    let mut bv = Vec::new();
    let mut bi = Vec::new();
    let t_slime =
        build_mob_mesh_with_variant(MOB_ID_SLIME, [0.0, 64.0, 0.0], &anim, &small, &mut sv, &mut si);
    build_mob_mesh_with_variant(MOB_ID_SLIME, [0.0, 64.0, 0.0], &anim, &big, &mut bv, &mut bi);
    assert_eq!(t_slime, ExtraEntityTexture::Base(MobTextureKey::Slime));

    let (smin, smax) = mesh_bounds(&sv);
    let (bmin, bmax) = mesh_bounds(&bv);
    assert!(((bmax.y - bmin.y) / (smax.y - smin.y) - 4.0).abs() < 1e-4);
    // Outer gel cube renders separately via `build_slime_gel_mesh_with_variant` in translucent pass.
    let mut gv = Vec::new();
    let mut gi = Vec::new();
    build_slime_gel_mesh_with_variant([0.0, 64.0, 0.0], &anim, &small, &mut gv, &mut gi);
    assert_eq!(gv.len(), BOX_VERTEX_COUNT);
    assert!(gv.iter().all(|v| (v.color[3] - 1.0).abs() < 1e-6));

    // MagmaCube uses 1 core + 8 slices = 9 boxes and returns ExtraEntityTexture::MagmaCube.
    let mut mv = Vec::new();
    let mut mi = Vec::new();
    let t_magma = build_mob_mesh_with_variant(
        MOB_ID_MAGMA_CUBE,
        [0.0, 64.0, 0.0],
        &anim,
        &big,
        &mut mv,
        &mut mi,
    );
    assert_eq!(t_magma, ExtraEntityTexture::MagmaCube);
    assert_eq!(mv.len(), 9 * BOX_VERTEX_COUNT);
    assert_eq!(mi.len(), 9 * BOX_INDEX_COUNT);
}

#[test]
fn creeper_swell_charged_aura_sheep_wool_sheared_wolf_collar_and_death_tip() {
    let anim = PlayerAnimState::default();

    // Creeper swelling widens XZ and charged adds inflated +2px aura layer (12 boxes vs 6).
    let (s_xz, s_y) = creeper_swell_scales(0.9);
    assert!(s_xz > 1.2 && s_y > 1.0);

    let mut cv0 = Vec::new();
    let mut ci0 = Vec::new();
    let mut cv1 = Vec::new();
    let mut ci1 = Vec::new();
    build_mob_mesh_with_variant(
        MOB_ID_CREEPER,
        [0.0; 3],
        &anim,
        &MobVariantVisual::default(),
        &mut cv0,
        &mut ci0,
    );
    build_mob_mesh_with_variant(
        MOB_ID_CREEPER,
        [0.0; 3],
        &anim,
        &MobVariantVisual {
            creeper_swell: 0.95,
            creeper_charged: true,
            ..Default::default()
        },
        &mut cv1,
        &mut ci1,
    );
    // Base Creeper stays 6 boxes (never bakes charged aura onto creeper.png);
    // dedicated `build_creeper_armor_layer_mesh` emits 6 boxes with scrolling UVs on creeper_armor.png.
    assert_eq!(cv0.len(), 6 * BOX_VERTEX_COUNT);
    assert_eq!(cv1.len(), 6 * BOX_VERTEX_COUNT);
    let mut ca_v = Vec::new();
    let mut ca_i = Vec::new();
    let ca_tex = build_creeper_armor_layer_mesh(
        [0.0; 3],
        &PlayerAnimState { age_in_ticks: 25.0, ..anim },
        0.95,
        0.0,
        &mut ca_v,
        &mut ca_i,
    );
    assert_eq!(ca_tex, ExtraEntityTexture::CreeperArmor);
    assert_eq!(ca_v.len(), 6 * BOX_VERTEX_COUNT);

    // Base Sheep stays 6 boxes (never bakes wool onto sheep.png);
    // dedicated `build_sheep_wool_layer_mesh` emits 6 dyed wool boxes on sheep_fur.png.
    let red = sheep_dye_rgb(14);
    let mut sv_wool = Vec::new();
    let mut si_wool = Vec::new();
    let mut sv_sheared = Vec::new();
    let mut si_sheared = Vec::new();
    build_mob_mesh_with_variant(
        MOB_ID_SHEEP,
        [0.0; 3],
        &anim,
        &MobVariantVisual {
            sheep_wool_rgb: Some(red),
            sheep_sheared: false,
            ..Default::default()
        },
        &mut sv_wool,
        &mut si_wool,
    );
    build_mob_mesh_with_variant(
        MOB_ID_SHEEP,
        [0.0; 3],
        &anim,
        &MobVariantVisual {
            sheep_wool_rgb: Some(red),
            sheep_sheared: true,
            ..Default::default()
        },
        &mut sv_sheared,
        &mut si_sheared,
    );
    assert_eq!(sv_sheared.len(), 6 * BOX_VERTEX_COUNT);
    assert_eq!(sv_wool.len(), 6 * BOX_VERTEX_COUNT);
    let mut sw_v = Vec::new();
    let mut sw_i = Vec::new();
    let sw_tex = build_sheep_wool_layer_mesh_ex(
        [0.0; 3], &anim, red, false, 0.0, 0.0, &mut sw_v, &mut sw_i,
    );
    assert_eq!(sw_tex, ExtraEntityTexture::SheepFur);
    assert_eq!(sw_v.len(), 6 * BOX_VERTEX_COUNT);
    assert!(
        sw_v.iter()
            .all(|v| (v.color[0] - red[0]).abs() < 1e-6 && (v.color[1] - red[1]).abs() < 1e-6)
    );

    // Base Wolf stays 11 boxes (never bakes fake collar onto wolf.png);
    // dedicated `build_wolf_collar_layer_mesh` emits 1 dyed collar box on wolf_collar.png.
    let mut wv = Vec::new();
    let mut wi = Vec::new();
    build_mob_mesh_with_variant(
        MOB_ID_WOLF,
        [0.0; 3],
        &anim,
        &MobVariantVisual {
            wolf_collar_rgb: Some([0.2, 0.3, 0.9]),
            ..Default::default()
        },
        &mut wv,
        &mut wi,
    );
    assert_eq!(wv.len(), 11 * BOX_VERTEX_COUNT);
    let mut wc_v = Vec::new();
    let mut wc_i = Vec::new();
    let wc_tex = build_wolf_collar_layer_mesh_ex(
        [0.0; 3],
        &anim,
        [0.2, 0.3, 0.9],
        false,
        false,
        0.0,
        0.0,
        &mut wc_v,
        &mut wc_i,
    );
    assert_eq!(wc_tex, ExtraEntityTexture::WolfCollar);
    assert_eq!(wc_v.len(), BOX_VERTEX_COUNT);

    // Death 90° tip-over flattens standing zombie height into horizontal width.
    let mut dv = Vec::new();
    let mut di = Vec::new();
    build_mob_mesh_with_variant(
        MOB_ID_ZOMBIE,
        [0.0, 64.0, 0.0],
        &anim,
        &MobVariantVisual {
            death_time: 20.0,
            ..Default::default()
        },
        &mut dv,
        &mut di,
    );
    let (dmin, dmax) = mesh_bounds(&dv);
    assert!((dmax.x - dmin.x) > 1.8, "dead zombie should lie flat along X: {}", dmax.x - dmin.x);
}

#[test]
fn enderman_screaming_jaw_drop_carrying_arms_and_squid_orientation() {
    let anim = PlayerAnimState::default();

    // 1. Enderman screaming raises upper head 5/16 blocks above jaw, and carrying raises arms forward.
    let mut e_calm_v = Vec::new();
    let mut e_calm_i = Vec::new();
    build_enderman_mesh_with_state([0.0, 64.0, 0.0], &anim, false, false, &mut e_calm_v, &mut e_calm_i);

    let mut e_angry_v = Vec::new();
    let mut e_angry_i = Vec::new();
    build_enderman_mesh_with_state([0.0, 64.0, 0.0], &anim, true, true, &mut e_angry_v, &mut e_angry_i);

    let calm_head_max_y = e_calm_v[..BOX_VERTEX_COUNT]
        .iter()
        .map(|v| v.pos[1])
        .fold(f32::NEG_INFINITY, f32::max);
    let angry_head_max_y = e_angry_v[..BOX_VERTEX_COUNT]
        .iter()
        .map(|v| v.pos[1])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        ((angry_head_max_y - calm_head_max_y) - 5.0 * MODEL_SCALE).abs() < 1e-4,
        "Enderman screaming head lift should be 5/16: delta={}",
        angry_head_max_y - calm_head_max_y
    );

    // Arms (cuboids 3 and 4) visibly swing forward when carrying a block.
    let arm_diff: f32 = e_calm_v[3 * BOX_VERTEX_COUNT..5 * BOX_VERTEX_COUNT]
        .iter()
        .zip(&e_angry_v[3 * BOX_VERTEX_COUNT..5 * BOX_VERTEX_COUNT])
        .map(|(a, b)| (Vec3::from(a.pos) - Vec3::from(b.pos)).length())
        .sum();
    assert!(arm_diff > 5.0, "Enderman carrying arms should tilt forward: {arm_diff}");

    // 2. Squid rotates with pitch/roll around 0.5 Y centering.
    let mut sq0_v = Vec::new();
    let mut sq0_i = Vec::new();
    build_mob_mesh(MOB_ID_SQUID, [0.0, 64.0, 0.0], &anim, &mut sq0_v, &mut sq0_i);

    let pitched = PlayerAnimState {
        head_pitch_deg: 60.0,
        head_yaw_deg: 45.0,
        ..anim
    };
    let mut sq1_v = Vec::new();
    let mut sq1_i = Vec::new();
    build_mob_mesh(MOB_ID_SQUID, [0.0, 64.0, 0.0], &pitched, &mut sq1_v, &mut sq1_i);
    let sq_diff: f32 = sq0_v
        .iter()
        .zip(&sq1_v)
        .map(|(a, b)| (Vec3::from(a.pos) - Vec3::from(b.pos)).length())
        .sum();
    assert!(sq_diff > 10.0, "Squid pitch/roll should rotate body: {sq_diff}");
}

#[test]
fn magma_cube_all_slice_uvs_stay_strictly_within_0_to_1_on_64x32_sheet() {
    let anim = PlayerAnimState {
        limb_swing_amount: 0.5,
        age_in_ticks: 10.0,
        ..Default::default()
    };
    let mut verts = Vec::new();
    let mut idxs = Vec::new();
    build_mob_mesh_with_variant(
        MOB_ID_MAGMA_CUBE,
        [0.0, 64.0, 0.0],
        &anim,
        &MobVariantVisual {
            slime_size: 2,
            ..Default::default()
        },
        &mut verts,
        &mut idxs,
    );
    assert_eq!(verts.len(), 9 * BOX_VERTEX_COUNT);
    for (i, v) in verts.iter().enumerate() {
        assert!(
            (0.0..=1.0).contains(&v.uv[0]) && (0.0..=1.0).contains(&v.uv[1]),
            "MagmaCube vertex {i} UV out of [0, 1]: {:?}",
            v.uv
        );
    }
}

#[test]
fn biped_and_player_have_strict_outward_ccw_winding_and_exact_modelbiped_pivots() {
    // Verify exact ModelBiped.java pixel coordinates:
    // In Y-down model pixels (feet at y = 24), scaled by PLAYER_RENDER_SCALE (0.9375):
    // head pivot y=0 (24px above feet), body y=0..12 (12..24px), arms x=±5 y=2 (22px),
    // legs x=±1.9 y=12 (12px).
    let biped = ModelBiped::new_player();
    assert_eq!(biped.head.pivot, [0.0, 0.0, 0.0]);
    assert_eq!(biped.body.pivot, [0.0, 0.0, 0.0]);
    assert_eq!(biped.right_arm.pivot, [-5.0, 2.0, 0.0]);
    assert_eq!(biped.left_arm.pivot, [5.0, 2.0, 0.0]);
    assert_eq!(biped.right_leg.pivot, [-1.9, 12.0, 0.0]);
    assert_eq!(biped.left_leg.pivot, [1.9, 12.0, 0.0]);

    let anim = PlayerAnimState {
        limb_swing: 5.0,
        limb_swing_amount: 0.8,
        age_in_ticks: 24.0,
        head_yaw_deg: 25.0,
        head_pitch_deg: -18.0,
        body_yaw_deg: -15.0,
        swing_progress: 0.4,
        is_sneaking: false,
        held_item_right: 3,
        aimed_bow: false,
        hurt_flash: false,
    };

    // Check both 7-part ModelBiped (paper doll) and 12-part ModelPlayer (Steve & Alex).
    let mut biped_v = Vec::new();
    let mut biped_i = Vec::new();
    build_player_mesh([0.0, 0.0, 0.0], &anim, &mut biped_v, &mut biped_i);

    let mut player_steve_v = Vec::new();
    let mut player_steve_i = Vec::new();
    let p_anim: player::PlayerAnimState = anim.into();
    player::build_player_mesh([0.0, 0.0, 0.0], &p_anim, &mut player_steve_v, &mut player_steve_i);

    let mut player_alex_v = Vec::new();
    let mut player_alex_i = Vec::new();
    let alex_anim = player::PlayerAnimState {
        slim_arms: true,
        ..p_anim
    };
    player::build_player_mesh([0.0, 0.0, 0.0], &alex_anim, &mut player_alex_v, &mut player_alex_i);

    for (label, verts, idxs) in [
        ("ModelBiped", &biped_v, &biped_i),
        ("ModelPlayerSteve", &player_steve_v, &player_steve_i),
        ("ModelPlayerAlex", &player_alex_v, &player_alex_i),
    ] {
        for (box_idx, (box_verts, box_idxs)) in verts
            .chunks_exact(BOX_VERTEX_COUNT)
            .zip(idxs.chunks_exact(BOX_INDEX_COUNT))
            .enumerate()
        {
            let base_v = (box_idx * BOX_VERTEX_COUNT) as u32;
            let center = box_verts.iter().map(|v| Vec3::from(v.pos)).sum::<Vec3>()
                / (BOX_VERTEX_COUNT as f32);
            for tri in box_idxs.chunks_exact(3) {
                let v0 = &box_verts[(tri[0] - base_v) as usize];
                let v1 = &box_verts[(tri[1] - base_v) as usize];
                let v2 = &box_verts[(tri[2] - base_v) as usize];
                let p0 = Vec3::from(v0.pos);
                let p1 = Vec3::from(v1.pos);
                let p2 = Vec3::from(v2.pos);
                let ccw_n = (p1 - p0).cross(p2 - p0).normalize();
                let stored_n = Vec3::from(v0.normal);
                assert!(
                    ccw_n.dot(stored_n) > 0.999,
                    "{label} box {box_idx}: triangle CCW normal {ccw_n:?} disagrees with stored normal {stored_n:?}"
                );
                let tri_center = (p0 + p1 + p2) / 3.0;
                assert!(
                    ccw_n.dot(tri_center - center) > 0.0,
                    "{label} box {box_idx}: triangle is wound inside-out!"
                );
            }
        }
    }
}

#[test]
fn skeleton_bow_preserves_undead_arms_when_looking_around() {
    use crate::held_item_3d::{ThirdPersonHolder, third_person_right_hand_transform_full};
    for swing_progress in [0., 0.45, 0.9] {
        let bare = PlayerAnimState {
            head_yaw_deg: 55., head_pitch_deg: -30., age_in_ticks: 35.,
            swing_progress, ..Default::default()
        };
        let bow = PlayerAnimState { aimed_bow: true, held_item_right: 1, ..bare };
        let expected = build_posed_skeleton_model(&bare);
        let actual = build_posed_skeleton_model(&bow);
        for (a, b) in [(actual.right_arm, expected.right_arm), (actual.left_arm, expected.left_arm)] {
            assert_eq!([a.rotate_x, a.rotate_y, a.rotate_z], [b.rotate_x, b.rotate_y, b.rotate_z]);
        }
        for holder in [ThirdPersonHolder::Skeleton, ThirdPersonHolder::WitherSkeleton] {
            let hand = |anim| third_person_right_hand_transform_full(holder, [0.; 3], anim, false, false, false);
            assert_eq!(hand(&bare), hand(&bow));
        }
    }
}

#[test]
fn skeleton_double_sided_ribcage_body_and_squid_eight_animated_tentacles_above_ground() {
    // 1. Skeleton (`ModelSkeleton`): 7 boxes with double-sided `bipedBody` (8*36 indices),
    // exact 8x12x4 body spanning y in [0.75..1.5], and ribcage UV in [16..40]/64 x [16..32]/32.
    let idle = PlayerAnimState::default();
    let mut sk_v = Vec::new();
    let mut sk_i = Vec::new();
    build_mob_mesh_with_variant(
        MOB_ID_SKELETON,
        [0.0, 64.0, 0.0],
        &idle,
        &MobVariantVisual::default(),
        &mut sk_v,
        &mut sk_i,
    );
    assert_eq!(sk_v.len(), 7 * BOX_VERTEX_COUNT);
    assert_eq!(sk_i.len(), 8 * BOX_INDEX_COUNT, "body box must be double-sided");

    // Body is box index 1 (vertices 24..48), offset by `+0.0078125` (`-1.5078125F`).
    let body_verts = &sk_v[BOX_VERTEX_COUNT..2 * BOX_VERTEX_COUNT];
    let (bmin, bmax) = mesh_bounds(body_verts);
    assert!((bmin.y - 64.7578125).abs() < 1e-4, "body bottom={}", bmin.y);
    assert!((bmax.y - 65.5078125).abs() < 1e-4, "body top={}", bmax.y);
    assert!(((bmax.x - bmin.x) - 0.5).abs() < 1e-4);
    assert!(((bmax.z - bmin.z) - 0.25).abs() < 1e-4);
    for v in body_verts {
        assert!(
            (16.0 / 64.0 - 1e-5..=40.0 / 64.0 + 1e-5).contains(&v.uv[0]),
            "skeleton body U out of (16,16) 8x12x4 region: {}",
            v.uv[0]
        );
        assert!(
            (16.0 / 32.0 - 1e-5..=1.0 + 1e-5).contains(&v.uv[1]),
            "skeleton body V out of (16,16) 8x12x4 region: {}",
            v.uv[1]
        );
    }

    // 2. Squid (`ModelSquid`): 1 mantle + 8 radial tentacles = 9 boxes, all tentacles visible
    // above world_pos[1] and animated smoothly over age_in_ticks.
    let mut sq_t0_v = Vec::new();
    let mut sq_t0_i = Vec::new();
    build_mob_mesh(MOB_ID_SQUID, [0.0, 64.0, 0.0], &idle, &mut sq_t0_v, &mut sq_t0_i);
    assert_eq!(sq_t0_v.len(), 9 * BOX_VERTEX_COUNT);
    assert_eq!(sq_t0_i.len(), 9 * BOX_INDEX_COUNT);

    // `RenderSquid.java:22-26`: T(0, 0.5, 0) * Ry(180-yaw) * Rx(pitch) * Ry(roll) * T(0, -1.2, 0)
    // * S(-1, -1, 1) * T(0, -1.5078125, 0) places mantle top at y + 0.8078125 and tentacles below.
    let (sq_min, sq_max) = mesh_bounds(&sq_t0_v);
    assert!(
        (sq_max.y - (64.0 + 0.8078125)).abs() < 1e-4,
        "squid mantle top should match RenderSquid.java:22-26 (+0.8078125): max_y={}",
        sq_max.y
    );
    assert!(
        (sq_max.y - sq_min.y) > 1.9,
        "squid mantle + tentacles should span ~2.06 blocks: span={}",
        sq_max.y - sq_min.y
    );

    let animated = PlayerAnimState {
        age_in_ticks: 13.0,
        ..idle
    };
    let mut sq_t1_v = Vec::new();
    let mut sq_t1_i = Vec::new();
    build_mob_mesh(MOB_ID_SQUID, [0.0, 64.0, 0.0], &animated, &mut sq_t1_v, &mut sq_t1_i);
    let tentacle_delta: f32 = sq_t0_v[BOX_VERTEX_COUNT..]
        .iter()
        .zip(&sq_t1_v[BOX_VERTEX_COUNT..])
        .map(|(a, b)| (Vec3::from(a.pos) - Vec3::from(b.pos)).length())
        .sum();
    assert!(
        tentacle_delta > 5.0,
        "all 8 squid tentacles should fan outward/inward over age_in_ticks: {tentacle_delta}"
    );
}

#[test]
fn phase7_endermite_elder_guardian_rabbit_scale_baby_zombie_villager_and_death_tip_layers() {
    let anim = PlayerAnimState::default();

    // 1. Endermite (67) must produce non-empty 4-box mesh via `build_mob_mesh_with_variant`.
    let mut em_v = Vec::new();
    let mut em_i = Vec::new();
    let em_tex = build_mob_mesh_with_variant(
        MOB_ID_ENDERMITE,
        [0.0, 64.0, 0.0],
        &anim,
        &MobVariantVisual::default(),
        &mut em_v,
        &mut em_i,
    );
    assert_eq!(em_tex, ExtraEntityTexture::Endermite);
    assert_eq!(em_v.len(), 4 * BOX_VERTEX_COUNT);
    assert_eq!(em_i.len(), 4 * BOX_INDEX_COUNT);

    // 2. Elder Guardian scales by exact vanilla 2.35x (`RenderGuardian.preRenderCallback`).
    let mut g_v = Vec::new();
    let mut g_i = Vec::new();
    let mut eg_v = Vec::new();
    let mut eg_i = Vec::new();
    crate::extra_mobs::build_guardian_mesh_ex([0.0, 64.0, 0.0], &anim, false, 0.0, &mut g_v, &mut g_i);
    crate::extra_mobs::build_guardian_mesh_ex([0.0, 64.0, 0.0], &anim, true, 0.0, &mut eg_v, &mut eg_i);
    let (gmin, gmax) = mesh_bounds(&g_v);
    let (egmin, egmax) = mesh_bounds(&eg_v);
    let ratio = (egmax.y - egmin.y) / (gmax.y - gmin.y);
    assert!(
        (ratio - crate::extra_mobs::ELDER_GUARDIAN_SCALE).abs() < 1e-4,
        "Elder Guardian height ratio must be 2.35x, got {ratio}"
    );

    // 3. Adult Rabbit renders at vanilla 1.8.9 `ModelRabbit.render` 1.0x scale (0.6x was MC 1.9+).
    let mut rb_v = Vec::new();
    let mut rb_i = Vec::new();
    build_mob_mesh_with_variant(
        101,
        [0.0, 64.0, 0.0],
        &anim,
        &MobVariantVisual::default(),
        &mut rb_v,
        &mut rb_i,
    );
    let (rmin, rmax) = mesh_bounds(&rb_v);
    let rabbit_h = rmax.y - rmin.y;
    assert!(
        rabbit_h > 0.90 && rabbit_h < 1.25,
        "Adult Rabbit height at 1.0x vanilla 1.8.9 scale should be ~1.06 blocks, got {rabbit_h}"
    );

    // 4. Baby Zombie Villager shrinks height while staying grounded, and tips 90° on death.
    let mut zv_adult = Vec::new();
    let mut zv_baby = Vec::new();
    let mut zv_dead = Vec::new();
    let mut idx = Vec::new();
    crate::wave5_layers::build_zombie_villager_mesh_ex([0.0, 64.0, 0.0], &anim, false, 0.0, &mut zv_adult, &mut idx);
    idx.clear();
    crate::wave5_layers::build_zombie_villager_mesh_ex([0.0, 64.0, 0.0], &anim, true, 0.0, &mut zv_baby, &mut idx);
    idx.clear();
    crate::wave5_layers::build_zombie_villager_mesh_ex([0.0, 64.0, 0.0], &anim, false, 20.0, &mut zv_dead, &mut idx);
    let (zamin, zamax) = mesh_bounds(&zv_adult);
    let (zbmin, zbmax) = mesh_bounds(&zv_baby);
    let (zdmin, zdmax) = mesh_bounds(&zv_dead);
    assert!((zbmax.y - zbmin.y) < (zamax.y - zamin.y) * 0.75);
    assert!((zbmin.y - 64.0).abs() < 0.05);
    assert!((zdmax.y - zdmin.y) < (zamax.y - zamin.y) * 0.6);

    // 5. Wither Skeleton, Enderman, Iron Golem, and overlay layers tip 90° on `death_time = 20.0`.
    let mut ws0 = Vec::new();
    let mut ws1 = Vec::new();
    idx.clear();
    build_wither_skeleton_mesh_ex([0.0, 64.0, 0.0], &anim, 0.0, &mut ws0, &mut idx);
    idx.clear();
    build_wither_skeleton_mesh_ex([0.0, 64.0, 0.0], &anim, 20.0, &mut ws1, &mut idx);
    let (ws0_min, ws0_max) = mesh_bounds(&ws0);
    let (ws1_min, ws1_max) = mesh_bounds(&ws1);
    assert!((ws1_max.y - ws1_min.y) < (ws0_max.y - ws0_min.y) * 0.5);

    let mut em0 = Vec::new();
    let mut em1 = Vec::new();
    idx.clear();
    build_enderman_mesh_with_state_ex([0.0, 64.0, 0.0], &anim, false, false, 0.0, &mut em0, &mut idx);
    idx.clear();
    build_enderman_mesh_with_state_ex([0.0, 64.0, 0.0], &anim, false, false, 20.0, &mut em1, &mut idx);
    let (em0_min, em0_max) = mesh_bounds(&em0);
    let (em1_min, em1_max) = mesh_bounds(&em1);
    assert!((em1_max.y - em1_min.y) < (em0_max.y - em0_min.y) * 0.4);

    let mut ee0 = Vec::new();
    let mut ee1 = Vec::new();
    idx.clear();
    crate::mob_layers::build_enderman_eyes_mesh_ex([0.0, 64.0, 0.0], &anim, false, 0.0, &mut ee0, &mut idx);
    idx.clear();
    crate::mob_layers::build_enderman_eyes_mesh_ex([0.0, 64.0, 0.0], &anim, false, 20.0, &mut ee1, &mut idx);
    let (_, ee0_max) = mesh_bounds(&ee0);
    let (_, ee1_max) = mesh_bounds(&ee1);
    assert!(ee1_max.y < ee0_max.y - 1.5, "Enderman eyes must tip down on death");

    let mut ps0 = Vec::new();
    let mut ps1 = Vec::new();
    idx.clear();
    crate::mob_layers::build_pig_saddle_mesh_ex([0.0, 64.0, 0.0], &anim, 0.0, &mut ps0, &mut idx);
    idx.clear();
    crate::mob_layers::build_pig_saddle_mesh_ex([0.0, 64.0, 0.0], &anim, 20.0, &mut ps1, &mut idx);
    let (_, ps0_max) = mesh_bounds(&ps0);
    let (_, ps1_max) = mesh_bounds(&ps1);
    assert!(ps1_max.y < ps0_max.y - 0.15, "Pig saddle must tip down on death");
}

#[test]
fn squid_explicit_pitch_yaw_and_no_death_tip_over() {
    let def = MobVariantVisual::default();
    assert_eq!(def.squid_pitch_deg, None);
    assert_eq!(def.squid_yaw_deg, None);
    assert_eq!(def.chicken_wing_flap, None);

    let anim = PlayerAnimState {
        head_pitch_deg: 10.0,
        head_yaw_deg: 15.0,
        ..Default::default()
    };

    // Explicit squid_pitch_deg & squid_yaw_deg override anim head angles.
    let mut v_default = Vec::new();
    let mut i_default = Vec::new();
    build_mob_mesh_with_variant(
        MOB_ID_SQUID,
        [0.0, 64.0, 0.0],
        &anim,
        &MobVariantVisual {
            squid_tentacle_angle: Some(0.3),
            ..Default::default()
        },
        &mut v_default,
        &mut i_default,
    );

    let mut v_explicit = Vec::new();
    let mut i_explicit = Vec::new();
    build_mob_mesh_with_variant(
        MOB_ID_SQUID,
        [0.0, 64.0, 0.0],
        &anim,
        &MobVariantVisual {
            squid_tentacle_angle: Some(0.3),
            squid_pitch_deg: Some(75.0),
            squid_yaw_deg: Some(120.0),
            ..Default::default()
        },
        &mut v_explicit,
        &mut i_explicit,
    );
    let delta: f32 = v_default
        .iter()
        .zip(&v_explicit)
        .map(|(a, b)| (Vec3::from(a.pos) - Vec3::from(b.pos)).length())
        .sum();
    assert!(delta > 20.0, "explicit squid pitch/yaw should rotate squid: delta={delta}");

    // RenderSquid.rotateCorpse overrides without calling super.rotateCorpse -> NO death Z tip.
    let mut v_dead = Vec::new();
    let mut i_dead = Vec::new();
    build_mob_mesh_with_variant(
        MOB_ID_SQUID,
        [0.0, 64.0, 0.0],
        &anim,
        &MobVariantVisual {
            squid_tentacle_angle: Some(0.3),
            squid_pitch_deg: Some(75.0),
            squid_yaw_deg: Some(120.0),
            death_time: 20.0,
            ..Default::default()
        },
        &mut v_dead,
        &mut i_dead,
    );
    assert_eq!(v_explicit, v_dead, "Squid must NOT tip over on death_time");
}

#[test]
fn chicken_wings_fold_while_walking_and_flap_only_with_variant_wing_flap() {
    let idle = PlayerAnimState::default();
    let walking = PlayerAnimState {
        limb_swing: 7.5,
        limb_swing_amount: 1.0,
        age_in_ticks: 13.0,
        ..Default::default()
    };

    let mut v_idle = Vec::new();
    let mut i_idle = Vec::new();
    let mut v_walk = Vec::new();
    let mut i_walk = Vec::new();
    build_mob_mesh_with_variant(
        MOB_ID_CHICKEN,
        [0.0, 64.0, 0.0],
        &idle,
        &MobVariantVisual::default(),
        &mut v_idle,
        &mut i_idle,
    );
    build_mob_mesh_with_variant(
        MOB_ID_CHICKEN,
        [0.0, 64.0, 0.0],
        &walking,
        &MobVariantVisual::default(),
        &mut v_walk,
        &mut i_walk,
    );
    // Parts 6 & 7 are right_wing and left_wing: must be identical when walking on ground.
    assert_eq!(
        &v_idle[6 * BOX_VERTEX_COUNT..8 * BOX_VERTEX_COUNT],
        &v_walk[6 * BOX_VERTEX_COUNT..8 * BOX_VERTEX_COUNT],
        "Chicken wings must not fake-flap from limb_swing_amount while walking"
    );

    // Plain build_mob_mesh(MOB_ID_CHICKEN) also keeps wings folded while walking.
    let mut v_plain = Vec::new();
    let mut i_plain = Vec::new();
    build_mob_mesh(MOB_ID_CHICKEN, [0.0, 64.0, 0.0], &walking, &mut v_plain, &mut i_plain);
    assert_eq!(
        &v_idle[6 * BOX_VERTEX_COUNT..8 * BOX_VERTEX_COUNT],
        &v_plain[6 * BOX_VERTEX_COUNT..8 * BOX_VERTEX_COUNT]
    );

    // Explicit airborne wing flap raises wings outward along X.
    let mut v_flap = Vec::new();
    let mut i_flap = Vec::new();
    build_mob_mesh_with_variant(
        MOB_ID_CHICKEN,
        [0.0, 64.0, 0.0],
        &walking,
        &MobVariantVisual {
            chicken_wing_flap: Some(1.2),
            ..Default::default()
        },
        &mut v_flap,
        &mut i_flap,
    );
    let (fold_min, fold_max) = mesh_bounds(&v_walk[6 * BOX_VERTEX_COUNT..8 * BOX_VERTEX_COUNT]);
    let (flap_min, flap_max) = mesh_bounds(&v_flap[6 * BOX_VERTEX_COUNT..8 * BOX_VERTEX_COUNT]);
    assert!(
        (flap_max.x - flap_min.x) > (fold_max.x - fold_min.x) + 0.2,
        "explicit chicken_wing_flap must spread wings outward"
    );
}

#[test]
fn sheep_wool_layer_ex_drops_head_pivot_when_grazing() {
    let anim = PlayerAnimState::default();
    let rgb = sheep_dye_rgb(4);
    let mut v0 = Vec::new();
    let mut i0 = Vec::new();
    let mut v_graze = Vec::new();
    let mut i_graze = Vec::new();

    let t0 = build_sheep_wool_layer_mesh_ex(
        [0.0, 64.0, 0.0],
        &anim,
        rgb,
        false,
        0.0,
        0.0,
        &mut v0,
        &mut i0,
    );
    let t1 = build_sheep_wool_layer_mesh_ex(
        [0.0, 64.0, 0.0],
        &anim,
        rgb,
        false,
        0.0,
        1.0,
        &mut v_graze,
        &mut i_graze,
    );
    assert_eq!(t0, ExtraEntityTexture::SheepFur);
    assert_eq!(t1, ExtraEntityTexture::SheepFur);

    // Head wool (first 24 vertices) drops by exact 9.0 * MODEL_SCALE = 0.5625 blocks; body/legs unchanged.
    let dy = v0[0].pos[1] - v_graze[0].pos[1];
    assert!((dy - 9.0 * MODEL_SCALE).abs() < 1e-4, "expected 9px drop, got {dy}");
    assert_eq!(&v0[BOX_VERTEX_COUNT..], &v_graze[BOX_VERTEX_COUNT..]);
}

#[test]
fn magma_cube_pre_render_squish_squash_and_stretch() {
    let anim = PlayerAnimState::default();
    let mut v_rest = Vec::new();
    let mut v_stretch = Vec::new();
    let mut v_squash = Vec::new();
    let mut idx = Vec::new();

    build_mob_mesh_with_variant(
        MOB_ID_MAGMA_CUBE,
        [0.0, 64.0, 0.0],
        &anim,
        &MobVariantVisual {
            slime_size: 2,
            slime_squish: 0.0,
            ..Default::default()
        },
        &mut v_rest,
        &mut idx,
    );
    idx.clear();
    build_mob_mesh_with_variant(
        MOB_ID_MAGMA_CUBE,
        [0.0, 64.0, 0.0],
        &anim,
        &MobVariantVisual {
            slime_size: 2,
            slime_squish: 1.0,
            ..Default::default()
        },
        &mut v_stretch,
        &mut idx,
    );
    idx.clear();
    build_mob_mesh_with_variant(
        MOB_ID_MAGMA_CUBE,
        [0.0, 64.0, 0.0],
        &anim,
        &MobVariantVisual {
            slime_size: 2,
            slime_squish: -0.6,
            ..Default::default()
        },
        &mut v_squash,
        &mut idx,
    );

    let (rmin, rmax) = mesh_bounds(&v_rest);
    let (stmin, stmax) = mesh_bounds(&v_stretch);
    let (sqmin, sqmax) = mesh_bounds(&v_squash);

    // Positive squish narrows XZ and stretches Y.
    assert!((stmax.x - stmin.x) < (rmax.x - rmin.x) * 0.8);
    assert!((stmax.y - stmin.y) > (rmax.y - rmin.y) * 1.4);
    // Negative squish widens XZ and compresses Y (exact RenderMagmaCube.preRenderCallback).
    assert!((sqmax.x - sqmin.x) > (rmax.x - rmin.x) * 1.2);
    assert!((sqmax.y - sqmin.y) < (rmax.y - rmin.y) * 0.8);
}

#[test]
fn wolf_full_euler_order_sitting_tail_wag_angry_lock_shake_wet_shade_and_collar_ex() {
    let walking = PlayerAnimState {
        limb_swing: 0.0, // cos(0) = 1.0 -> leg_a = 1.4
        limb_swing_amount: 1.0,
        ..Default::default()
    };

    // 1. Sitting wolf wags tail when NOT angry, locks tail.rotate_y = 0 when angry.
    let mut sit_calm_v = Vec::new();
    let mut sit_angry_v = Vec::new();
    let mut idx = Vec::new();
    build_wolf_mesh_full(
        [0.0, 64.0, 0.0],
        &walking,
        true,
        false,
        PI / 5.0,
        0.0,
        [0.0; 4],
        1.0,
        false,
        0.0,
        &mut sit_calm_v,
        &mut idx,
    );
    idx.clear();
    build_wolf_mesh_full(
        [0.0, 64.0, 0.0],
        &walking,
        true,
        true,
        PI / 5.0,
        0.0,
        [0.0; 4],
        1.0,
        false,
        0.0,
        &mut sit_angry_v,
        &mut idx,
    );
    // Tail is box index 10 (last of 11 boxes).
    let tail_slice = 10 * BOX_VERTEX_COUNT..11 * BOX_VERTEX_COUNT;
    let tail_delta: f32 = sit_calm_v[tail_slice.clone()]
        .iter()
        .zip(&sit_angry_v[tail_slice])
        .map(|(a, b)| (Vec3::from(a.pos) - Vec3::from(b.pos)).length())
        .sum();
    assert!(tail_delta > 1.0, "sitting non-angry wolf must wag tail: delta={tail_delta}");

    // 2. ZYX body/mane shake rolls around spine (Z) rather than yawing sideways, and wet_shade dims RGB.
    let shake = [0.25, 0.45, -0.40, 0.20];
    let mut shake_v = Vec::new();
    let mut collar_v = Vec::new();
    idx.clear();
    build_wolf_mesh_full(
        [0.0, 64.0, 0.0],
        &PlayerAnimState::default(),
        false,
        false,
        PI / 5.0,
        0.3,
        shake,
        0.75,
        false,
        0.0,
        &mut shake_v,
        &mut idx,
    );
    assert!(
        shake_v
            .iter()
            .all(|v| (v.color[0] - 0.75).abs() < 1e-6 && (v.color[2] - 0.75).abs() < 1e-6),
        "wet_shade must multiply RGB"
    );

    // Box index 5 is `mane` (heads 0..4, body 4, mane 5).
    // Verify collar_ex (ZYX + mane_shake_z) stays locked to wolfMane centroid.
    idx.clear();
    let ctex = build_wolf_collar_layer_mesh_ex(
        [0.0, 64.0, 0.0],
        &PlayerAnimState::default(),
        [0.8, 0.2, 0.2],
        false,
        false,
        shake[1],
        0.0,
        &mut collar_v,
        &mut idx,
    );
    assert_eq!(ctex, ExtraEntityTexture::WolfCollar);
    let mane_verts = &shake_v[5 * BOX_VERTEX_COUNT..6 * BOX_VERTEX_COUNT];
    let mane_center = mane_verts.iter().map(|v| Vec3::from(v.pos)).sum::<Vec3>()
        / (BOX_VERTEX_COUNT as f32);
    let collar_center = collar_v.iter().map(|v| Vec3::from(v.pos)).sum::<Vec3>()
        / (BOX_VERTEX_COUNT as f32);
    assert!(
        (mane_center - collar_center).length() < 1e-4,
        "wolf collar_ex must match wolfMane centroid under ZYX shake: {mane_center:?} vs {collar_center:?}"
    );

    // 3. Death tip-over flattens wolf height.
    let mut dead_v = Vec::new();
    idx.clear();
    build_wolf_mesh_full(
        [0.0, 64.0, 0.0],
        &PlayerAnimState::default(),
        false,
        false,
        PI / 5.0,
        0.0,
        [0.0; 4],
        1.0,
        false,
        20.0,
        &mut dead_v,
        &mut idx,
    );
    let (_, dead_max) = mesh_bounds(&dead_v);
    let (_, alive_max) = mesh_bounds(&sit_angry_v);
    assert!(dead_max.y < alive_max.y - 0.2, "dead wolf should tip sideways");
}

#[test]
fn arthropods_flip_180_degrees_on_death() {
    assert!((death_tip_angle_max_deg(20.0, 180.0) - 180.0).abs() < 1e-5);
    assert!((death_tip_angle_max_deg(20.0, 90.0) - 90.0).abs() < 1e-5);
    assert_eq!(death_tip_angle_max_deg(0.0, 180.0), 0.0);

    let anim = PlayerAnimState::default();
    let origin_y = 64.0_f32;
    for mob_id in [MOB_ID_SPIDER, MOB_ID_CAVE_SPIDER, MOB_ID_SILVERFISH, MOB_ID_ENDERMITE] {
        let mut alive_v = Vec::new();
        let mut dead_v = Vec::new();
        let mut idx = Vec::new();
        build_mob_mesh_with_variant(
            mob_id,
            [0.0, origin_y, 0.0],
            &anim,
            &MobVariantVisual::default(),
            &mut alive_v,
            &mut idx,
        );
        idx.clear();
        build_mob_mesh_with_variant(
            mob_id,
            [0.0, origin_y, 0.0],
            &anim,
            &MobVariantVisual {
                death_time: 20.0,
                ..Default::default()
            },
            &mut dead_v,
            &mut idx,
        );
        // 180° Z rotation around world_pos negates every vertex's (y - origin_y).
        for (a, d) in alive_v.iter().zip(&dead_v) {
            let expected_y = origin_y - (a.pos[1] - origin_y);
            assert!(
                (d.pos[1] - expected_y).abs() < 1e-4,
                "arthropod {mob_id} did not flip 180° on death: alive_y={}, dead_y={}, expected={expected_y}",
                a.pos[1],
                d.pos[1]
            );
        }
    }
}

#[test]
fn fuzz_zero_struct_gpu_mobs_match_cpu_builders() {
    let mut rng: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next_f32 = || -> f32 {
        rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        ((rng >> 40) as f32) * (1.0 / ((1u32 << 24) as f32))
    };

    let gpu_mob_ids: [u8; 13] = [
        MOB_ID_PIG,
        MOB_ID_COW,
        MOB_ID_MOOSHROOM,
        MOB_ID_SHEEP,
        MOB_ID_CHICKEN,
        MOB_ID_CREEPER,
        MOB_ID_SKELETON,
        MOB_ID_ZOMBIE,
        MOB_ID_PIG_ZOMBIE,
        MOB_ID_GIANT,
        MOB_ID_SPIDER,
        MOB_ID_CAVE_SPIDER,
        MOB_ID_VILLAGER,
    ];

    let eval_gpu_bounds = |insts: &[GpuEntityBoxInstance]| -> ([f32; 3], [f32; 3]) {
        let mut bmin = [f32::INFINITY; 3];
        let mut bmax = [f32::NEG_INFINITY; 3];
        for inst in insts {
            for row in [inst.row0, inst.row1, inst.row2] {
                for v in row {
                    assert!(v.is_finite(), "non-finite GpuEntityBoxInstance matrix entry: {v}");
                }
            }
            for cx in [0.0_f32, 1.0] {
                for cy in [0.0_f32, 1.0] {
                    for cz in [0.0_f32, 1.0] {
                        let px = inst.row0[0] * cx + inst.row0[1] * cy + inst.row0[2] * cz + inst.row0[3];
                        let py = inst.row1[0] * cx + inst.row1[1] * cy + inst.row1[2] * cz + inst.row1[3];
                        let pz = inst.row2[0] * cx + inst.row2[1] * cy + inst.row2[2] * cz + inst.row2[3];
                        bmin[0] = bmin[0].min(px);
                        bmin[1] = bmin[1].min(py);
                        bmin[2] = bmin[2].min(pz);
                        bmax[0] = bmax[0].max(px);
                        bmax[1] = bmax[1].max(py);
                        bmax[2] = bmax[2].max(pz);
                    }
                }
            }
        }
        (bmin, bmax)
    };

    let mut cpu_v = Vec::new();
    let mut cpu_i = Vec::new();
    let mut gpu_out = Vec::new();
    let mut total_checks = 0usize;

    for case in 0..200usize {
        let pos = [
            (next_f32() - 0.5) * 40.0,
            64.0 + (next_f32() - 0.5) * 8.0,
            (next_f32() - 0.5) * 40.0,
        ];
        let anim = PlayerAnimState {
            limb_swing: next_f32() * 30.0,
            limb_swing_amount: if case % 5 == 0 { 0.0 } else { next_f32() },
            age_in_ticks: next_f32() * 500.0,
            head_yaw_deg: (next_f32() - 0.5) * 360.0,
            head_pitch_deg: (next_f32() - 0.5) * 160.0,
            body_yaw_deg: (next_f32() - 0.5) * 360.0,
            swing_progress: if case % 3 == 0 { next_f32() } else { 0.0 },
            is_sneaking: (case % 7) == 0,
            held_item_right: (case % 4) as u8,
            aimed_bow: (case % 6) == 0,
            hurt_flash: (case % 11) == 0,
        };
        let variant = MobVariantVisual {
            is_baby: (case % 4) == 0,
            death_time: if case % 9 == 0 { next_f32() * 20.0 } else { 0.0 },
            creeper_swell: if case % 5 == 0 { next_f32() } else { 0.0 },
            sheep_head_y_drop: next_f32(),
            chicken_wing_flap: if case % 2 == 0 { Some(next_f32() * 1.5) } else { None },
            slime_size: ((case % 4) + 1) as u8,
            slime_squish: (next_f32() - 0.5) * 0.4,
            ..Default::default()
        };

        // Check every GPU mob ID against CPU builder
        for &mid in &gpu_mob_ids {
            cpu_v.clear();
            cpu_i.clear();
            gpu_out.clear();
            build_mob_mesh_with_variant(mid, pos, &anim, &variant, &mut cpu_v, &mut cpu_i);
            assert!(append_mob_box_instances(
                mid, pos, &anim, &variant, None, [0.0; 4], 15, 15, 0, &mut gpu_out,
            ));
            assert_eq!(
                gpu_out.len() * 24,
                cpu_v.len(),
                "mob {mid} case {case}: GPU box count {} != CPU boxes {}",
                gpu_out.len(),
                cpu_v.len() / 24
            );
            let (cmin, cmax) = mesh_bounds(&cpu_v);
            let (gmin, gmax) = eval_gpu_bounds(&gpu_out);
            let tol = if mid == MOB_ID_GIANT { 1.5e-2 } else { 2.5e-3 };
            for axis in 0..3 {
                assert!(
                    (cmin[axis] - gmin[axis]).abs() < tol && (cmax[axis] - gmax[axis]).abs() < tol,
                    "mob {mid} case {case} axis {axis} mismatch: cpu=[{}, {}] gpu=[{}, {}]",
                    cmin[axis], cmax[axis], gmin[axis], gmax[axis]
                );
            }
            total_checks += 1;
        }

        // Check Slime + SlimeGel + WitherSkeleton + SheepWool
        cpu_v.clear();
        cpu_i.clear();
        gpu_out.clear();
        build_mob_mesh_with_variant(MOB_ID_SLIME, pos, &anim, &variant, &mut cpu_v, &mut cpu_i);
        assert!(append_mob_box_instances(
            MOB_ID_SLIME, pos, &anim, &variant, None, [0.0; 4], 15, 15, 0, &mut gpu_out,
        ));
        assert_eq!(gpu_out.len() * 24, cpu_v.len());
        let (cmin, cmax) = mesh_bounds(&cpu_v);
        let (gmin, gmax) = eval_gpu_bounds(&gpu_out);
        for axis in 0..3 {
            assert!((cmin[axis] - gmin[axis]).abs() < 3e-3 && (cmax[axis] - gmax[axis]).abs() < 3e-3);
        }

        cpu_v.clear();
        cpu_i.clear();
        gpu_out.clear();
        build_slime_gel_mesh_with_variant(pos, &anim, &variant, &mut cpu_v, &mut cpu_i);
        append_slime_gel_box_instances(pos, &anim, &variant, None, [0.0; 4], 15, 15, 0, &mut gpu_out);
        assert_eq!(gpu_out.len() * 24, cpu_v.len());
        let (cmin, cmax) = mesh_bounds(&cpu_v);
        let (gmin, gmax) = eval_gpu_bounds(&gpu_out);
        for axis in 0..3 {
            assert!((cmin[axis] - gmin[axis]).abs() < 3e-3 && (cmax[axis] - gmax[axis]).abs() < 3e-3);
        }

        cpu_v.clear();
        cpu_i.clear();
        gpu_out.clear();
        build_wither_skeleton_mesh_ex(pos, &anim, variant.death_time, &mut cpu_v, &mut cpu_i);
        append_wither_skeleton_box_instances(
            pos, &anim, variant.death_time, None, [0.0; 4], 15, 15, 0, &mut gpu_out,
        );
        assert_eq!(gpu_out.len() * 24, cpu_v.len());
        let (cmin, cmax) = mesh_bounds(&cpu_v);
        let (gmin, gmax) = eval_gpu_bounds(&gpu_out);
        for axis in 0..3 {
            assert!((cmin[axis] - gmin[axis]).abs() < 3e-3 && (cmax[axis] - gmax[axis]).abs() < 3e-3);
        }

        cpu_v.clear();
        cpu_i.clear();
        gpu_out.clear();
        build_sheep_wool_layer_mesh_ex(
            pos,
            &anim,
            [0.9, 0.4, 0.2],
            variant.is_baby,
            variant.death_time,
            variant.sheep_head_y_drop,
            &mut cpu_v,
            &mut cpu_i,
        );
        append_sheep_wool_box_instances(
            pos,
            &anim,
            [0.9, 0.4, 0.2],
            variant.is_baby,
            variant.death_time,
            variant.sheep_head_y_drop,
            None,
            [0.0; 4],
            15,
            15,
            0,
            &mut gpu_out,
        );
        assert_eq!(gpu_out.len() * 24, cpu_v.len());
        let (cmin, cmax) = mesh_bounds(&cpu_v);
        let (gmin, gmax) = eval_gpu_bounds(&gpu_out);
        for axis in 0..3 {
            assert!((cmin[axis] - gmin[axis]).abs() < 3e-3 && (cmax[axis] - gmax[axis]).abs() < 3e-3);
        }
        total_checks += 4;
    }
    eprintln!("FUZZ_7A6_PASS: {total_checks} randomized mob/variant GPU-vs-CPU parity checks passed (0 errors)");
}

#[test]
fn undead_biped_split_cache_matches_full_gpu_boxes_exactly() {
    let cases = [
        (MOB_ID_ZOMBIE, false, false, false, 0.0f32, 0.0f32),
        (MOB_ID_ZOMBIE, true, false, false, 0.35, 0.7),
        (MOB_ID_ZOMBIE, false, true, false, 0.5, 0.0),
        (MOB_ID_PIG_ZOMBIE, false, false, false, 0.0, 0.4),
        (MOB_ID_SKELETON, false, false, false, 0.0, 0.25),
        (MOB_ID_SKELETON, false, false, true, 0.0, 0.6),
    ];
    for (idx, &(mob_type, is_baby, sneaking, aimed_bow, swing, limb_amt)) in cases.iter().enumerate() {
        let anim = PlayerAnimState {
            body_yaw_deg: 37.5 * (idx as f32),
            head_yaw_deg: 52.0 * (idx as f32),
            head_pitch_deg: -14.0 + 7.0 * (idx as f32),
            limb_swing: 3.1 * (idx as f32 + 1.0),
            limb_swing_amount: limb_amt,
            age_in_ticks: 41.25 + 13.7 * (idx as f32),
            swing_progress: swing,
            is_sneaking: sneaking,
            aimed_bow,
            ..PlayerAnimState::default()
        };
        let variant = MobVariantVisual {
            is_baby,
            ..MobVariantVisual::default()
        };
        let pos = [12.3, 66.0, -7.4];
        let mut full = Vec::new();
        assert!(append_mob_box_instances(
            mob_type, pos, &anim, &variant, None, [0.0; 4], 9, 14, 7, &mut full
        ));
        let mut split = Vec::new();
        let arms = append_undead_biped_static_and_arm_pose(
            mob_type, pos, &anim, &variant, None, [0.0; 4], 9, 14, 7, &mut split,
        )
        .expect("undead arm pose");
        arms.append_dynamic_arms(anim.age_in_ticks, &mut split);
        assert_eq!(full.len(), 7);
        assert_eq!(split.len(), 7);
        // full order: [head, headwear, body, r_arm, l_arm, r_leg, l_leg]
        // split order: [head, headwear, body, r_leg, l_leg, r_arm, l_arm]
        let map = [0usize, 1, 2, 5, 6, 3, 4];
        for (fi, &si) in map.iter().enumerate() {
            let a = full[fi];
            let b = split[si];
            assert_eq!(a.uv_pos_size, b.uv_pos_size, "case {idx} part {fi} uv");
            assert_eq!(a.meta_packed, b.meta_packed, "case {idx} part {fi} meta");
            assert_eq!(a.color_rgba8, b.color_rgba8, "case {idx} part {fi} color");
            assert_eq!(a.overlay_rgba8, b.overlay_rgba8, "case {idx} part {fi} overlay");
            for k in 0..4 {
                assert!((a.row0[k] - b.row0[k]).abs() < 1e-5, "case {idx} part {fi} row0[{k}]");
                assert!((a.row1[k] - b.row1[k]).abs() < 1e-5, "case {idx} part {fi} row1[{k}]");
                assert!((a.row2[k] - b.row2[k]).abs() < 1e-5, "case {idx} part {fi} row2[{k}]");
            }
        }
    }
}
