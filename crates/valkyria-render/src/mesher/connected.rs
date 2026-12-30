use valkyria_assets::{AtlasTile, BlockAtlas};
use valkyria_core::Face;

use valkyria_assets::pack_rules::ctm_slot as slot;
fn connections(face: Face, same: impl Fn(isize) -> bool) -> u8 {
    // Mesher section padding includes one neighboring block on every side.
    let (left, down) = match face {
        Face::South => (-1, -324),
        Face::North => (1, -324),
        Face::East => (18, -324),
        Face::West => (-18, -324),
        Face::Up => (-1, 18),
        Face::Down => (-1, -18),
    };
    let offsets = [left, down, -left, -down];
    let mut mask = 0u8;
    for i in 0..4 {
        if same(offsets[i]) {
            mask |= 1 << (2 * i);
        }
    }
    for i in 0..4 {
        let j = (i + 1) % 4;
        if mask & (1 << (2 * i)) != 0 && mask & (1 << (2 * j)) != 0 && same(offsets[i] + offsets[j])
        {
            mask |= 2 << (2 * i);
        }
    }
    mask
}

#[inline]
pub(super) fn connected(
    atlas: &BlockAtlas,
    tile: AtlasTile,
    states: &[u16],
    index: usize,
    face: Face,
) -> AtlasTile {
    if atlas.rules.connected.is_empty() {
        return tile;
    }
    let Some(tiles) = atlas.rules.connected.get(&tile.tile_index) else {
        return tile;
    };
    if tiles.len() == 1 {
        return tiles[0];
    }
    let mask = connections(face, |d| {
        states[(index as isize + d) as usize] == states[index]
    });
    let n = if tiles.len() == 4 {
        match mask & 17 {
            0 => 3,
            1 => 0,
            16 => 2,
            _ => 1,
        }
    } else {
        slot(mask)
    };
    tiles.get(n).copied().unwrap_or(tile)
}

#[test]
fn connected_masks_cover_all_tiles_and_ignore_isolated_corners() {
    let mut seen = [false; 47];
    for n in 0..256 {
        let dirs = [-1, -325, -324, -323, 1, 325, 324, 323];
        let mask = connections(Face::South, |d| {
            n & (1 << dirs.iter().position(|&x| x == d).unwrap()) != 0
        });
        seen[slot(mask)] = true;
    }
    assert!(seen.into_iter().all(|v| v));
    assert_eq!(connections(Face::Up, |_| true), 255);
    assert_eq!(connections(Face::South, |d| d == 325), 0);
}
