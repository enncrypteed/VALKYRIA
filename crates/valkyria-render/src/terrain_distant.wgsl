// Additional far-only entry points for the optional VALK_DISTANT_UV path.
// Orientation changes only the array layer. Derivatives of the face UV stay
// continuous across cell edges, including when a tile is mirrored.
@vertex
fn vs_distant(
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) inst: u32,
) -> GreedyTerrainVertexOut {
    return decode_distant_quad(quads[vid >> 2u], vid, inst);
}

fn decode_distant_quad(input: GpuQuadAtom, vid: u32, inst: u32) -> GreedyTerrainVertexOut {
    var q = input;
    let packed = (q.w0 & (1u << 19u)) == 0u && q.w3 != 0u;
    let base = ((q.w0 >> 15u) & 7u) << 8u | (q.w2 >> 24u);
    if (packed) {
        q.w0 &= ~(7u << 15u);
    }
    var out = decode_terrain_quad(q, vid, inst);
    if (packed) {
        // Low 11 bits store the variant base, then the two four-bit extents.
        out.layer_grass = vec2<u32>(0x100000u | ((q.w2 & 255u) << 11u) | base, q.w3);
    }
    return out;
}

fn distant_solid_color(in: GreedyTerrainVertexOut) -> vec3<f32> {
    let descriptor = in.layer_grass;
    var material = descriptor;
    if ((descriptor.x & 0x100000u) != 0u) {
        let span = vec2<u32>((descriptor.x >> 11u) & 15u, (descriptor.x >> 15u) & 15u);
        let cell = min(vec2<u32>(max(in.uv_fog.xy, vec2<f32>(0.0))), span);
        let variant = (descriptor.y >> (cell.x * 2u + cell.y * 8u)) & 3u;
        material = vec2<u32>((descriptor.x & 0x7ffu) + variant, 0u);
    }
    let texel = textureSample(atlas_arr_tex, atlas_arr_sampler, in.uv_fog.xy, material.x);
    return apply_grass_tint(texel.rgb * in.lit_color, texel.a, material.y);
}

@fragment
fn fs_distant(in: GreedyTerrainVertexOut) -> @location(0) vec4<f32> {
    let lit = distant_solid_color(in);
    let rgb = apply_inline_grade(mix(lit, camera.fog_color.rgb, compute_terrain_fog_factor(in.uv_fog.z)));
    return vec4<f32>(rgb, 1.0);
}

@fragment
fn fs_distant_linear(in: GreedyTerrainVertexOut) -> @location(0) vec4<f32> {
    let lit = distant_solid_color(in);
    let rgb = apply_inline_grade(mix(lit, camera.fog_color.rgb, clamp(in.uv_fog.z, 0.0, 1.0)));
    return vec4<f32>(rgb, 1.0);
}

@fragment
fn fs_distant_linear_nograde(in: GreedyTerrainVertexOut) -> @location(0) vec4<f32> {
    let lit = distant_solid_color(in);
    return vec4<f32>(mix(lit, camera.fog_color.rgb, clamp(in.uv_fog.z, 0.0, 1.0)), 1.0);
}


@vertex
fn vs_distant_direct(
    @builtin(vertex_index) vid: u32,
    @location(0) span: vec2<u32>,
) -> GreedyTerrainVertexOut {
    let i = vid >> 2u;
    if i > (span.x >> 27u) { return padded_vertex(); }
    return decode_distant_quad(quads[(span.x & 0x7ffffffu) + i], vid, span.y);
}
