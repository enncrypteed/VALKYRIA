//! Cardinal directions shared by placement, block state decoding and redstone.
use valkyria_core::{BlockPos, Face};

/// Opposite cardinal face (`EnumFacing.getOpposite()`).
#[inline]
pub const fn opposite_face(face: Face) -> Face {
    match face {
        Face::Down => Face::Up,
        Face::Up => Face::Down,
        Face::North => Face::South,
        Face::South => Face::North,
        Face::West => Face::East,
        Face::East => Face::West,
    }
}

/// Clockwise rotation around +Y (`EnumFacing.rotateY()`: N -> E -> S -> W -> N).
#[inline]
pub const fn rotate_y_cw(face: Face) -> Face {
    match face {
        Face::North => Face::East,
        Face::East => Face::South,
        Face::South => Face::West,
        Face::West => Face::North,
        other => other,
    }
}

/// Counter-clockwise rotation around +Y (`EnumFacing.rotateYCCW()`: N -> W -> S -> E -> N).
#[inline]
pub const fn rotate_y_ccw(face: Face) -> Face {
    match face {
        Face::North => Face::West,
        Face::West => Face::South,
        Face::South => Face::East,
        Face::East => Face::North,
        other => other,
    }
}

/// `EnumFacing.getHorizontalIndex()` (`South=0, West=1, North=2, East=3`).
#[inline]
pub const fn horizontal_index(face: Face) -> u8 {
    match face {
        Face::South => 0,
        Face::West => 1,
        Face::North => 2,
        Face::East => 3,
        _ => 0,
    }
}

/// `EnumFacing.getHorizontal(int)` (`0=South, 1=West, 2=North, 3=East`).
#[inline]
pub const fn face_from_horizontal_index(idx: u8) -> Face {
    match idx & 3 {
        0 => Face::South,
        1 => Face::West,
        2 => Face::North,
        _ => Face::East,
    }
}

/// Offset a `BlockPos` by one block in direction `face`.
#[inline]
pub const fn offset_pos(pos: BlockPos, face: Face) -> BlockPos {
    offset_pos_n(pos, face, 1)
}

/// Offset a `BlockPos` by `n` blocks in direction `face` (`BlockPos.offset(EnumFacing, int)`).
#[inline]
pub const fn offset_pos_n(pos: BlockPos, face: Face, n: i32) -> BlockPos {
    let [dx, dy, dz] = face.normal();
    BlockPos::new(pos.x + dx * n, pos.y + dy * n, pos.z + dz * n)
}

#[test]
fn horizontal_metadata_and_rotations_agree() {
    for index in 0..=u8::MAX {
        let face = face_from_horizontal_index(index);
        assert_eq!(horizontal_index(face), index & 3);
        assert_eq!(rotate_y_ccw(rotate_y_cw(face)), face);
        assert_eq!(rotate_y_cw(rotate_y_cw(face)), opposite_face(face));
    }
}
