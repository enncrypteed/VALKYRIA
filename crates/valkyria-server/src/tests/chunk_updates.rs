//! Coverage for moving view windows and dirty lighting batches without a socket or disk save.
use super::*;

#[test]
fn view_changes_keep_pending_priority_and_emit_missing_chunks_in_ring_order() {
    let (mut player, _rx) = test_player(1, 10, "Driver", 0, 0., 64., 0.);
    for (x, z, requested) in [
        (0, 0, 0),
        (-1, 0, 6),
        (-2, -1, 6),
        (-3, -1, 16),
        (0, 1, 3),
        (i32::MIN, i32::MAX, 32),
        (i32::MAX, i32::MIN, 16),
        (7, -8, 2),
    ] {
        let center = ChunkPos::new(x, z);
        player.view_distance = requested;
        let radius = requested.clamp(1, 16);
        let visible = |(cx, cz): (i32, i32)| {
            cx.wrapping_sub(x)
                .unsigned_abs()
                .max(cz.wrapping_sub(z).unsigned_abs())
                <= radius as u32
        };
        let mut pending: Vec<_> = player
            .pending_chunks
            .iter()
            .copied()
            .filter(|&p| visible(p))
            .collect();
        let mut wanted: Vec<_> = (-radius..=radius)
            .flat_map(|dz| (-radius..=radius).map(move |dx| (dx, dz)))
            .collect();
        wanted.sort_unstable_by_key(|&(dx, dz)| (dx.abs().max(dz.abs()), dz, dx));
        let occupied: HashSet<_> = player
            .loaded_chunks
            .iter()
            .chain(&pending)
            .copied()
            .collect();
        pending.extend(
            wanted
                .into_iter()
                .map(|(dx, dz)| (x.wrapping_add(dx), z.wrapping_add(dz)))
                .filter(|k| !occupied.contains(k)),
        );
        let unloads: Vec<_> = player
            .loaded_chunks
            .iter()
            .copied()
            .filter(|&p| !visible(p))
            .collect();
        assert_eq!(player.enqueue_chunks_around(center), unloads);
        assert!(player.pending_chunks.iter().copied().eq(pending));
        assert_eq!(
            player.loaded_chunks.len() + player.pending_chunks.len(),
            (2 * radius + 1).pow(2) as usize
        );
        for _ in 0..16 {
            let Some(key) = player.pending_chunks.pop_front() else {
                break;
            };
            assert!(player.loaded_chunks.insert(key));
        }
    }
}

#[test]
fn lighting_scratch_resets_between_heights_materials_and_dimensions() {
    let mut scratch = RelightScratch::default();
    let mut column = ChunkColumnData::new(0, 0);
    column.set_block(0, 255, 0, 89 << 4);
    column.recompute_lighting_in(true, &mut scratch);
    assert_eq!(column.get_block_light(0, 255, 0), 15);

    // One layer of water above an empty section. Full sunlight loses
    // water opacity at the surface and one more level per air block below.
    let mut pool = ChunkColumnData::new(0, 0);
    for z in 0..16 {
        for x in 0..16 {
            pool.set_block(x, 32, z, 9 << 4);
        }
    }
    pool.recompute_lighting_in(true, &mut scratch);
    assert_eq!(pool.get_sky_light(8, 33, 8), 15);
    assert_eq!(pool.get_sky_light(8, 32, 8), 12);
    assert_eq!(pool.get_sky_light(8, 31, 8), 11);
    pool.recompute_lighting_in(false, &mut scratch);
    assert!(pool.sections.iter().flatten().all(|s| {
        s.sky_light
            .iter()
            .chain(s.block_light.iter())
            .all(|&b| b == 0)
    }));

    // A uniform, emissive section must still seed block-light propagation.
    let mut glow = ChunkColumnData::new(0, 0);
    for y in 0..16 {
        for z in 0..16 {
            for x in 0..16 {
                glow.set_block(x, y, z, 89 << 4);
            }
        }
    }
    glow.recompute_lighting_in(false, &mut scratch);
    assert_eq!(glow.get_block_light(4, 16, 5), 14);
}

#[test]
fn changing_torches_crosses_chunk_and_section_edges_and_clears_old_light() {
    let mut world = flat_world();
    for dim in [0, -1] {
        let map = dim_chunks_mut(&mut world, dim);
        map.clear();
        for x in [-1, 0] {
            let mut chunk = ChunkColumnData::new(x, 0);
            chunk.set_block(4, 0, 4, 1 << 4);
            map.insert((x, 0), chunk);
        }
        for y in [15, 16, 255] {
            for id in [50, 0] {
                dim_chunks_mut(&mut world, dim)
                    .get_mut(&(-1, 0))
                    .unwrap()
                    .set_block(15, y, 4, id << 4);
                world.dirty_light_chunks.insert((dim, -1, 0));
                world.flush_dirty_light_chunks();
                assert_eq!(
                    dim_chunks(&world, dim)[&(0, 0)].get_block_light(0, y, 4),
                    if id == 50 { 13 } else { 0 }
                );
                assert!(world.dirty_light_chunks.is_empty());
            }
        }
    }
}
