@group(0) @binding(3) var<storage, read_write> cmds_buf: array<DrawIndexedIndirectCmd>;
@group(0) @binding(4) var<storage, read_write> cull_stats: array<atomic<u32>, 4>;

@compute @workgroup_size(64, 1, 1)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if (idx >= params.hiz_info.w || params.flags.x == 0u) {
        return;
    }
    if (is_occluded(bounds_buf[idx])) {
        cmds_buf[idx].instance_count = 0u;
        atomicAdd(&cull_stats[0], 1u);
        atomicAdd(&cull_stats[1], cmds_buf[idx].index_count / 3u);
    }
}
