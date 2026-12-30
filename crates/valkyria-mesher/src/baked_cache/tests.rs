use std::time::Instant;

use valkyria_assets::{MISSING_TEXTURE_NAME, VanillaAssets};

use super::*;
use crate::state_mapper::{NEIGHBOR_EAST, NEIGHBOR_NORTH, NEIGHBOR_SOUTH, NEIGHBOR_WEST};
use crate::test_assets::client_jar;

fn vanilla_assets() -> VanillaAssets {
    VanillaAssets::open(client_jar()).expect("open client archive")
}

fn assert_valid_quads(quads: &[BakedQuad], label: &str) {
    assert!(
        !quads.is_empty(),
        "{label}: expected non-empty BakedQuad slice"
    );
    for (i, q) in quads.iter().enumerate() {
        for pos in &q.positions {
            assert!(
                pos.iter().all(|v| v.is_finite()),
                "{label}[{i}]: non-finite position {pos:?}"
            );
        }
        for uv in &q.uvs {
            assert!(
                uv.iter().all(|v| v.is_finite()),
                "{label}[{i}]: non-finite UV {uv:?}"
            );
        }
        let nlen = (q.normal[0] * q.normal[0]
            + q.normal[1] * q.normal[1]
            + q.normal[2] * q.normal[2])
            .sqrt();
        assert!(
            (nlen - 1.0).abs() < 1e-3,
            "{label}[{i}]: non-unit normal {:?} (len={nlen})",
            q.normal
        );
        assert!(
            !q.texture_name.is_empty() && q.texture_name != MISSING_TEXTURE_NAME,
            "{label}[{i}]: unresolved texture name '{}'",
            q.texture_name
        );
        if let Some(cf) = q.cull_face {
            assert!(cf < 6, "{label}[{i}]: invalid cull_face {cf}");
        }
    }
}

#[test]
fn preload_common_succeeds_with_hundreds_of_cached_variants() {
    let mut assets = vanilla_assets();
    let mut resolver = assets.model_resolver();
    let mut cache = BakedBlockCache::new();
    assert!(cache.is_empty());

    let start = Instant::now();
    let loaded = cache.preload_common(&mut resolver);
    let elapsed = start.elapsed();

    assert!(
        loaded >= 500,
        "expected hundreds of preloaded variants, got {loaded}"
    );
    assert_eq!(cache.len(), loaded);
    assert!(cache.baked_quad_count() > 5_000);
    eprintln!(
        "preload_common baked {loaded} variants ({} total quads) in {:.2} ms",
        cache.baked_quad_count(),
        elapsed.as_secs_f64() * 1000.0
    );

    // Second call hits the O(1) cache cleanly without growing cache size.
    let loaded_again = cache.preload_common(&mut resolver);
    assert_eq!(loaded_again, loaded);
    assert_eq!(cache.len(), loaded);
}

#[test]
fn bakes_oak_stairs_fence_torch_door_bed_ladder_and_chest() {
    let mut assets = vanilla_assets();
    let mut resolver = assets.model_resolver();
    let mut cache = BakedBlockCache::new();

    // oak_stairs (bottom east + top north)
    let (bs, var) = block_state_to_vanilla_key((53 << 4) | 0, 0).expect("oak_stairs bottom");
    assert_eq!(bs, "oak_stairs");
    assert_eq!(var, "facing=east,half=bottom,shape=straight");
    let stair_quads = cache
        .get_or_bake(&mut resolver, bs, var)
        .expect("oak_stairs quads");
    assert_valid_quads(stair_quads, "oak_stairs bottom east");
    assert!(
        stair_quads.len() >= 10,
        "stairs should have two cuboids (>= 10 quads), got {}",
        stair_quads.len()
    );
    assert!(stair_quads.iter().all(|q| q.texture_name == "planks_oak"));

    let stair_top = cache
        .get_or_bake_state(&mut resolver, (53 << 4) | 7, 0)
        .expect("oak_stairs top north");
    assert_valid_quads(stair_top, "oak_stairs top north");

    // fence: isolated vs connected NSEW
    let isolated_len = {
        let quads = cache
            .get_or_bake_state(&mut resolver, 85 << 4, 0)
            .expect("fence isolated");
        assert_valid_quads(quads, "fence isolated");
        quads.len()
    };
    let nsew_mask = NEIGHBOR_NORTH | NEIGHBOR_SOUTH | NEIGHBOR_WEST | NEIGHBOR_EAST;
    let (fbs, fvar) = block_state_to_vanilla_key(85 << 4, nsew_mask).expect("fence NSEW");
    assert_eq!(fbs, "fence");
    assert_eq!(fvar, "east=true,north=true,south=true,west=true");
    let connected_quads = cache
        .get_or_bake(&mut resolver, fbs, fvar)
        .expect("fence NSEW quads");
    assert_valid_quads(connected_quads, "fence connected NSEW");
    assert!(
        connected_quads.len() > isolated_len,
        "connected NSEW fence ({}) should have more quads than isolated post ({isolated_len})",
        connected_quads.len()
    );
    assert!(
        connected_quads
            .iter()
            .all(|q| q.texture_name == "planks_oak")
    );

    for (id, name, metadata, texture) in [
        (50u16, "torch", &[1u16, 2, 3, 4, 5][..], Some("torch_on")),
        (64, "wooden_door", &[0, 4, 8, 9], None),
        (26, "bed", &[0, 1, 2, 3, 8, 9, 10, 11], None),
        (65, "ladder", &[2, 3, 4, 5], Some("ladder")),
    ] {
        for &meta in metadata {
            let label = format!("{name} meta={meta}");
            let quads = cache.get_or_bake_state(&mut resolver, (id << 4) | meta, 0).expect(&label);
            assert_valid_quads(quads, &label);
            if let Some(texture) = texture {
                assert!(quads.iter().all(|q| q.texture_name == texture), "{label}");
            }
        }
    }

    // Chests are drawn by the tile entity renderer.
    assert!(cache.get_or_bake_state(&mut resolver, (54 << 4) | 2, 0).is_none());
    assert!(cache.get_or_bake_state(&mut resolver, (130 << 4) | 5, 0).is_none());
    assert!(cache.get_or_bake_state(&mut resolver, (146 << 4) | 3, 0).is_none());
}

#[test]
fn every_mapped_block_state_across_all_198_ids_bakes_cleanly() {
    let mut assets = vanilla_assets();
    let mut resolver = assets.model_resolver();
    let mut cache = BakedBlockCache::new();

    let neighbor_samples = [
        0u8,
        NEIGHBOR_NORTH,
        NEIGHBOR_NORTH | NEIGHBOR_SOUTH,
        NEIGHBOR_WEST | NEIGHBOR_EAST,
        NEIGHBOR_NORTH | NEIGHBOR_EAST,
        NEIGHBOR_NORTH | NEIGHBOR_SOUTH | NEIGHBOR_WEST | NEIGHBOR_EAST,
    ];

    let mut checked_mappings = 0usize;
    for id in 0u16..198 {
        for meta in 0u16..16 {
            let state = (id << 4) | meta;
            for &mask in &neighbor_samples {
                if let Some((bs, var)) = block_state_to_vanilla_key(state, mask) {
                    checked_mappings += 1;
                    let quads = cache
                        .get_or_bake(&mut resolver, bs, var)
                        .unwrap_or_else(|| {
                            panic!(
                                "failed to bake block id={id} meta={meta} mask={mask} -> ({bs}, {var})"
                            )
                        });
                    assert_valid_quads(quads, &format!("{bs}[{var}]"));
                }
            }
        }
    }

    assert!(
        checked_mappings > 5_000,
        "expected comprehensive coverage, checked {checked_mappings} state mappings"
    );
    // Verify read-only O(1) lookup returns identical cached slices.
    assert!(cache.get("oak_stairs", "facing=east,half=bottom,shape=straight").is_some());
    assert!(cache.get_for_state((53 << 4) | 0, 0).is_some());
    assert!(cache.get("nonexistent_block", "normal").is_none());
}

#[test]
fn weighted_random_variant_selection_and_new_variants_bake_cleanly() {
    let mut assets = vanilla_assets();
    let mut resolver = assets.model_resolver();
    let mut cache = BakedBlockCache::new();

    // Stone (`normal`) has 4 rotated weighted variants in vanilla 1.8.9 (`stone.json`).
    assert!(cache.get_or_bake(&mut resolver, "stone", "normal").is_some());
    assert!(
        cache.variant_candidate_count("stone", "normal") >= 4,
        "expected >= 4 weighted variants for stone"
    );
    // Distinct world coordinates should select more than one distinct variant deterministically.
    let mut seen_ptrs = std::collections::HashSet::new();
    for x in 0..32 {
        let q1 = cache
            .get_model_for_pos("stone", "normal", x, 64, x * 3)
            .expect("stone variant");
        let q2 = cache
            .get_model_for_pos("stone", "normal", x, 64, x * 3)
            .expect("deterministic stone variant");
        assert_eq!(q1.as_ptr(), q2.as_ptr());
        seen_ptrs.insert(q1.as_ptr());
    }
    assert!(
        seen_ptrs.len() > 1,
        "weighted position random should select multiple stone variants"
    );

    // Corner stairs, stems, fire, climbing redstone wire, locked repeater, in_wall gate, suspended hook all bake cleanly.
    for (bs, var) in [
        ("oak_stairs", "facing=east,half=bottom,shape=inner_left"),
        ("oak_stairs", "facing=north,half=top,shape=outer_right"),
        ("pumpkin_stem", "age=7,facing=up"),
        ("pumpkin_stem", "facing=east"),
        ("melon_stem", "age=3,facing=up"),
        ("melon_stem", "facing=south"),
        ("fire", "alt=false,east=false,flip=false,north=false,south=false,upper=0,west=false"),
        ("fire", "alt=true,east=false,flip=true,north=true,south=false,upper=1,west=false"),
        ("redstone_wire", "east=none,north=up,south=side,west=none"),
        ("unpowered_repeater", "delay=2,facing=north,locked=true"),
        ("fence_gate", "facing=south,in_wall=true,open=false"),
        ("tripwire_hook", "attached=true,facing=east,powered=true,suspended=true"),
        ("cobblestone_wall", "east=false,north=true,south=true,up=true,west=false"),
    ] {
        let quads = cache
            .get_or_bake(&mut resolver, bs, var)
            .unwrap_or_else(|| panic!("failed to bake {bs}[{var}]"));
        assert_valid_quads(quads, &format!("{bs}[{var}]"));
    }
}

#[test]
fn end_portal_frame_eye_false_vs_eye_true_bakes_exact_eye_cube() {
    let mut assets = vanilla_assets();
    let mut resolver = assets.model_resolver();
    let mut cache = BakedBlockCache::new();
    cache.preload_common(&mut resolver);

    for meta in 0u16..8 {
        let has_eye = meta & 4 != 0;
        let quads = cache.get_for_state((120 << 4) | meta, 0).expect("preloaded end_portal_frame");
        assert_valid_quads(quads, &format!("end_portal_frame meta={meta}"));
        let eye_faces = quads.iter().filter(|q| q.texture_name == "endframe_eye").count();
        assert_eq!(eye_faces, if has_eye { 6 } else { 0 });
        assert_eq!(quads.len(), 6 + eye_faces, "the frame has six faces");

        // Measure the frame alone when empty and the eye cube when filled.
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for quad in quads.iter().filter(|q| !has_eye || q.texture_name == "endframe_eye") {
            for pos in &quad.positions {
                min_y = min_y.min(pos[1]);
                max_y = max_y.max(pos[1]);
            }
        }
        let frame_top = 13.0 / 16.0;
        if has_eye {
            assert!((min_y - frame_top).abs() < 1e-5, "eye min_y={min_y}");
            assert!((max_y - 1.0).abs() < 1e-5, "eye max_y={max_y}");
        } else {
            assert!((max_y - frame_top).abs() < 1e-5, "empty max_y={max_y}");
        }
    }
}

#[test]
fn preload_common_from_stack_applies_resource_pack_model_override() {
    use valkyria_assets::resource_packs::{ResourcePackSource, ResourcePackStack};

    let mut dir = std::env::temp_dir();
    dir.push(format!("valkyria_baked_cache_stack_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let model_dir = dir.join("assets").join("minecraft").join("models").join("block");
    std::fs::create_dir_all(&model_dir).unwrap();
    std::fs::write(
        dir.join("pack.mcmeta"),
        br#"{"pack":{"pack_format":1,"description":"Custom Torch Model"}}"#,
    )
    .unwrap();
    std::fs::write(
        model_dir.join("normal_torch.json"),
        br#"{"parent":"block/torch","textures":{"torch":"blocks/diamond_block"}}"#,
    )
    .unwrap();

    let base = ResourcePackSource::open(client_jar()).expect("open client.zip");
    let overlay = ResourcePackSource::open_folder(&dir).expect("open folder overlay");
    let stack = ResourcePackStack::with_overlays(base, vec![overlay]);

    let mut cache = BakedBlockCache::new();
    let count = cache.preload_common_from_stack(&stack);
    assert!(count > 1000, "expected >1000 baked variants from stack, got {count}");

    let torch_quads = cache
        .get("torch", "facing=up")
        .expect("preloaded torch facing=up");
    assert!(!torch_quads.is_empty());
    assert!(
        torch_quads.iter().all(|q| q.texture_name == "diamond_block"),
        "custom pack block model override must take effect in BakedBlockCache"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
