@group(0) @binding(3) var<storage, read> src_cmds: array<DrawIndexedIndirectCmd>;
@group(0) @binding(4) var<storage, read_write> cull_stats: array<atomic<u32>, 4>;
@group(0) @binding(5) var<storage, read_write> dst_cmds: array<DrawIndexedIndirectCmd>;
@group(0) @binding(6) var<storage, read_write> draw_counts: array<atomic<u32>, 16>;

var<workgroup> wg_scan_a: array<u32, 64>;
var<workgroup> wg_scan_b: array<u32, 64>;
var<workgroup> wg_tris_a: array<u32, 64>;
var<workgroup> wg_tris_b: array<u32, 64>;
var<workgroup> wg_base: u32;

@compute @workgroup_size(64, 1, 1)
fn cs_main(
    @builtin(local_invocation_id) lid: vec3<u32>,
    @builtin(workgroup_id) wgid: vec3<u32>,
) {
    var range_idx = wgid.y;
    var group_in_range = wgid.x;
    if (params.flags.w != 0u) {
        // Workgroup-uniform: all 64 lanes use the same range and barriers.
        while (range_idx + 1u < params.flags.z && wgid.x >= params.ranges[range_idx].w) {
            range_idx += 1u;
        }
        group_in_range -= params.ranges[range_idx].z;
    }
    let r_meta = params.ranges[range_idx];
    let r_start = r_meta.x;
    let r_count = r_meta.y;
    let wg_offset = group_in_range * 64u;
    if (wg_offset >= r_count) {
        return;
    }
    let local_idx = wg_offset + lid.x;
    let in_range = local_idx < r_count;
    let idx = r_start + local_idx;

    var keep = 0u;
    var culled_t = 0u;
    if (in_range) {
        // With no depth history we still have to copy every draw.
        if (params.flags.x != 0u && is_occluded(bounds_buf[idx])) {
            culled_t = src_cmds[idx].index_count / 3u;
        } else {
            keep = 1u;
        }
    }

    wg_scan_a[lid.x] = keep;
    wg_tris_a[lid.x] = culled_t;
    workgroupBarrier();

    // Double-buffered 6-step inclusive scan (6 barriers total instead of 12!).
    wg_scan_b[lid.x] = wg_scan_a[lid.x] + select(0u, wg_scan_a[(lid.x - 1u) & 63u], lid.x >= 1u);
    wg_tris_b[lid.x] = wg_tris_a[lid.x] + select(0u, wg_tris_a[(lid.x - 1u) & 63u], lid.x >= 1u);
    workgroupBarrier();
    wg_scan_a[lid.x] = wg_scan_b[lid.x] + select(0u, wg_scan_b[(lid.x - 2u) & 63u], lid.x >= 2u);
    wg_tris_a[lid.x] = wg_tris_b[lid.x] + select(0u, wg_tris_b[(lid.x - 2u) & 63u], lid.x >= 2u);
    workgroupBarrier();
    wg_scan_b[lid.x] = wg_scan_a[lid.x] + select(0u, wg_scan_a[(lid.x - 4u) & 63u], lid.x >= 4u);
    wg_tris_b[lid.x] = wg_tris_a[lid.x] + select(0u, wg_tris_a[(lid.x - 4u) & 63u], lid.x >= 4u);
    workgroupBarrier();
    wg_scan_a[lid.x] = wg_scan_b[lid.x] + select(0u, wg_scan_b[(lid.x - 8u) & 63u], lid.x >= 8u);
    wg_tris_a[lid.x] = wg_tris_b[lid.x] + select(0u, wg_tris_b[(lid.x - 8u) & 63u], lid.x >= 8u);
    workgroupBarrier();
    wg_scan_b[lid.x] = wg_scan_a[lid.x] + select(0u, wg_scan_a[(lid.x - 16u) & 63u], lid.x >= 16u);
    wg_tris_b[lid.x] = wg_tris_a[lid.x] + select(0u, wg_tris_a[(lid.x - 16u) & 63u], lid.x >= 16u);
    workgroupBarrier();
    wg_scan_a[lid.x] = wg_scan_b[lid.x] + select(0u, wg_scan_b[(lid.x - 32u) & 63u], lid.x >= 32u);
    wg_tris_a[lid.x] = wg_tris_b[lid.x] + select(0u, wg_tris_b[(lid.x - 32u) & 63u], lid.x >= 32u);
    workgroupBarrier();

    if (lid.x == 0u) {
        let total_kept = wg_scan_a[63u];
        if (total_kept > 0u) {
            wg_base = atomicAdd(&draw_counts[range_idx], total_kept);
        } else {
            wg_base = 0u;
        }
        let wg_cmds = min(64u, r_count - wg_offset);
        let culled_cmds = wg_cmds - total_kept;
        if (culled_cmds > 0u) {
            atomicAdd(&cull_stats[0], culled_cmds);
        }
        let total_culled_tris = wg_tris_a[63u];
        if (total_culled_tris > 0u) {
            atomicAdd(&cull_stats[1], total_culled_tris);
        }
    }
    workgroupBarrier();

    if (keep != 0u) {
        let dst_idx = r_start + wg_base + (wg_scan_a[lid.x] - 1u);
        dst_cmds[dst_idx] = src_cmds[idx];
    }
}
