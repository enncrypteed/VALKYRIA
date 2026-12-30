//! Voxel traversal and face intersections shared by item and explosion rays.

use crate::projectiles_and_items::BlockFace;
use valkyria_core::jmath::floor_double;

type Point = [f64; 3];

/// Visit the initial cell and up to 201 boundary crossings in vanilla order.
/// The visitor receives the start of the remaining ray in world coordinates.
pub(crate) fn trace<T>(
    mut start: Point,
    end: Point,
    mut visit: impl FnMut([i32; 3], Point) -> Option<T>,
) -> Option<T> {
    if start.into_iter().chain(end).any(f64::is_nan) {
        return None;
    }
    let goal = end.map(floor_double);
    let mut cell = start.map(floor_double);
    if let Some(hit) = visit(cell, start) {
        return Some(hit);
    }

    for _ in 0..=200 {
        if cell == goal || start.into_iter().any(f64::is_nan) {
            break;
        }

        let delta = difference(end, start);
        let mut plane = [999.0; 3];
        let mut t = [999.0; 3];
        for axis in 0..3 {
            if goal[axis] != cell[axis] {
                let forward = goal[axis] > cell[axis];
                plane[axis] = cell[axis] as f64 + if forward { 1.0 } else { 0.0 };
                t[axis] = (plane[axis] - start[axis]) / delta[axis];
                // Java's comparison with -0.0 also catches positive zero.
                if t[axis] == 0.0 {
                    t[axis] = -1.0e-4;
                }
            }
        }

        // At an edge or corner the last tied axis wins.
        let axis = if t[0] < t[1] && t[0] < t[2] {
            0
        } else if t[1] < t[2] {
            1
        } else {
            2
        };
        let backwards = goal[axis] <= cell[axis];
        start = point_at(start, delta, t[axis]);
        start[axis] = plane[axis];
        cell = start.map(floor_double);
        cell[axis] -= i32::from(backwards);
        if let Some(hit) = visit(cell, start) {
            return Some(hit);
        }
    }
    None
}

fn difference(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}

fn point_at(start: Point, delta: Point, t: f64) -> Point {
    std::array::from_fn(|i| start[i] + delta[i] * t)
}

/// Keep west/east, down/up, north/south order for equally distant hits.
pub(crate) fn intersections(
    start: Point,
    end: Point,
    min: Point,
    max: Point,
    min_delta_squared: f64,
) -> impl Iterator<Item = (Point, BlockFace)> {
    let delta = difference(end, start);
    [
        (0, min[0], BlockFace::West),
        (0, max[0], BlockFace::East),
        (1, min[1], BlockFace::Down),
        (1, max[1], BlockFace::Up),
        (2, min[2], BlockFace::North),
        (2, max[2], BlockFace::South),
    ].into_iter().filter_map(move |(axis, plane, face)| {
        let d = delta[axis];
        if d * d < min_delta_squared {
            return None;
        }
        let t = (plane - start[axis]) / d;
        if !(0.0..=1.0).contains(&t) {
            return None;
        }
        let hit = point_at(start, delta, t);
        let inside = (0..3).all(|i| i == axis || (min[i]..=max[i]).contains(&hit[i]));
        inside.then_some((hit, face))
    })
}
