use valkyria_core::ChunkPos;
use valkyria_world::ClientWorld;

/// A camera-local summary of 4x4 horizontal cells. Each bit describes one Y
/// level. Only fully transparent corridors can skip the exact ray traversal.
#[derive(Default)]
pub(in crate::session) struct TagAirGrid {
    origin: [i32; 3],
    world: (usize, u64, usize),
    cells: Vec<(u32, u32)>,
}

impl TagAirGrid {
    pub(in crate::session) fn prepare(&mut self, world: &ClientWorld, eye: [i32; 3]) {
        let version = (
            world as *const ClientWorld as usize,
            world.content_version,
            world.chunks.len(),
        );
        let x = eye[0] >> 2;
        let z = eye[2] >> 2;
        if self.world != version
            || x.abs_diff(self.origin[0] + 8) > 2
            || z.abs_diff(self.origin[2] + 8) > 2
            || eye[1].abs_diff(self.origin[1] + 16) > 5
        {
            self.world = version;
            self.origin = [x - 8, eye[1].clamp(0, 255) - 16, z - 8];
            self.cells.clear();
            self.cells.resize(256, (0, 0));
        }
    }

    pub(in crate::session) fn clear(
        &mut self,
        world: &ClientWorld,
        eye: [i32; 3],
        end: [i32; 3],
    ) -> bool {
        let x = (eye[0] >> 2) - self.origin[0];
        let z = (eye[2] >> 2) - self.origin[2];
        let tx = (end[0] >> 2) - self.origin[0];
        let tz = (end[2] >> 2) - self.origin[2];
        let y0 = eye[1].min(end[1]);
        let y1 = eye[1].max(end[1]);
        if !(0..16).contains(&tx)
            || !(0..16).contains(&tz)
            || y0 < self.origin[1]
            || y1 >= self.origin[1] + 32
        {
            return false;
        }
        let mask = (u32::MAX << (y0 - self.origin[1])) & (u32::MAX >> (self.origin[1] + 31 - y1));
        for iz in z.min(tz)..=z.max(tz) {
            for ix in x.min(tx)..=x.max(tx) {
                let (empty, blocked) = &mut self.cells[(iz * 16 + ix) as usize];
                let mut missing = mask & !*empty;
                if missing == 0 {
                    continue;
                }
                if *blocked & mask != 0 {
                    return false;
                }
                let wx = self.origin[0] + ix;
                let wz = self.origin[2] + iz;
                if let Some(column) = world.chunks.get(&ChunkPos::new(wx >> 2, wz >> 2)) {
                    let offset = (((wz & 3) << 6) + ((wx & 3) << 2)) as usize;
                    while missing != 0 {
                        let shift = missing.trailing_zeros();
                        let bit = 1u32 << shift;
                        missing &= missing - 1;
                        let y = (self.origin[1] + shift as i32) as usize;
                        if y < 256
                            && let Some(section) = &column.sections[y >> 4]
                        {
                            for row in 0..4 {
                                let start = ((y & 15) << 8) + offset + row * 16;
                                if section.states[start..start + 4]
                                    .iter()
                                    .any(|&v| v != 0 && valkyria_world::block_props(v).opaque)
                                {
                                    *blocked |= bit;
                                    return false;
                                }
                            }
                        }
                        *empty |= bit;
                    }
                } else {
                    *empty = u32::MAX;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use valkyria_world::blocks;

    #[test]
    fn only_empty_boxes_short_circuit_nametag_rays() {
        let mut world = ClientWorld::new();
        let mut grid = TagAirGrid::default();
        for y in [0, 15, 64, 250] {
            for x in [-17, -1, 0, 15, 32] {
                let from = [x - 3, y, -5];
                let end = [x + 5, y + 3, 5];
                grid.prepare(&world, from);
                assert!(grid.clear(&world, from, end));
                world.set_block(x, y + 1, 0, blocks::STONE);
                grid.prepare(&world, from);
                assert!(!grid.clear(&world, from, end));
                world.apply_block_change(x, y + 1, 0, blocks::AIR);
                grid.prepare(&world, end);
                assert!(grid.clear(&world, end, from));
                // Rays leaving the camera-local grid use the original DDA.
                assert!(!grid.clear(&world, end, [x + 100, y, 0]));
                assert!(!grid.clear(&world, end, [x, y + 64, 0]));
            }
        }
    }

    #[test]
    fn successful_empty_checks_cover_every_voxel() {
        let mut world = ClientWorld::new();
        let mut grid = TagAirGrid::default();
        for i in 0..64 {
            world.set_block(
                (i * 19 % 51) - 25,
                55 + i * 11 % 21,
                (i * 29 % 53) - 26,
                blocks::STONE,
            );
        }
        let mut successful = 0;
        for i in 0..350 {
            let from = [(i * 13 % 15) - 7, 62 + i % 6, (i * 5 % 17) - 8];
            let end = [(i * 11 % 43) - 21, 54 + i * 3 % 24, (i * 17 % 49) - 24];
            grid.prepare(&world, from);
            if !grid.clear(&world, from, end) {
                continue;
            }
            successful += 1;
            for x in from[0].min(end[0])..=from[0].max(end[0]) {
                for y in from[1].min(end[1])..=from[1].max(end[1]) {
                    for z in from[2].min(end[2])..=from[2].max(end[2]) {
                        assert!(!valkyria_world::block_props(world.get_block(x, y, z)).opaque);
                    }
                }
            }
        }
        assert!(successful > 10);
    }
}
