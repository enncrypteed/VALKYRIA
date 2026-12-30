//! Ordinary animals are a decoration of a fresh Overworld population window.
//! Only commit the part of a group belonging to the requested storage column.
use super::{OverworldGenerator, Patch, WorldGenRng};
use crate::interactions::is_material_blocks_movement;
use crate::mechanics::spawning::{NaturalSpawnCandidate, biome_passive_spawns, is_valid_spawn_ground_block};
use crate::block_props;

impl Patch<'_> {
    fn animal_floor(&self, x: i32, z: i32) -> Option<i32> {
        let ground = (0..self.max_height()).rev().find(|&y| {
            let state = self.get(x, y, z);
            is_material_blocks_movement(state) && !matches!(state >> 4, 18 | 161)
        })?;
        let y = ground + 1;
        if y >= 255 || !is_valid_spawn_ground_block(self.get(x, ground, z)) {
            return None;
        }
        let feet = self.get(x, y, z);
        (!matches!(feet >> 4, 8..=11)
            && !block_props(feet).opaque
            && !block_props(self.get(x, y + 1, z)).opaque).then_some(y)
    }

    pub(super) fn animals(&mut self, mut rng: WorldGenRng, biome: u8) {
        let table = biome_passive_spawns(biome);
        if table.is_empty() || rng.next_f32() >= 0.1 {
            return;
        }
        let origin = self.input[0].chunk.pos;
        // Species selection uses a different stream from group count and placement.
        // Derive it locally so replaying a neighbour on another worker is stable.
        let mut species = WorldGenRng::new(self.g.seed ^ rng.raw_state() as i64);
        let total = table.iter().map(|&(_, w)| w).sum::<u32>();
        loop {
            let mut draw = species.next_int(total as i32);
            let &(kind, _) = table.iter().find(|&&(_, weight)| {
                draw -= weight as i32;
                draw < 0
            }).unwrap();
            let (min, range) = match kind {
                101 => (3, 1), // rabbits
                100 => (2, 5), // horses
                96 => (4, 5),  // mooshrooms
                _ => (4, 1),
            };
            // Even fixed-size groups consume nextInt(1).
            let size = min + rng.next_int(range);
            let (start_x, start_z) = (8 + rng.next_int(16), 8 + rng.next_int(16));
            let (mut x, mut z) = (start_x, start_z);
            for _ in 0..size {
                for _ in 0..4 {
                    let floor = self.animal_floor(x, z);
                    if let Some(y) = floor {
                        let yaw = rng.next_f32() * 360.;
                        self.animals.push((NaturalSpawnCandidate {
                            mob_type: kind,
                            x: f64::from(origin.x * 16 + x) + 0.5,
                            y: f64::from(y),
                            z: f64::from(origin.z * 16 + z) + 0.5,
                        }, yaw));
                    }
                    x += rng.next_int(5) - rng.next_int(5);
                    z += rng.next_int(5) - rng.next_int(5);
                    while !(8..24).contains(&x) || !(8..24).contains(&z) {
                        x = start_x + rng.next_int(5) - rng.next_int(5);
                        z = start_z + rng.next_int(5) - rng.next_int(5);
                    }
                    if floor.is_some() {
                        break;
                    }
                }
            }
            if rng.next_f32() >= 0.1 {
                break;
            }
        }
    }
}

impl OverworldGenerator {
    /// Returns the land animals and yaw angles planned for this newly generated column.
    pub fn initial_animals(&self, cx: i32, cz: i32) -> Vec<(NaturalSpawnCandidate, f32)> {
        let mut animals = Vec::new();
        for pz in cz - 1..=cz {
            for px in cx - 1..=cx {
                let plan = self.feature_window(px, pz);
                animals.extend(plan.animals.iter().copied().filter(|(a, _)| {
                    (a.x.floor() as i32 >> 4, a.z.floor() as i32 >> 4) == (cx, cz)
                }));
            }
        }
        animals
    }
}
