// GPU-Instanced Minecraft 1.8.9 Enchanted Dropped Block Glint Overlay (`RenderItem.renderEffect`).
//
// Uses `@invariant @builtin(position)` identical to `dropped_block.wgsl` with `CompareOp::EQUAL`
// and additive dual-pass scrolling glint (`enchanted_item_glint.png`).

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
    params: vec4<f32>,
};

struct GpuDroppedBlockInstance {
    pos_rot: vec4<f32>,
    side_tint_rgba8: u32,
    top_tint_rgba8: u32,
    meta_packed: u32,
    scale: f32,
};

struct GpuDroppedBlockUvSet {
    face_uvs: array<vec4<f32>, 6>,
    center_pad: vec4<f32>,
    half_pad: vec4<f32>,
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
var<storage, read> instances: array<GpuDroppedBlockInstance>;

@group(3) @binding(1)
var<storage, read> uv_sets: array<GpuDroppedBlockUvSet>;

struct GlintVertexOut {
    @invariant @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv0: vec2<f32>,
    @location(1) uv1: vec2<f32>,
    @location(2) alpha: f32,
    @location(3) dist: f32,
};

// Exact java.util.Random(187L) offsets for the five copies in a dropped stack.
fn cluster_offset(i: u32) -> vec3<f32> {
    let a = select(vec3<f32>(0.0), vec3<f32>(0.07211214304, 0.02491743676, -0.01848757267), i == 1u);
    let b = select(vec3<f32>(-0.002575761173, 0.07685644925, 0.1363935024),
                   vec3<f32>(-0.02669012733, -0.08350791782, 0.06762894988), i == 3u);
    return select(select(a, b, i >= 2u), vec3<f32>(-0.08549709618, 0.05365375057, 0.0770919621), i == 4u);
}

// One bit per CCW corner, four per face in +Y, -Y, +Z, -Z, +X, -X order.
// Each axis mask has a set bit where that component is positive.
fn corner_signs(corner: u32) -> vec3<f32> {
    let masks = vec3<u32>(0x0F3CCCu, 0x99990Fu, 0xC30F96u);
    let positive = (masks & vec3<u32>(1u << corner)) != vec3<u32>(0u);
    return select(vec3<f32>(-1.0), vec3<f32>(1.0), positive);
}

@vertex
fn vs_main(
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) iid: u32,
) -> GlintVertexOut {
    let inst = instances[iid];
    let uv_idx = inst.meta_packed & 0xFFFFu;
    let cluster_idx = min((inst.meta_packed >> 24u) & 0x7u, 4u);

    // One indexed vertex per face corner, in the same order as the sign masks.
    let face = vid >> 2u;
    let q_slot = vid & 3u;
    let sign = corner_signs(vid);

    let elem_local = uv_sets[uv_idx].center_pad.xyz + sign * uv_sets[uv_idx].half_pad.xyz;
    // Bit 31 stores X pitch in place of the fixed world drop scale; bit 30 enables GPU bob/spin.
    let tipped = (inst.meta_packed & 0x80000000u) != 0u;
    let gpu_anim = (inst.meta_packed & 0x40000000u) != 0u;
    var p_pre = cluster_offset(cluster_idx) + elem_local * select(inst.scale, 0.25, tipped || gpu_anim);
    if tipped {
        let sx = sin(inst.scale);
        let cx = cos(inst.scale);
        let pitch = mat2x2<f32>(cx, sx, -sx, cx);
        p_pre = vec3<f32>(p_pre.x, pitch * p_pre.yz);
    }

    var base_pos = inst.pos_rot.xyz - camera.entity_offset.xyz;
    var rot_y = inst.pos_rot.w;
    if gpu_anim {
        let age_t = inst.scale + camera.render_params.w;
        let hover = inst.pos_rot.w;
        let bob = sin(age_t * 0.1 + hover) * 0.1 + 0.1;
        base_pos.y = base_pos.y + bob + 0.25;
        rot_y = age_t * 0.05 + hover;
    }
    let sin_y = sin(rot_y);
    let cos_y = cos(rot_y);
    let world_pos = base_pos + vec3<f32>(
        p_pre.x * cos_y + p_pre.z * sin_y,
        p_pre.y,
        -p_pre.x * sin_y + p_pre.z * cos_y,
    );

    let rect = uv_sets[uv_idx].face_uvs[face];
    let uv_u = select(rect.x, rect.z, q_slot == 2u || q_slot == 3u);
    let uv_v = select(rect.y, rect.w, q_slot == 1u || q_slot == 2u);

    let tint_packed = select(inst.side_tint_rgba8, inst.top_tint_rgba8, face == 0u);
    let base_uv = vec4<f32>(uv_u, uv_v, 0.0, 1.0);

    var out: GlintVertexOut;
    out.clip_pos = camera.view_proj * vec4<f32>(world_pos, 1.0);
    out.uv0 = (glint.uv_matrix_0 * base_uv).xy;
    out.uv1 = (glint.uv_matrix_1 * base_uv).xy;
    out.alpha = f32((tint_packed >> 24u) & 0xFFu) * (1.0 / 255.0);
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
