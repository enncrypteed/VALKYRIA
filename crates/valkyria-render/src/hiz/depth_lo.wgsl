struct SpdParams {
    info0: vec4<u32>, // [hiz_w, hiz_h, mip_count, shift_x]
    info1: vec4<u32>, // [shift_y, src_w, src_h, use_gather]
};

@group(0) @binding(0) var<uniform> params: SpdParams;
@group(0) @binding(1) var src_mip4: texture_2d<f32>;
@group(0) @binding(2) var dst_mip5: texture_storage_2d<r32float, write>;
@group(0) @binding(3) var dst_mip6: texture_storage_2d<r32float, write>;
@group(0) @binding(4) var dst_mip7: texture_storage_2d<r32float, write>;
@group(0) @binding(5) var dst_mip8: texture_storage_2d<r32float, write>;
@group(0) @binding(6) var dst_mip9: texture_storage_2d<r32float, write>;
@group(0) @binding(7) var dst_mip10: texture_storage_2d<r32float, write>;

var<workgroup> sh5: array<f32, 1024>;
var<workgroup> sh6: array<f32, 256>;
var<workgroup> sh7: array<f32, 64>;
var<workgroup> sh8: array<f32, 16>;
var<workgroup> sh9: array<f32, 4>;

@compute @workgroup_size(16, 16, 1)
fn cs_main(@builtin(local_invocation_id) lid: vec3<u32>) {
    let w0 = params.info0.x;
    let h0 = params.info0.y;
    let mip_count = params.info0.z;
    let lx = lid.x;
    let ly = lid.y;

    let w4 = max(w0 >> 4u, 1u);
    let h4 = max(h0 >> 4u, 1u);
    let w5 = max(w0 >> 5u, 1u);
    let h5 = max(h0 >> 5u, 1u);

    // Mip 5 (`<= 32×32`, up to 2×2 output texels per thread)
    for (var oy = 0u; oy < 2u; oy = oy + 1u) {
        let y = ly + oy * 16u;
        if (y < h5) {
            for (var ox = 0u; ox < 2u; ox = ox + 1u) {
                let x = lx + ox * 16u;
                if (x < w5) {
                    let sx0 = i32(x * 2u);
                    let sy0 = i32(y * 2u);
                    let sx1 = min(sx0 + 1, i32(w4) - 1);
                    let sy1 = min(sy0 + 1, i32(h4) - 1);
                    let z00 = textureLoad(src_mip4, vec2<i32>(sx0, sy0), 0).x;
                    let z10 = textureLoad(src_mip4, vec2<i32>(sx1, sy0), 0).x;
                    let z01 = textureLoad(src_mip4, vec2<i32>(sx0, sy1), 0).x;
                    let z11 = textureLoad(src_mip4, vec2<i32>(sx1, sy1), 0).x;
                    let z5 = max(max(z00, z10), max(z01, z11));
                    textureStore(dst_mip5, vec2<i32>(i32(x), i32(y)), vec4<f32>(z5, 0.0, 0.0, 1.0));
                    sh5[y * 32u + x] = z5;
                }
            }
        }
    }
    workgroupBarrier();

    // Mip 6 (`<= 16×16`)
    let w6 = max(w0 >> 6u, 1u);
    let h6 = max(h0 >> 6u, 1u);
    if (mip_count > 6u && lx < w6 && ly < h6) {
        let sx0 = lx * 2u;
        let sy0 = ly * 2u;
        let sx1 = min(sx0 + 1u, w5 - 1u);
        let sy1 = min(sy0 + 1u, h5 - 1u);
        let z6 = max(
            max(sh5[sy0 * 32u + sx0], sh5[sy0 * 32u + sx1]),
            max(sh5[sy1 * 32u + sx0], sh5[sy1 * 32u + sx1]),
        );
        textureStore(dst_mip6, vec2<i32>(i32(lx), i32(ly)), vec4<f32>(z6, 0.0, 0.0, 1.0));
        sh6[ly * 16u + lx] = z6;
    }
    workgroupBarrier();

    // Mip 7 (`<= 8×8`)
    let w7 = max(w0 >> 7u, 1u);
    let h7 = max(h0 >> 7u, 1u);
    if (mip_count > 7u && lx < w7 && ly < h7) {
        let sx0 = lx * 2u;
        let sy0 = ly * 2u;
        let sx1 = min(sx0 + 1u, w6 - 1u);
        let sy1 = min(sy0 + 1u, h6 - 1u);
        let z7 = max(
            max(sh6[sy0 * 16u + sx0], sh6[sy0 * 16u + sx1]),
            max(sh6[sy1 * 16u + sx0], sh6[sy1 * 16u + sx1]),
        );
        textureStore(dst_mip7, vec2<i32>(i32(lx), i32(ly)), vec4<f32>(z7, 0.0, 0.0, 1.0));
        sh7[ly * 8u + lx] = z7;
    }
    workgroupBarrier();

    // Mip 8 (`<= 4×4`)
    let w8 = max(w0 >> 8u, 1u);
    let h8 = max(h0 >> 8u, 1u);
    if (mip_count > 8u && lx < w8 && ly < h8) {
        let sx0 = lx * 2u;
        let sy0 = ly * 2u;
        let sx1 = min(sx0 + 1u, w7 - 1u);
        let sy1 = min(sy0 + 1u, h7 - 1u);
        let z8 = max(
            max(sh7[sy0 * 8u + sx0], sh7[sy0 * 8u + sx1]),
            max(sh7[sy1 * 8u + sx0], sh7[sy1 * 8u + sx1]),
        );
        textureStore(dst_mip8, vec2<i32>(i32(lx), i32(ly)), vec4<f32>(z8, 0.0, 0.0, 1.0));
        sh8[ly * 4u + lx] = z8;
    }
    workgroupBarrier();

    // Mip 9 (`<= 2×2`)
    let w9 = max(w0 >> 9u, 1u);
    let h9 = max(h0 >> 9u, 1u);
    if (mip_count > 9u && lx < w9 && ly < h9) {
        let sx0 = lx * 2u;
        let sy0 = ly * 2u;
        let sx1 = min(sx0 + 1u, w8 - 1u);
        let sy1 = min(sy0 + 1u, h8 - 1u);
        let z9 = max(
            max(sh8[sy0 * 4u + sx0], sh8[sy0 * 4u + sx1]),
            max(sh8[sy1 * 4u + sx0], sh8[sy1 * 4u + sx1]),
        );
        textureStore(dst_mip9, vec2<i32>(i32(lx), i32(ly)), vec4<f32>(z9, 0.0, 0.0, 1.0));
        sh9[ly * 2u + lx] = z9;
    }
    workgroupBarrier();

    // Mip 10 (`1×1`)
    if (mip_count > 10u && lx == 0u && ly == 0u) {
        let sx1 = min(1u, w9 - 1u);
        let sy1 = min(1u, h9 - 1u);
        let z10 = max(
            max(sh9[0u], sh9[sx1]),
            max(sh9[sy1 * 2u], sh9[sy1 * 2u + sx1]),
        );
        textureStore(dst_mip10, vec2<i32>(0, 0), vec4<f32>(z10, 0.0, 0.0, 1.0));
    }
}
