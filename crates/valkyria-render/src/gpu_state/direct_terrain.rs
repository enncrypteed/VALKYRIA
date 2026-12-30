//! Draw packed terrain in order on wgpu adapters without multi-draw indirect.
//! Each instance covers a run of up to 32 adjacent quads in one storage slab.
//! Its second word carries exactly the chunk address of the original draw.
//! DX12 therefore never needs to recover an indirect first-instance offset.

use super::{DrawIndexedIndirectArgs, GpuState};
use crate::gpu_buffers::DynamicBuffer;

const MAX_RUN: u32 = 32;
const LENGTH_SHIFT: u32 = 27;

#[derive(Clone, Copy, Default)]
struct Batch {
    start: u32,
    end: u32,
    step: u32,
}

#[derive(Default)]
pub(super) struct DirectTerrain {
    spans: Vec<[u32; 2]>,
    // Indexed by the first command in each material/slab range. Legacy
    // ranges are still encoded by the ordinary indexed path.
    ranges: Vec<Batch>,
}

impl DirectTerrain {
    fn begin(&mut self, commands: usize) {
        self.spans.clear();
        self.ranges.resize(commands, Batch::default());
    }

    fn append(&mut self, commands: &[DrawIndexedIndirectArgs], offset: u64, count: u32) {
        if count == 0 {
            return;
        }
        let start = offset as usize / size_of::<DrawIndexedIndirectArgs>();
        let commands = &commands[start..start + count as usize];
        let first = self.spans.len() as u32;

        // A sparse run of plants or water can contain just one quad. Limit
        // padded slots to at most 1/8 of the real quads across this batch.
        let total: usize = commands
            .iter()
            .map(|cmd| (cmd.index_count / 6) as usize)
            .sum();
        let step = (1 + total / (commands.len() * 8)).min(MAX_RUN as usize) as u32;
        self.spans.reserve(total / step as usize + commands.len());
        for cmd in commands {
            debug_assert_eq!(cmd.first_index, 0);
            debug_assert_eq!(cmd.instance_count, 1);
            debug_assert_eq!(cmd.index_count % 6, 0);
            debug_assert!(cmd.base_vertex >= 0 && cmd.base_vertex % 4 == 0);
            let mut base = cmd.base_vertex as u32 / 4;
            let mut left = cmd.index_count / 6;
            // Each 16-byte quad belongs to a single storage binding. The
            // renderer requests at most 128 MiB per binding (2^23 quads).
            debug_assert!(base + left <= 1 << LENGTH_SHIFT);
            while left != 0 {
                let n = left.min(step);
                self.spans
                    .push([base | ((n - 1) << LENGTH_SHIFT), cmd.first_instance]);
                base += n;
                left -= n;
            }
        }
        self.ranges[start] = Batch {
            start: first,
            end: self.spans.len() as u32,
            step,
        };
    }

    pub(super) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, buf: &DynamicBuffer, offset: u64) {
        let start = offset as usize / size_of::<DrawIndexedIndirectArgs>();
        let batch = self.ranges[start];
        if batch.start == batch.end {
            return;
        }
        let bytes = size_of::<[u32; 2]>() as u64;
        pass.set_vertex_buffer(
            0,
            buf.buf
                .slice(batch.start as u64 * bytes..batch.end as u64 * bytes),
        );
        pass.draw_indexed(0..batch.step * 6, 0, 0..batch.end - batch.start);
    }
}

impl GpuState {
    pub(super) fn upload_direct_terrain(&mut self) {
        let batch = &mut self.direct_terrain;
        batch.begin(self.indirect_cpu.len());
        for slabs in [
            &self.greedy_solid_slab_draws,
            &self.greedy_solid_far_slab_draws,
            &self.greedy_cutout_slab_draws,
            &self.greedy_cutout_far_slab_draws,
        ] {
            for &(_, offset, count) in slabs {
                batch.append(&self.indirect_cpu, offset, count);
            }
        }
        for &(_, offset, count, _) in &self.greedy_trans_slab_draws {
            batch.append(&self.indirect_cpu, offset, count);
        }
        if !batch.spans.is_empty() {
            self.buffers.indirect.write(
                &self.device,
                &self.frame_writes,
                bytemuck::cast_slice(&batch.spans),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu_buffers::SHARED_QUAD_IBUF_MAX_QUADS;

    #[test]
    fn direct_batches_preserve_address_order_and_partial_runs() {
        let mut batch = DirectTerrain::default();
        for scale in [1, 2, 5, 8, 24, 32, 63, 173, 255, 512, 16_383, 1] {
            let commands: Vec<_> = (0..89u32)
                .map(|i| DrawIndexedIndirectArgs {
                    first_index: 0,
                    instance_count: 1,
                    index_count: (1 + (i * 131 + scale - 1) % scale)
                        .min(SHARED_QUAD_IBUF_MAX_QUADS)
                        * 6,
                    base_vertex: ((1 << LENGTH_SHIFT) - 16_384 - i) as i32 * 4,
                    first_instance: i.wrapping_mul(2_654_435_761),
                })
                .collect();
            batch.begin(commands.len());
            for (base, count) in [(25, 64), (1, 1), (3, 21)] {
                batch.append(
                    &commands,
                    (base * size_of::<DrawIndexedIndirectArgs>()) as u64,
                    count as u32,
                );
                let current = batch.ranges[base];
                let packed = &batch.spans[current.start as usize..current.end as usize];
                let expected = commands[base..base + count].iter().flat_map(|cmd| {
                    let start = cmd.base_vertex as u32 / 4;
                    (0..cmd.index_count / 6).map(move |off| (start + off, cmd.first_instance))
                });
                let reconstructed = packed.iter().flat_map(|&[word, chunk]| {
                    let len = (word >> LENGTH_SHIFT) + 1;
                    assert!(len <= current.step && current.step <= MAX_RUN);
                    (0..len).map(move |i| ((word & 0x07ff_ffff) + i, chunk))
                });
                let len = expected.clone().count();
                assert!(packed.len() * current.step as usize <= len + len / 8);
                assert!(expected.eq(reconstructed));
            }
        }
    }
}
