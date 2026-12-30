struct HizCullUniform {
    prev_view_proj: mat4x4<f32>,
    hiz_info: vec4<u32>,
    flags: vec4<u32>,
    ranges: array<vec4<u32>, 16>,
};

struct DrawIndexedIndirectCmd {
    index_count: u32,
    instance_count: u32,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
};

struct CullBounds {
    bmin: vec3<f32>,
    always_visible: u32,
    bmax: vec3<f32>,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> params: HizCullUniform;
@group(0) @binding(1) var hiz_tex: texture_2d<f32>;
@group(0) @binding(2) var<storage, read> bounds_buf: array<CullBounds>;

fn is_occluded(b: CullBounds) -> bool {
    if (b.always_visible != 0u) {
        return false;
    }
    let pmin = b.bmin - vec3<f32>(1.25);
    let pmax = b.bmax + vec3<f32>(1.25);
    let vp = params.prev_view_proj;

    // Project the minimum corner once and add the three transformed edge vectors.
    let c0 = vp * vec4<f32>(pmin, 1.0);
    let dx = vp[0] * (pmax.x - pmin.x);
    let dy = vp[1] * (pmax.y - pmin.y);
    let dz = vp[2] * (pmax.z - pmin.z);
    let c1 = c0 + dx;
    let c2 = c0 + dy;
    let c3 = c1 + dy;
    let c4 = c0 + dz;
    let c5 = c1 + dz;
    let c6 = c2 + dz;
    let c7 = c3 + dz;
    let min_w = min(min(min(c0.w, c1.w), min(c2.w, c3.w)), min(min(c4.w, c5.w), min(c6.w, c7.w)));
    if (min_w <= 0.1) {
        return false;
    }
    let p0 = c0.xyz / c0.w;
    let p1 = c1.xyz / c1.w;
    let p2 = c2.xyz / c2.w;
    let p3 = c3.xyz / c3.w;
    let p4 = c4.xyz / c4.w;
    let p5 = c5.xyz / c5.w;
    let p6 = c6.xyz / c6.w;
    let p7 = c7.xyz / c7.w;
    let ndc_min = min(min(min(p0, p1), min(p2, p3)), min(min(p4, p5), min(p6, p7)));
    let ndc_max = max(max(max(p0, p1), max(p2, p3)), max(max(p4, p5), max(p6, p7)));
    let min_u = ndc_min.x * 0.5 + 0.5;
    let max_u = ndc_max.x * 0.5 + 0.5;
    let min_v = 0.5 - ndc_max.y * 0.5;
    let max_v = 0.5 - ndc_min.y * 0.5;
    let min_z = ndc_min.z;

    if (min_u < 0.02 || max_u > 0.98 || min_v < 0.02 || max_v > 0.98 || min_z <= 0.0) {
        return false;
    }

    let hiz_w = params.hiz_info.x;
    let hiz_h = params.hiz_info.y;
    let mip_count = params.hiz_info.z;
    let rect_w = (max_u - min_u) * f32(hiz_w);
    let rect_h = (max_v - min_v) * f32(hiz_h);
    let max_dim = max(rect_w, rect_h);
    // The pyramid has power-of-two dimensions. For a verified static view
    // use the finest mip whose 2x2 samples cover the entire projected box.
    // Motion keeps the wider footprint of the conservative path.
    let lod = log2(max(max_dim, 1.0));
    let first = select(ceil(lod), floor(lod), params.flags.x == 2u);
    var mip = min(u32(first), mip_count - 1u);
    let dimensions = vec2<f32>(f32(hiz_w), f32(hiz_h));
    var lo = vec2<u32>(vec2<f32>(min_u, min_v) * dimensions) >> vec2<u32>(mip);
    var hi = vec2<u32>(vec2<f32>(max_u, max_v) * dimensions) >> vec2<u32>(mip);
    if (any(hi - lo > vec2<u32>(1u))) {
        if (mip + 1u >= mip_count) { return false; }
        mip += 1u;
        lo = lo >> vec2<u32>(1u);
        hi = hi >> vec2<u32>(1u);
        if (any(hi - lo > vec2<u32>(1u))) { return false; }
    }
    let x0 = i32(lo.x);
    let y0 = i32(lo.y);
    let x1 = i32(hi.x);
    let y1 = i32(hi.y);

    let z00 = textureLoad(hiz_tex, vec2<i32>(x0, y0), i32(mip)).x;
    let z10 = textureLoad(hiz_tex, vec2<i32>(x1, y0), i32(mip)).x;
    let z01 = textureLoad(hiz_tex, vec2<i32>(x0, y1), i32(mip)).x;
    let z11 = textureLoad(hiz_tex, vec2<i32>(x1, y1), i32(mip)).x;
    let max_occluder_z = max(max(z00, z10), max(z01, z11));

    let min_depth = select(0.0, 0.05, params.flags.y != 0u);
    let test_z = min_depth + (1.0 - min_depth) * min_z;
    return (test_z - 0.0001) > max_occluder_z;
}
