// GPU-Instanced Minecraft 1.8.9 Dropped 3D Block Renderer (`RenderEntityItem.doRender`).
//
// Renders 1,500+ TNT crater dropped blocks in ONE SINGLE `draw_indexed(0..36, 0, 0..N)` call using a
// compact 32-byte per-copy instance + 128-byte deduplicated block-state UV/bounds palette —
// matching `item_entities.rs` + `held_item_3d.rs` + `entity.wgsl` 100% 1-to-1!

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

struct GpuDroppedBlockInstance {
    pos_rot: vec4<f32>,  // xyz = (world_x, world_y + bob + 0.25, world_z), w = rot_y_rad
    side_tint_rgba8: u32,
    top_tint_rgba8: u32,
    meta_packed: u32,    // uv_set_idx(16) | bl(4)<<16 | sl(4)<<20 | cluster_idx(3)<<24 | flags(5)<<27
    scale: f32,
};

struct GpuDroppedBlockUvSet {
    face_uvs: array<vec4<f32>, 6>, // +Y, -Y, +Z, -Z, +X, -X: [u0, v0, u1, v1]
    center_pad: vec4<f32>,
    half_pad: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

@group(1) @binding(0)
var atlas_tex: texture_2d<f32>;

@group(1) @binding(1)
var atlas_sampler: sampler;

@group(2) @binding(0)
var lightmap_tex: texture_2d<f32>;

@group(2) @binding(1)
var lightmap_sampler: sampler;

@group(3) @binding(0)
var<storage, read> instances: array<GpuDroppedBlockInstance>;

@group(3) @binding(1)
var<storage, read> uv_sets: array<GpuDroppedBlockUvSet>;

struct DroppedBlockVertexOut {
    @invariant @builtin(position) clip_pos: vec4<f32>,
    // Only `uv_fog` needs perspective interpolation; face shading/tint/lightmap are flat-folded!
    @location(0) uv_fog: vec3<f32>,
    @location(1) @interpolate(flat) color_shaded: vec3<f32>,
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

fn face_normal(face: u32) -> vec3<f32> {
    let side = select(1.0, -1.0, (face & 1u) != 0u);
    let axis = face >> 1u;
    return vec3<f32>(select(0.0, side, axis == 2u),
                     select(0.0, side, axis == 0u),
                     select(0.0, side, axis == 1u));
}

fn unpack_rgba8(p: u32) -> vec4<f32> {
    return vec4<f32>(
        f32(p & 0xFFu),
        f32((p >> 8u) & 0xFFu),
        f32((p >> 16u) & 0xFFu),
        f32((p >> 24u) & 0xFFu),
    ) * (1.0 / 255.0);
}

@vertex
fn vs_main(
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) iid: u32,
) -> DroppedBlockVertexOut {
    let inst = instances[iid];
    let uv_idx = inst.meta_packed & 0xFFFFu;
    let bl = i32((inst.meta_packed >> 16u) & 0xFu);
    let sl = i32((inst.meta_packed >> 20u) & 0xFu);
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
    var n0 = face_normal(face);
    if tipped {
        let sx = sin(inst.scale);
        let cx = cos(inst.scale);
        let pitch = mat2x2<f32>(cx, sx, -sx, cx);
        p_pre = vec3<f32>(p_pre.x, pitch * p_pre.yz);
        n0 = vec3<f32>(n0.x, pitch * n0.yz);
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


    let normal = vec3<f32>(
        n0.x * cos_y + n0.z * sin_y,
        n0.y,
        -n0.x * sin_y + n0.z * cos_y,
    );

    // Exact `append_shaded_box`: q0=(u0,v0), q1=(u0,v1), q2=(u1,v1), q3=(u1,v0).
    let rect = uv_sets[uv_idx].face_uvs[face];
    let uv_u = select(rect.x, rect.z, q_slot == 2u || q_slot == 3u);
    let uv_v = select(rect.y, rect.w, q_slot == 1u || q_slot == 2u);

    let tint_packed = select(inst.side_tint_rgba8, inst.top_tint_rgba8, face == 0u);

    let tint = unpack_rgba8(tint_packed);
    let shade = mc_entity_shade(normal);
    let lm = textureLoad(lightmap_tex, vec2<i32>(bl, sl), 0).rgb;
    let dist = length(world_pos - (camera.camera_pos.xyz - camera.world_params.yzw));
    let fog_span = max(camera.fog_params.y - camera.fog_params.x, 1.0);
    let fog_val = select(
        (dist - camera.fog_params.x) / fog_span,
        dist,
        camera.fog_color.w > 0.0,
    );

    var out: DroppedBlockVertexOut;
    out.clip_pos = camera.view_proj * vec4<f32>(world_pos, 1.0);
    out.uv_fog = vec3<f32>(uv_u, uv_v, fog_val);
    out.color_shaded = tint.rgb * shade * lm;
    return out;
}

fn mc_entity_shade(normal: vec3<f32>) -> f32 {
    let len_sq = dot(normal, normal);
    if (len_sq < 1e-8) {
        return 1.0;
    }
    let n = normal * inverseSqrt(len_sq);
    let l0 = vec3<f32>(0.16169041, 0.80845207, -0.56591645);
    let l1 = vec3<f32>(-0.16169041, 0.80845207, 0.56591645);
    return clamp(0.4 + 0.6 * max(dot(n, l0), 0.0) + 0.6 * max(dot(n, l1), 0.0), 0.0, 1.0);
}

fn compute_fog_factor(fog_val: f32) -> f32 {
    if (camera.fog_color.w > 0.0) {
        return clamp(1.0 - exp(-camera.fog_color.w * fog_val), 0.0, 1.0);
    }
    return clamp(fog_val, 0.0, 1.0);
}

fn apply_inline_grade(rgb: vec3<f32>) -> vec3<f32> {
    if (camera.render_params.z > 0.0) {
        let v = vec4<f32>(rgb, 1.0);
        return clamp(
            vec3<f32>(dot(v, camera.grade_r), dot(v, camera.grade_g), dot(v, camera.grade_b)),
            vec3<f32>(0.0),
            vec3<f32>(1.0),
        );
    }
    return rgb;
}

@fragment
fn fs_main(in: DroppedBlockVertexOut) -> @location(0) vec4<f32> {
    let texel = textureSample(atlas_tex, atlas_sampler, in.uv_fog.xy);
    if (texel.a < 0.1) {
        discard;
    }
    let lit = texel.rgb * in.color_shaded;
    let final_rgb = apply_inline_grade(mix(lit, camera.fog_color.rgb, compute_fog_factor(in.uv_fog.z)));
    return vec4<f32>(final_rgb, 1.0);
}
