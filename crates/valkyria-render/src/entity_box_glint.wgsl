// GPU-Instanced Minecraft 1.8.9 Enchanted Armor Glint Renderer (`LayerArmorBase.renderGlint`).
//
// Uses the EXACT same vertex positions as `entity_box.wgsl` (`@invariant @builtin(position)`)
// with `CompareFunction::Equal` + additive dual-pass scrolling glint (`enchanted_item_glint.png`),
// so 80+ PvP players in enchanted armor render in ONE SINGLE `draw_indexed(0..36, 0, glint_start..glint_end)`!

struct CameraUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    fog_params: vec4<f32>,
    fog_color: vec4<f32>,
    grade_r: vec4<f32>,
    grade_g: vec4<f32>,
    grade_b: vec4<f32>,
    render_params: vec4<f32>,
    world_params: vec4<f32>,
    entity_offset: vec4<f32>,
};

struct GlintUniform {
    uv_matrix_0: mat4x4<f32>,
    uv_matrix_1: mat4x4<f32>,
    tint_color: vec4<f32>,
    params: vec4<f32>, // x = intensity, y = depth_bias_ndc, z = fog_enabled, w = pass_mode
};

struct GpuEntityBoxInstance {
    row0: vec4<f32>,
    row1: vec4<f32>,
    row2: vec4<f32>,
    uv_pos_size: u32,
    meta_packed: u32,
    color_rgba8: u32,
    overlay_rgba8: u32,
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

@group(1) @binding(0)
var glint_tex: texture_2d<f32>;

@group(1) @binding(1)
var glint_sampler: sampler;

@group(2) @binding(0)
var<uniform> glint: GlintUniform;

@group(3) @binding(0)
var<storage, read> boxes: array<GpuEntityBoxInstance>;

struct GlintVertexOut {
    @invariant @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv0: vec2<f32>,
    @location(1) uv1: vec2<f32>,
    @location(2) alpha: f32,
    @location(3) dist: f32,
};

// ModelBox face order: +X, -X, -Y, +Y, -Z, +Z. One bit per corner
// per axis, low nibble first. Keep this identical in the glint and base passes.
fn box_corner(face: u32, slot: u32) -> vec3<f32> {
    let axes = vec3<u32>(0x69990Fu, 0xCCF0CCu, 0xF0C369u);
    let shift = vec3<u32>(face * 4u + slot);
    return vec3<f32>((axes >> shift) & vec3<u32>(1u));
}

@vertex
fn vs_main(
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) iid: u32,
) -> GlintVertexOut {
    let b = boxes[iid];
    // The shared quad index buffer supplies 0,1,2,0,2,3 per face.
    let face = vid >> 2u;
    let flags = (b.meta_packed >> 8u) & 0xFu;
    let mirrored = (flags & 1u) != 0u;
    let corner = vid & 3u;
    let q_slot = select(corner, 3u - corner, mirrored);

    let local_p = vec4<f32>(box_corner(face, q_slot), 1.0);
    let world_pos = vec3<f32>(
        dot(b.row0.xyz, local_p.xyz) + (b.row0.w - camera.entity_offset.x),
        dot(b.row1.xyz, local_p.xyz) + (b.row1.w - camera.entity_offset.y),
        dot(b.row2.xyz, local_p.xyz) + (b.row2.w - camera.entity_offset.z),
    );

    let u = f32(b.uv_pos_size & 0xFFu);
    let tv = f32((b.uv_pos_size >> 8u) & 0xFFu);
    let dx = f32((b.uv_pos_size >> 16u) & 0xFFu);
    let dy = f32((b.uv_pos_size >> 24u) & 0xFFu);
    let dz = f32(b.meta_packed & 0xFFu);
    const INV_64: f32 = 0.015625;
    const INV_32: f32 = 0.03125;

    var u1 = u;
    var v1 = tv;
    var u2 = u;
    var v2 = tv;
    if (face == 0u) {
        u1 = u + dz + dx;
        v1 = tv + dz;
        u2 = u1 + dz;
        v2 = v1 + dy;
    } else if (face == 1u) {
        u1 = u;
        v1 = tv + dz;
        u2 = u + dz;
        v2 = v1 + dy;
    } else if (face == 2u) {
        u1 = u + dz;
        v1 = tv;
        u2 = u1 + dx;
        v2 = tv + dz;
    } else if (face == 3u) {
        u1 = u + dz + dx;
        v1 = tv + dz;
        u2 = u1 + dx;
        v2 = tv;
    } else if (face == 4u) {
        u1 = u + dz;
        v1 = tv + dz;
        u2 = u1 + dx;
        v2 = v1 + dy;
    } else {
        u1 = u + dz + dx + dz;
        v1 = tv + dz;
        u2 = u1 + dx;
        v2 = v1 + dy;
    }

    // Exact 64x32 vanilla armor UVs (`u / 64.0`, `v / 32.0`) matching `ModelBiped` armor glint!
    let uv_u = select(u1, u2, q_slot == 0u || q_slot == 3u) * INV_64;
    let uv_v = select(v1, v2, q_slot == 2u || q_slot == 3u) * INV_32;

    var out: GlintVertexOut;
    out.clip_pos = camera.view_proj * vec4<f32>(world_pos, 1.0);
    let base_uv = vec4<f32>(uv_u, uv_v, 0.0, 1.0);
    out.uv0 = (glint.uv_matrix_0 * base_uv).xy;
    out.uv1 = (glint.uv_matrix_1 * base_uv).xy;
    out.alpha = f32((b.color_rgba8 >> 24u) & 0xFFu) * (1.0 / 255.0);
    out.dist = length(world_pos - (camera.camera_pos.xyz - camera.world_params.yzw));
    return out;
}

@fragment
fn fs_main(in: GlintVertexOut) -> @location(0) vec4<f32> {
    let s0 = textureSample(glint_tex, glint_sampler, in.uv0).rgb * glint.tint_color.rgb;
    let s1 = textureSample(glint_tex, glint_sampler, in.uv1).rgb * glint.tint_color.rgb;

    if (in.alpha < 0.01) {
        discard;
    }

    let mode = glint.params.w;
    let w0 = select(0.0, 1.0, mode < 1.5);
    let w1 = select(0.0, 1.0, mode < 0.5 || mode >= 1.5);

    var glow = (s0 * s0 * w0 + s1 * s1 * w1) * glint.params.x * in.alpha;

    if (glint.params.z > 0.5) {
        let fog_span = max(camera.fog_params.y - camera.fog_params.x, 1.0);
        let fog_factor = clamp((in.dist - camera.fog_params.x) / fog_span, 0.0, 1.0);
        glow = glow * (1.0 - fog_factor);
    }

    if (camera.render_params.z > 0.0) {
        glow = max(
            vec3<f32>(dot(glow, camera.grade_r.xyz), dot(glow, camera.grade_g.xyz), dot(glow, camera.grade_b.xyz)),
            vec3<f32>(0.0),
        );
    }

    return vec4<f32>(glow, 1.0);
}
