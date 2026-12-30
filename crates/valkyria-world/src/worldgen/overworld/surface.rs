//! Overworld biome surfaces. Mesa uses its own strata. Other biomes
//! share the stone, filler and bedrock rules for each vertical column.

use super::OverworldGenerator;
use crate::{ChunkColumn, SECTIONS_PER_CHUNK, blocks};
use crate::worldgen::biomes::{self, BiomeInfo, biome_info};
use crate::worldgen::{carvers::SurfaceTops, gen_blocks, noise::WorldGenRng};

impl OverworldGenerator {
    pub(in crate::worldgen) fn replace_blocks_for_biome(
        &self,
        chunk_x: i32,
        chunk_z: i32,
        rng: &mut WorldGenRng,
        chunk: &mut ChunkColumn,
    ) -> SurfaceTops {
        // ChunkProviderGenerate.replaceBlocksForBiome iterates Z then X.
        // BiomeGenHills, BiomeGenTaiga and Savanna.Mutated overwrite the
        // biome instance's topBlock. Both later carvers read the last value.
        // Keep it local to this chunk so parallel generation is deterministic.
        let mut tops = [None; 256];
        let scale = 0.03125;
        let mut stone_noise = [0.0f64; 256];
        self.surface_noise.get_region_into(
            &mut stone_noise,
            (chunk_x * 16) as f64,
            (chunk_z * 16) as f64,
            16,
            16,
            scale * 2.0,
            scale * 2.0,
            1.0,
        );
        let sea_level = self.settings.sea_level as i32;
        let max_sy = (0..SECTIONS_PER_CHUNK)
            .rev()
            .find(|&sy| chunk.sections[sy].is_some())
            .unwrap_or(0);

        // Vanilla Mojang quirk (`ChunkProviderGenerate.java:153`): `genTerrainBlocks` receives
        // `arg_x = chunk_x * 16 + lz` and `arg_z = chunk_z * 16 + lx`, then indexes `ChunkPrimer`
        // as `(arg_z & 15, y, arg_x & 15) == (lx, y, lz)`, while Swamp noise, Mesa clay bands,
        // and `getFloatTemperature` evaluate directly at `(arg_x, arg_z)`.
        for lz in 0..16usize {
            for lx in 0..16usize {
                let biome_id = chunk.biomes[(lz << 4) | lx];
                let base_biome_id = biomes::terrain_base_id(biome_id);
                let biome = biome_info(biome_id);
                let noise_val = stone_noise[lx + lz * 16];
                let arg_x = chunk_x * 16 + lz as i32;
                let arg_z = chunk_z * 16 + lx as i32;

                // Vanilla `BiomeGenMesa.genTerrainBlocks` terracotta strata + red sand surface + Bryce spires (`165`).
                if matches!(
                    base_biome_id,
                    biomes::MESA | biomes::MESA_PLATEAU | biomes::MESA_PLATEAU_F
                ) {
                    let mut bryce_height = 0.0f64;
                    if biome_id == biomes::MESA_BRYCE {
                        // `BiomeGenMesa.java:72-86` Bryce pillar height calculation
                        // (un-swaps `arg_x`/`arg_z` back to true `(world_x, world_z)`).
                        let bx = (arg_x & !15) + (arg_z & 15);
                        let bz = (arg_z & !15) + (arg_x & 15);
                        let pillar = noise_val.abs().min(
                            self.mesa_pillar_noise
                                .sample_2d(bx as f64 * 0.25, bz as f64 * 0.25),
                        );
                        if pillar > 0.0 {
                            let roof_scale = 0.001953125; // 1.0 / 512.0
                            let roof = self
                                .mesa_pillar_roof_noise
                                .sample_2d(bx as f64 * roof_scale, bz as f64 * roof_scale)
                                .abs();
                            bryce_height = pillar * pillar * 2.5;
                            let max_h = (roof * 50.0).ceil() + 14.0;
                            if bryce_height > max_h {
                                bryce_height = max_h;
                            }
                            bryce_height += 64.0;
                        }
                    }

                    let is_wooded = base_biome_id == biomes::MESA_PLATEAU_F;
                    let surface_depth = (noise_val / 3.0 + 3.0 + rng.next_f64() * 0.25) as i32;
                    let cos_band = (noise_val / 3.0 * std::f64::consts::PI).cos() > 0.0;
                    let mut remaining_depth: i32 = -1;
                    let mut placed_red_sand = false;
                    let mut mesa_filler = gen_blocks::STAINED_CLAY_WHITE;

                    for y in (0..=255usize).rev() {
                        let yi = y as i32;
                        if chunk.get_block(lx, y, lz) == blocks::AIR && yi < bryce_height as i32 {
                            chunk.set_block(lx, y, lz, blocks::STONE);
                        }
                        if yi <= rng.next_int(5) {
                            chunk.set_block(lx, y, lz, blocks::BEDROCK);
                        } else {
                            let existing = chunk.get_block(lx, y, lz);
                            if existing == blocks::AIR {
                                remaining_depth = -1;
                            } else if existing == blocks::STONE {
                                if remaining_depth == -1 {
                                    placed_red_sand = false;
                                    if surface_depth <= 0 {
                                        mesa_filler = blocks::STONE;
                                    } else if yi >= sea_level - 4 && yi <= sea_level + 1 {
                                        mesa_filler = gen_blocks::STAINED_CLAY_WHITE;
                                    }
                                    remaining_depth = surface_depth + (yi - sea_level).max(0);
                                    if yi >= sea_level - 1 {
                                        if is_wooded && yi > 86 + surface_depth * 2 {
                                            let top = if cos_band {
                                                gen_blocks::COARSE_DIRT
                                            } else {
                                                gen_blocks::GRASS
                                            };
                                            chunk.set_block(lx, y, lz, top);
                                        } else if yi > sea_level + 3 + surface_depth {
                                            let clay = if !(64..=127).contains(&y) {
                                                gen_blocks::STAINED_CLAY_ORANGE
                                            } else if cos_band {
                                                gen_blocks::HARDENED_CLAY
                                            } else {
                                                self.mesa_clay_band_at(arg_x, y, arg_z)
                                            };
                                            chunk.set_block(lx, y, lz, clay);
                                        } else {
                                            chunk.set_block(lx, y, lz, gen_blocks::RED_SAND);
                                            placed_red_sand = true;
                                        }
                                    } else {
                                        let below_sea = if blocks::block_id(mesa_filler) == 159 {
                                            gen_blocks::STAINED_CLAY_ORANGE
                                        } else {
                                            mesa_filler
                                        };
                                        chunk.set_block(lx, y, lz, below_sea);
                                    }
                                } else if remaining_depth > 0 {
                                    remaining_depth -= 1;
                                    if placed_red_sand {
                                        chunk.set_block(lx, y, lz, gen_blocks::STAINED_CLAY_ORANGE);
                                    } else {
                                        chunk.set_block(
                                            lx,
                                            y,
                                            lz,
                                            self.mesa_clay_band_at(arg_x, y, arg_z),
                                        );
                                    }
                                }
                            }
                        }
                    }
                    continue;
                }

                // BiomeGenSwamp surface water + lily pad puddles at y = 62
                // (`BiomeGenSwamp.java:42`: uses un-swapped `var4, var5` == `arg_x, arg_z`).
                if base_biome_id == biomes::SWAMPLAND {
                    let swamp_noise = self
                        .grass_color_noise
                        .sample_2d((arg_x as f64) * 0.25, (arg_z as f64) * 0.25);
                    if swamp_noise > 0.0 {
                        for y in (0..=255usize).rev() {
                            let block_state = chunk.get_block(lx, y, lz);
                            if block_state != blocks::AIR {
                                if y == 62 && block_state != blocks::WATER {
                                    chunk.set_block(lx, y, lz, blocks::WATER);
                                    if swamp_noise < 0.12 {
                                        chunk.set_block(lx, y + 1, lz, gen_blocks::WATERLILY);
                                    }
                                }
                                break;
                            }
                        }
                    }
                }

                let (base_top, base_filler) = biome.surface_for_noise(noise_val);
                tops[biome_id as usize] = Some(base_top);
                let depth = (noise_val / 3.0 + 3.0 + rng.next_f64() * 0.25) as i32;
                let mut column = SurfaceColumn {
                    generator: self,
                    biome,
                    arg_x,
                    arg_z,
                    sea_level,
                    base_top,
                    base_filler,
                    top: Some(base_top),
                    filler: base_filler,
                    depth,
                    remaining: -1,
                };
                column.apply(chunk, lx, lz, max_sy, rng);
            }
        }
        tops
    }
}

/// Surface materials persist across section boundaries. Air resets the
/// depth counter, but only a new beach restores the biome's original pair.
struct SurfaceColumn<'a> {
    generator: &'a OverworldGenerator,
    biome: BiomeInfo,
    arg_x: i32,
    arg_z: i32,
    sea_level: i32,
    base_top: u16,
    base_filler: u16,
    top: Option<u16>,
    filler: u16,
    depth: i32,
    remaining: i32,
}

impl SurfaceColumn<'_> {
    /// Decide what replaces exposed stone and each subsequent filler block.
    /// None leaves the current block and the section's non-air count untouched.
    fn replacement(&mut self, current: u16, y: usize, rng: &mut WorldGenRng) -> Option<u16> {
        if current == blocks::AIR {
            self.remaining = -1;
        }
        if current != blocks::STONE {
            return None;
        }
        let yi = y as i32;
        if self.remaining == -1 {
            if self.depth <= 0 {
                self.top = None;
                self.filler = blocks::STONE;
            } else if yi >= self.sea_level - 4 && yi <= self.sea_level + 1 {
                self.top = Some(self.base_top);
                self.filler = self.base_filler;
            }
            if yi < self.sea_level && self.top.is_none() {
                let t = self.generator.float_temperature(self.biome, self.arg_x, y, self.arg_z);
                self.top = Some(if t < 0.15 { gen_blocks::ICE } else { blocks::WATER });
            }
            self.remaining = self.depth;
            let block = if yi >= self.sea_level - 1 {
                self.top.unwrap_or(blocks::AIR)
            } else if yi < self.sea_level - 7 - self.depth {
                self.top = None;
                self.filler = blocks::STONE;
                gen_blocks::GRAVEL
            } else {
                self.filler
            };
            return Some(block);
        }

        if self.remaining <= 0 {
            return None;
        }
        self.remaining -= 1;
        let block = self.filler;
        if self.remaining == 0 && matches!(block, gen_blocks::SAND | gen_blocks::RED_SAND) {
            // The final sand block stays sand. Only subsequent layers use sandstone.
            self.remaining = rng.next_int(4) + (yi - 63).max(0);
            self.filler = if block == gen_blocks::RED_SAND {
                gen_blocks::RED_SANDSTONE
            } else {
                gen_blocks::SANDSTONE
            };
        }
        Some(block)
    }

    fn apply(&mut self, chunk: &mut ChunkColumn, lx: usize, lz: usize, max_sy: usize, rng: &mut WorldGenRng) {
        let xz = (lz << 4) | lx;
        // Only sand can consume a sandstone draw between bedrock rolls.
        // On other terrain the entire bedrock sequence can be read up front.
        let sand = matches!(self.base_filler, gen_blocks::SAND | gen_blocks::RED_SAND);
        let bedrock = if sand {
            let empty_top = (SECTIONS_PER_CHUNK - 1 - max_sy) * 16;
            if empty_top > 0 {
                rng.skip_next_int_5_n(empty_top);
            }
            None
        } else {
            rng.skip_next_int_5_n(251);
            Some(roll_bedrock(rng))
        };

        for sy in (1..=max_sy).rev() {
            let Some(section) = chunk.sections[sy].as_mut() else {
                if sand {
                    rng.skip_next_int_5_x16();
                }
                self.remaining = -1;
                continue;
            };
            if self.remaining == 0 && section.non_air_count == 4096 {
                if sand {
                    rng.skip_next_int_5_x16();
                }
                continue;
            }
            for ly in (0..16usize).rev() {
                if sand {
                    rng.skip_next_int_5();
                }
                let index = (ly << 8) | xz;
                let y = (sy << 4) | ly;
                if let Some(block) = self.replacement(section.states[index], y, rng) {
                    section.states[index] = block;
                    if block == blocks::AIR {
                        section.non_air_count -= 1;
                    }
                }
            }
        }

        if self.remaining == 0
            && let Some(bottom) = chunk.sections[0].as_mut()
            && bottom.non_air_count == 4096
        {
            let flags = bedrock.unwrap_or_else(|| {
                rng.skip_next_int_5_x11();
                roll_bedrock(rng)
            });
            for y in (0..=4).rev() {
                if flags[y] {
                    bottom.states[(y << 8) | xz] = blocks::BEDROCK;
                }
            }
            return;
        }

        // A sparse bottom section may need allocation or non-air bookkeeping.
        for y in (0..16usize).rev() {
            let is_bedrock = match bedrock {
                Some(flags) => y <= 4 && flags[y],
                None => y as i32 <= rng.next_int(5),
            };
            if is_bedrock {
                chunk.set_block(lx, y, lz, blocks::BEDROCK);
            } else if let Some(block) = self.replacement(chunk.get_block(lx, y, lz), y, rng) {
                chunk.set_block(lx, y, lz, block);
            }
        }
    }
}

// Read y=4 down to y=0. The bottom block is guaranteed, but its roll still counts.
fn roll_bedrock(rng: &mut WorldGenRng) -> [bool; 5] {
    let mut flags = [true; 5];
    for y in (1..=4).rev() {
        flags[y] = y as i32 <= rng.next_int(5);
    }
    rng.skip_next_int_5();
    flags
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ChunkSection;
    use valkyria_core::ChunkPos;

    #[test]
    fn section_scan_matches_one_bedrock_roll_per_level() {
        let generator = OverworldGenerator::new(871);
        for filler in [gen_blocks::DIRT, gen_blocks::SAND, gen_blocks::RED_SAND] {
            for sparse in [true, false] {
                let mut chunk = ChunkColumn::new(ChunkPos::new(0, 0));
                for level in 0..=5 {
                    if sparse && level == 2 {
                        continue;
                    }
                    let mut section = ChunkSection::new_empty();
                    section.states.fill(blocks::STONE);
                    section.non_air_count = 4096;
                    chunk.sections[level] = Some(section);
                }
                if sparse {
                    // Start a second sand layer where its sandstone roll can
                    // interleave with the final bedrock draws.
                    chunk.set_block(1, 8, 2, blocks::AIR);
                }
                let make_column = || SurfaceColumn {
                    generator: &generator,
                    biome: biome_info(biomes::PLAINS),
                    arg_x: 2,
                    arg_z: 1,
                    sea_level: 5,
                    base_top: filler,
                    base_filler: filler,
                    top: Some(filler),
                    filler,
                    depth: 3,
                    remaining: -1,
                };
                let mut expected = chunk.clone();
                let mut rng = WorldGenRng::new(321);
                let mut reference_rng = rng;
                let mut reference = make_column();
                for y in (0..256usize).rev() {
                    let current = expected.get_block(1, y, 2);
                    if y as i32 <= reference_rng.next_int(5) {
                        expected.set_block(1, y, 2, blocks::BEDROCK);
                    } else if let Some(block) = reference.replacement(current, y, &mut reference_rng) {
                        expected.set_block(1, y, 2, block);
                    }
                }
                make_column().apply(&mut chunk, 1, 2, 5, &mut rng);
                assert_eq!(rng, reference_rng, "filler {filler}, sparse {sparse}");
                for y in 0..256 {
                    assert_eq!(chunk.get_block(1, y, 2), expected.get_block(1, y, 2), "y={y}");
                }
            }
        }
    }
}
