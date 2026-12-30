//! One render-thread queue for the synchronous and pipelined hosts.
//! The deadlines cover CPU staging time, not asynchronous GPU execution.
use std::collections::VecDeque;
use std::mem::size_of_val;
use std::time::{Duration, Instant};

use super::{ChunkMeshData, ChunkPos, GpuState, LivePerfCapture};
use crate::{CompletedChunkMesh, FastHashMap};

const STAGING_TIME: Duration = Duration::from_millis(1);
const STAGING_BYTES: usize = 2 * 1024 * 1024;

#[derive(Default)]
pub(super) struct ChunkBatch {
    pub reset: bool,
    pub removed: Vec<ChunkPos>,
    pub dirty: Vec<ChunkPos>,
    // Keep ownership of the worker allocation through the render handoff.
    // Moving a mesh inline copies the 24 section records at each boundary.
    #[allow(clippy::vec_box)]
    pub ready: Vec<Box<CompletedChunkMesh>>,
    // The edit cache holds the other reference for the next local remesh.
    pub immediate: Option<(ChunkPos, std::sync::Arc<ChunkMeshData>)>,
}

impl ChunkBatch {
    /// Poll in frame preparation and again just before submission. The
    /// second poll shares the same total handoff budget as the first.
    pub fn collect_ready(
        &mut self,
        world: &super::ClientWorld,
        dirty_set: &std::collections::HashSet<ChunkPos>,
        w: &mut super::ChunkMeshWorker,
        pending: usize,
        late: bool,
    ) {
        // Keep the existing frame cap for heavy batches. More small
        // meshes can travel in a single frame when the renderer is idle.
        let mut bytes = self
            .ready
            .iter()
            .map(|message| payload(&message.mesh))
            .sum::<usize>();
        let limit = if pending != 0 {
            super::MAX_DIRTY_CHUNKS_PER_FRAME
        } else {
            super::MAX_IN_FLIGHT_MESH_JOBS
        };
        let limit = if late && !self.dirty.is_empty() && !self.reset {
            // A streaming border can change again on the next frame.
            // Accelerate the first few completions while retaining the
            // normal poll for the rest, where superseded work can be skipped.
            limit.min(pending + self.ready.len() + 16)
        } else {
            limit
        };
        for outstanding in pending + self.ready.len()..limit {
            if outstanding >= super::MAX_DIRTY_CHUNKS_PER_FRAME && bytes >= STAGING_BYTES {
                break;
            }
            let Some(done) = w.try_recv_upload() else { break };
            if !world.chunks.contains_key(&done.pos) {
                self.removed.push(done.pos);
                w.remove_chunk(done.pos);
            } else if !dirty_set.contains(&done.pos) {
                bytes += payload(&done.mesh);
                self.ready.push(done);
            }
        }
    }

    pub fn push_sync(&mut self, pos: ChunkPos, mesh: ChunkMeshData) {
        self.ready.push(Box::new(CompletedChunkMesh {
            pos,
            revision: 0,
            generation: 0,
            mesh,
        }));
    }

    pub fn clear(&mut self) {
        self.reset = false;
        self.removed.clear();
        self.dirty.clear();
        self.ready.clear();
        self.immediate = None;
    }
}

// Raw input size for the CPU pressure estimate and performance counters.
fn payload(mesh: &ChunkMeshData) -> usize {
    size_of_val(mesh.opaque_verts.as_slice())
        + size_of_val(mesh.cutout_verts.as_slice())
        + size_of_val(mesh.trans_verts.as_slice())
        + size_of_val(mesh.opaque_indices.as_slice())
        + size_of_val(mesh.cutout_indices.as_slice())
        + size_of_val(mesh.trans_indices.as_slice())
        + size_of_val(mesh.greedy_opaque_quads.as_slice())
        + mesh.distant.as_ref().map_or(0, |far| far.payload())
        + size_of_val(mesh.greedy_cutout_quads.as_slice())
        + size_of_val(mesh.greedy_trans_quads.as_slice())
        + mesh.opaque_classes.len()
        + mesh.cutout_classes.len()
        + mesh.trans_classes.len()
}

// The upload arena packs every 44-byte source vertex into 16 bytes.
// Keep the full index cost even on u16 slabs and charge the material
// stream and distant UV metadata, giving a conservative transfer bound.
// Perf capture still reports the source bytes processed by the CPU.
fn transfer_bound(mesh: &ChunkMeshData, source: usize) -> usize {
    let count = mesh.opaque_verts.len() + mesh.cutout_verts.len() + mesh.trans_verts.len();
    let saved = std::mem::size_of::<crate::mesher::TerrainVertex>()
        - std::mem::size_of::<crate::gpu_buffers::GpuTerrainVertex>();
    source - count * saved
}

#[derive(Default)]
pub(super) struct PendingUploads {
    order: VecDeque<ChunkPos>,
    meshes: FastHashMap<ChunkPos, Box<CompletedChunkMesh>>,
}

impl PendingUploads {
    pub fn len(&self) -> usize {
        self.order.len()
    }

    fn merge(&mut self, batch: &mut ChunkBatch) {
        if batch.reset {
            self.order.clear();
            self.meshes.clear();
        }
        if !self.order.is_empty() {
            for pos in batch.removed.iter().chain(&batch.dirty) {
                self.meshes.remove(pos);
            }
            if let Some((pos, _)) = &batch.immediate {
                self.meshes.remove(pos);
            }
            if self.order.len() != self.meshes.len() {
                self.order.retain(|p| self.meshes.contains_key(p));
            }
        }
        for mesh in batch.ready.drain(..) {
            let pos = mesh.pos;
            if self.meshes.insert(pos, mesh).is_none() {
                self.order.push_back(pos);
            }
        }
    }

    fn drain(
        &mut self,
        mut bytes: usize,
        elapsed: impl Fn() -> Duration,
        mut upload: impl FnMut(ChunkPos, &ChunkMeshData),
    ) -> usize {
        let mut transfer = bytes;
        let mut progressed = false;
        while let Some(&pos) = self.order.front() {
            let mesh = &self.meshes[&pos].mesh;
            let size = payload(mesh);
            let staged = transfer_bound(mesh, size);
            // One mesh is indivisible. Always make forward progress, including
            // on an unusually large chunk or a frame with many local edits.
            if progressed && (transfer + staged > STAGING_BYTES || elapsed() >= STAGING_TIME) {
                break;
            }
            self.order.pop_front();
            let mesh = self.meshes.remove(&pos).unwrap();
            upload(pos, &mesh.mesh);
            bytes += size;
            transfer += staged;
            progressed = true;
        }
        bytes
    }

    pub fn apply(&mut self, gpu: &mut GpuState, batch: &mut ChunkBatch, perf: &mut LivePerfCapture) {
        if self.order.is_empty()
            && batch.ready.is_empty()
            && batch.immediate.is_none()
            && batch.removed.is_empty()
        {
            return;
        }
        let start = Instant::now();
        self.merge(batch);
        for pos in batch.removed.drain(..) {
            gpu.remove_chunk(pos);
        }
        // Never delay an edit in the player's own chunk behind distant terrain.
        let mut bytes = 0;
        if let Some((pos, mesh)) = batch.immediate.take() {
            bytes = payload(&mesh);
            gpu.upload_chunk(pos, &mesh);
        }
        // Combine only bulk DX12 uploads. Single edits, direct host writes
        // and Vulkan staging keep their existing paths.
        let combine = self.order.len() > 1 && gpu.batch_terrain_uploads;
        if combine {
            gpu.terrain_arena.vertex_writes.begin();
            gpu.terrain_arena.index_writes.begin();
            gpu.quad_arena.quad_writes.begin();
        }
        let bytes = self.drain(bytes, || start.elapsed(), |pos, mesh| gpu.upload_chunk(pos, mesh));
        if combine {
            gpu.terrain_arena.vertex_writes.finish(&gpu.queue);
            gpu.terrain_arena.index_writes.finish(&gpu.queue);
            gpu.quad_arena.quad_writes.finish(&gpu.queue);
        }
        if perf.enabled {
            perf.record_mesh_upload(start.elapsed().as_micros() as u64, bytes, self.len());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mesh(bytes: usize) -> ChunkMeshData {
        ChunkMeshData {
            opaque_classes: vec![0; bytes],
            ..Default::default()
        }
    }

    #[test]
    fn packed_budget_counts_all_streams_and_keeps_source_telemetry() {
        use crate::mesher::TerrainVertex;
        let v = TerrainVertex {
            pos: [0.; 3],
            uv: [0.; 2],
            color_shade: [1.; 4],
            light_uv: [1.; 2],
        };
        let mut m = mesh(4);
        m.opaque_verts = vec![v; 4];
        m.cutout_verts = vec![v; 2];
        m.trans_verts = vec![v; 3];
        m.opaque_indices = vec![0, 1, 2, 0, 2, 3];
        let source = payload(&m);
        assert_eq!(source, 9 * 44 + 6 * 4 + 4);
        assert_eq!(transfer_bound(&m, source), 9 * 16 + 6 * 4 + 4);
        let mut queue = PendingUploads::default();
        let mut batch = ChunkBatch::default();
        batch.push_sync(ChunkPos::new(0, 0), mesh(STAGING_BYTES - 200));
        batch.push_sync(ChunkPos::new(1, 0), m);
        queue.merge(&mut batch);
        assert_eq!(
            queue.drain(0, || Duration::ZERO, |_, _| {}),
            STAGING_BYTES - 200 + source
        );
        assert_eq!(queue.len(), 0);
    }

    #[test]
    fn both_limits_allow_progress_and_preserve_order() {
        let mut queue = PendingUploads::default();
        let mut batch = ChunkBatch::default();
        for (x, bytes) in [5, STAGING_BYTES + 1, 1, 3].into_iter().enumerate() {
            batch.push_sync(ChunkPos::new(x as i32, 0), mesh(bytes));
        }
        queue.merge(&mut batch);
        let mut seen = Vec::new();
        let mut add = |pos: ChunkPos, _: &ChunkMeshData| seen.push(pos.x);
        assert_eq!(queue.drain(0, || Duration::ZERO, &mut add), 5);
        assert_eq!(queue.drain(0, || Duration::ZERO, &mut add), STAGING_BYTES + 1);
        assert_eq!(queue.drain(0, || STAGING_TIME, &mut add), 1);
        assert_eq!(queue.drain(0, || Duration::ZERO, &mut add), 3);
        assert_eq!(seen, [0, 1, 2, 3]);
    }

    #[test]
    fn old_meshes_cannot_resurrect_after_edit_unload_or_reload() {
        let mut queue = PendingUploads::default();
        let mut batch = ChunkBatch::default();
        let pos = |x| ChunkPos::new(x, 1);
        for x in 0..4 {
            batch.push_sync(pos(x), mesh(2));
        }
        queue.merge(&mut batch);
        batch.dirty.push(pos(0));
        batch.removed.push(pos(1));
        batch.immediate = Some((pos(2), mesh(5).into()));
        batch.push_sync(pos(3), mesh(6));
        queue.merge(&mut batch);
        assert_eq!(queue.len(), 1);
        assert_eq!(payload(&queue.meshes[&pos(3)].mesh), 6);
        batch.clear();
        batch.reset = true;
        batch.push_sync(pos(1), mesh(8));
        queue.merge(&mut batch);
        assert_eq!(queue.len(), 1);
        queue.drain(0, || Duration::ZERO, |p, _| assert_eq!(p, pos(1)));
    }
}
