struct SpdParams {
    info0: vec4<u32>, // [hiz_w, hiz_h, mip_count, shift_x]
    info1: vec4<u32>, // [shift_y, src_w, src_h, use_gather]
};

@group(0) @binding(0) var<uniform> params: SpdParams;
@group(0) @binding(1) var src_depth: texture_depth_2d;
@group(0) @binding(2) var dst_mip0: texture_storage_2d<r32float, write>;
@group(0) @binding(3) var dst_mip1: texture_storage_2d<r32float, write>;
@group(0) @binding(4) var dst_mip2: texture_storage_2d<r32float, write>;
@group(0) @binding(5) var dst_mip3: texture_storage_2d<r32float, write>;
@group(0) @binding(6) var dst_mip4: texture_storage_2d<r32float, write>;
@group(0) @binding(7) var depth_samp: sampler;

var<workgroup> sh0: array<f32, 256>;
var<workgroup> sh1: array<f32, 64>;
var<workgroup> sh2: array<f32, 16>;
var<workgroup> sh3: array<f32, 4>;

@compute @workgroup_size(16, 16, 1)
fn cs_main(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_id) lid: vec3<u32>,
    @builtin(workgroup_id) wgid: vec3<u32>,
) {
    let w0 = params.info0.x;
    let h0 = params.info0.y;
    let mip_count = params.info0.z;
    let shift_x = params.info0.w;
    let shift_y = params.info1.x;
    let src_w = params.info1.y;
    let src_h = params.info1.z;
    let lx = lid.x;
    let ly = lid.y;
    let wg = wgid.xy;

    // Mip 0: conservative max-depth reduction from full-res `src_depth`.
    var z0 = 0.0;
    if (gid.x < w0 && gid.y < h0) {
        let sx0 = (gid.x * src_w) >> shift_x;
        let sx1 = min(((gid.x + 1u) * src_w + w0 - 1u) >> shift_x, src_w);
        let sy0 = (gid.y * src_h) >> shift_y;
        let sy1 = min(((gid.y + 1u) * src_h + h0 - 1u) >> shift_y, src_h);
        if (params.info1.w != 0u) {
            // 4 hardware GATHER4 ops cover any 2..=4 × 2..=4 footprint with zero loops & zero IDIVs!
            let inv_src = vec2<f32>(1.0 / f32(src_w), 1.0 / f32(src_h));
            let tx0 = f32(sx0) + 1.0;
            let tx1 = f32(max(sx1, sx0 + 2u) - 2u) + 1.0;
            let ty0 = f32(sy0) + 1.0;
            let ty1 = f32(max(sy1, sy0 + 2u) - 2u) + 1.0;
            let g00 = textureGather(src_depth, depth_samp, vec2<f32>(tx0, ty0) * inv_src);
            let g10 = textureGather(src_depth, depth_samp, vec2<f32>(tx1, ty0) * inv_src);
            let g01 = textureGather(src_depth, depth_samp, vec2<f32>(tx0, ty1) * inv_src);
            let g11 = textureGather(src_depth, depth_samp, vec2<f32>(tx1, ty1) * inv_src);
            let fp_thresh = vec4<f32>(0.0495);
            let d00 = select(g00, vec4<f32>(1.0), g00 < fp_thresh);
            let d10 = select(g10, vec4<f32>(1.0), g10 < fp_thresh);
            let d01 = select(g01, vec4<f32>(1.0), g01 < fp_thresh);
            let d11 = select(g11, vec4<f32>(1.0), g11 < fp_thresh);
            let m4 = max(max(d00, d10), max(d01, d11));
            z0 = max(max(m4.x, m4.y), max(m4.z, m4.w));
        } else {
            for (var sy = sy0; sy < sy1; sy = sy + 1u) {
                for (var sx = sx0; sx < sx1; sx = sx + 1u) {
                    let raw_d = textureLoad(src_depth, vec2<i32>(i32(sx), i32(sy)), 0);
                    let d = select(raw_d, 1.0, raw_d < 0.0495);
                    z0 = max(z0, d);
                }
            }
        }
        textureStore(dst_mip0, vec2<i32>(i32(gid.x), i32(gid.y)), vec4<f32>(z0, 0.0, 0.0, 1.0));
    }
    sh0[ly * 16u + lx] = z0;
    workgroupBarrier();

    // Mip 1 (`8×8` per workgroup)
    let w1 = max(w0 >> 1u, 1u);
    let h1 = max(h0 >> 1u, 1u);
    if (mip_count > 1u && lx < 8u && ly < 8u) {
        let gx1 = wg.x * 8u + lx;
        let gy1 = wg.y * 8u + ly;
        if (gx1 < w1 && gy1 < h1) {
            let sx0 = lx * 2u;
            let sy0 = ly * 2u;
            let sx1 = select(sx0 + 1u, sx0, (wg.x * 16u + sx0 + 1u) >= w0);
            let sy1 = select(sy0 + 1u, sy0, (wg.y * 16u + sy0 + 1u) >= h0);
            let z1 = max(
                max(sh0[sy0 * 16u + sx0], sh0[sy0 * 16u + sx1]),
                max(sh0[sy1 * 16u + sx0], sh0[sy1 * 16u + sx1]),
            );
            textureStore(dst_mip1, vec2<i32>(i32(gx1), i32(gy1)), vec4<f32>(z1, 0.0, 0.0, 1.0));
            sh1[ly * 8u + lx] = z1;
        }
    }
    workgroupBarrier();

    // Mip 2 (`4×4` per workgroup)
    let w2 = max(w0 >> 2u, 1u);
    let h2 = max(h0 >> 2u, 1u);
    if (mip_count > 2u && lx < 4u && ly < 4u) {
        let gx2 = wg.x * 4u + lx;
        let gy2 = wg.y * 4u + ly;
        if (gx2 < w2 && gy2 < h2) {
            let sx0 = lx * 2u;
            let sy0 = ly * 2u;
            let sx1 = select(sx0 + 1u, sx0, (wg.x * 8u + sx0 + 1u) >= w1);
            let sy1 = select(sy0 + 1u, sy0, (wg.y * 8u + sy0 + 1u) >= h1);
            let z2 = max(
                max(sh1[sy0 * 8u + sx0], sh1[sy0 * 8u + sx1]),
                max(sh1[sy1 * 8u + sx0], sh1[sy1 * 8u + sx1]),
            );
            textureStore(dst_mip2, vec2<i32>(i32(gx2), i32(gy2)), vec4<f32>(z2, 0.0, 0.0, 1.0));
            sh2[ly * 4u + lx] = z2;
        }
    }
    workgroupBarrier();

    // Mip 3 (`2×2` per workgroup)
    let w3 = max(w0 >> 3u, 1u);
    let h3 = max(h0 >> 3u, 1u);
    if (mip_count > 3u && lx < 2u && ly < 2u) {
        let gx3 = wg.x * 2u + lx;
        let gy3 = wg.y * 2u + ly;
        if (gx3 < w3 && gy3 < h3) {
            let sx0 = lx * 2u;
            let sy0 = ly * 2u;
            let sx1 = select(sx0 + 1u, sx0, (wg.x * 4u + sx0 + 1u) >= w2);
            let sy1 = select(sy0 + 1u, sy0, (wg.y * 4u + sy0 + 1u) >= h2);
            let z3 = max(
                max(sh2[sy0 * 4u + sx0], sh2[sy0 * 4u + sx1]),
                max(sh2[sy1 * 4u + sx0], sh2[sy1 * 4u + sx1]),
            );
            textureStore(dst_mip3, vec2<i32>(i32(gx3), i32(gy3)), vec4<f32>(z3, 0.0, 0.0, 1.0));
            sh3[ly * 2u + lx] = z3;
        }
    }
    workgroupBarrier();

    // Mip 4 (`1×1` per workgroup)
    let w4 = max(w0 >> 4u, 1u);
    let h4 = max(h0 >> 4u, 1u);
    if (mip_count > 4u && lx == 0u && ly == 0u && wg.x < w4 && wg.y < h4) {
        let sx1 = select(1u, 0u, (wg.x * 2u + 1u) >= w3);
        let sy1 = select(1u, 0u, (wg.y * 2u + 1u) >= h3);
        let z4 = max(
            max(sh3[0u], sh3[sx1]),
            max(sh3[sy1 * 2u], sh3[sy1 * 2u + sx1]),
        );
        textureStore(dst_mip4, vec2<i32>(i32(wg.x), i32(wg.y)), vec4<f32>(z4, 0.0, 0.0, 1.0));
    }
}
