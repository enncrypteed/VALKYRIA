//! OptiFine / Iris GLSL (`120`/`130`/`150`/`330`/`400`/`450`) -> Vulkan GLSL `450` -> SPIR-V
//! transpiler & disk binary cache backed by `naga::front::glsl` + `naga::back::spv`.

mod cache;
mod discard;
mod initializers;
mod interface;
mod preamble;
mod rewrite;
mod samplers;

pub(super) use discard::synthesize_solid_no_discard_fsh;
use preamble::{build_shared_preamble, build_vertex_inputs_preamble};
use interface::{
    collect_interface_blocks, collect_varyings, find_max_frag_data_index, has_explicit_layout_out,
    is_bare_frag_out_decl, is_glsl_value_type, parse_interface_block_header,
    parse_varying_decl_line, type_location_slots,
};
use discard::synthesize_shadow_terrain_no_discard_fsh;
use initializers::hoist_non_const_global_initializers;
use samplers::lower_sampler_function_params;
use rewrite::{
    alias_shadowtex1_to_shadowtex0_if_compatible, convert_unknown_uniform_to_global,
    is_builtin_optifine_attribute_decl, is_builtin_optifine_uniform_decl,
    is_known_optifine_uniform_name, rewrite_glsl_tokens,
};
use cache::{compute_program_cache_key, store_cached_spv, try_load_cached_spv};

use super::{BufferConfig, ShaderProgramId};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

/// Bump whenever transpiler codegen, vertex layout, or UBO layout changes so stale disk `.spv` caches auto-rebuild.
const COMPILER_CACHE_VERSION: u64 = 25;

/// Vertex input layout expected by each shader stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StageVertexKind {
    Terrain,         // GpuTerrainVertex (16 B + 27-bit first_instance)
    Entity,          // EntityVertex (48 B)
    Particle,        // ParticleVertex (36 B) — Skytextured, Clouds, Weather
    Line,            // LineVertex (28 B) — Skybasic, Basic
    Fullscreen,      // 0 vertex buffers (gl_VertexIndex 0..3) — Deferred, Composite, Final
    GpuEntityBox,    // GpuEntityBoxInstance (64 B per-instance, gl_VertexIndex 0..36)
    GpuExtrudedItem, // ExtrudedVertexIn (24 B per-vertex) + GpuExtrudedItemInstance (96 B per-instance)
    GpuDroppedBlock, // GpuDroppedBlockInstance (32 B SSBO) + GpuDroppedBlockUvSet (128 B SSBO), 0 VBs
    GpuParticle,     // Retained GpuParticleInstance (80 B SSBO) + ParticleGlobals (32 B UBO), 0 VBs
}

impl StageVertexKind {
    fn for_stage(stage: ShaderProgramId) -> Self {
        match stage {
            ShaderProgramId::Shadow
            | ShaderProgramId::GbuffersTerrain
            | ShaderProgramId::GbuffersTerrainSolid
            | ShaderProgramId::GbuffersWater => Self::Terrain,
            ShaderProgramId::GbuffersEntities
            | ShaderProgramId::GbuffersBlock
            | ShaderProgramId::GbuffersHand => Self::Entity,
            ShaderProgramId::GbuffersSkytextured
            | ShaderProgramId::GbuffersClouds
            | ShaderProgramId::GbuffersWeather => Self::Particle,
            ShaderProgramId::GbuffersBasic | ShaderProgramId::GbuffersSkybasic => Self::Line,
            ShaderProgramId::Deferred(_)
            | ShaderProgramId::Composite(_)
            | ShaderProgramId::Final => Self::Fullscreen,
        }
    }
}

#[derive(Clone, Debug)]
struct VaryingDecl {
    interp: String, // "", "flat", "noperspective", "smooth"
    ty: String,     // "vec2", "vec3", "vec4", "float", "int", "mat3", ...
    name: String,
    array_suffix: String, // "" or "[N]"
    location: u32,
}

/// Compiles an OptiFine/Iris `(vsh, fsh)` pair to validated Vulkan SPIR-V bytecode (with optional
/// disk SPIR-V binary cache under `.local/shader_cache/`).
#[allow(clippy::too_many_arguments)]
pub fn compile_optifine_program(
    stage: ShaderProgramId,
    stem: &str,
    pp_vsh: &str,
    pp_fsh: &str,
    draw_buffers: &[u8],
    frag_out_locs: &[u32],
    config: &BufferConfig,
    pack_hash: u64,
    options_hash: u64,
    cache_dir: Option<&Path>,
) -> Result<(Vec<u32>, Vec<u32>, bool), String> {
    Program {
        stage,
        stem,
        vertex: pp_vsh,
        fragment: pp_fsh,
        draw_buffers,
        config,
        pack_hash,
        options_hash,
        cache_dir,
    }
    .compile(frag_out_locs)
}

/// Inputs shared by every layout compiled for a shader stage.
pub(super) struct Program<'a> {
    pub stage: ShaderProgramId,
    pub stem: &'a str,
    pub vertex: &'a str,
    pub fragment: &'a str,
    pub draw_buffers: &'a [u8],
    pub config: &'a BufferConfig,
    pub pack_hash: u64,
    pub options_hash: u64,
    pub cache_dir: Option<&'a Path>,
}

impl Program<'_> {
    fn key(&self, tag: u8, outputs: &[u32], alpha: f32) -> u64 {
        let group = self.stage.custom_texture_stage_group() as usize;
        compute_program_cache_key(
            self.pack_hash, self.options_hash, self.stem, tag, self.draw_buffers,
            outputs, self.config.shadow_hw_filtering, self.config.stage_custom_colortex_mask[group], alpha,
        )
    }

    fn cached(&self, key: u64) -> Option<(Vec<u32>, Vec<u32>)> {
        try_load_cached_spv(self.cache_dir?, key)
    }

    fn store(&self, key: u64, vs: &[u32], fs: &[u32]) {
        if let Some(dir) = self.cache_dir {
            let _ = store_cached_spv(dir, key, vs, fs);
        }
    }

    fn sources(&self, kind: StageVertexKind, fragment: &str, outputs: &[u32]) -> (String, String) {
        transpile_pair_to_vulkan_glsl450(
            self.stage, kind, self.vertex, fragment, self.draw_buffers, outputs, self.config,
        )
    }

    pub(super) fn compile(&self, outputs: &[u32]) -> Result<(Vec<u32>, Vec<u32>, bool), String> {
        let kind = StageVertexKind::for_stage(self.stage);
        let key = self.key(kind as u8, outputs, self.config.effective_alpha_test(self.stage));
        if let Some((vs, fs)) = self.cached(key) {
            return Ok((vs, fs, true));
        }
        let (vertex, fragment) = self.sources(kind, self.fragment, outputs);
        let vs = compile_glsl450_to_spv(&vertex, naga::ShaderStage::Vertex)
            .map_err(|e| format!("VS compile failed: {e}"))?;
        let fs = compile_glsl450_to_spv(&fragment, naga::ShaderStage::Fragment)
            .map_err(|e| format!("FS compile failed: {e}"))?;
        self.store(key, &vs, &fs);
        Ok((vs, fs, false))
    }

    /// The caller can fall back to the main program if an optional variant fails.
    /// Keep the established tag bits so existing shader caches stay readable.
    pub(super) fn extra_vertex(&self, kind: StageVertexKind) -> Option<Vec<u32>> {
        let tag = match (self.stage, kind) {
            (ShaderProgramId::Shadow, StageVertexKind::Entity) => 0x80,
            (ShaderProgramId::Shadow, _) => 0x40,
            _ => 0x20,
        };
        let key = self.key(kind as u8 | tag, &[], 0.0);
        if let Some((vs, _)) = self.cached(key) && !vs.is_empty() {
            return Some(vs);
        }
        let (vertex, _) = self.sources(kind, self.fragment, &[]);
        let vs = compile_glsl450_to_spv(&vertex, naga::ShaderStage::Vertex).ok()?;
        self.store(key, &vs, &[]);
        Some(vs)
    }

    pub(super) fn solid_shadow_fragment(&self) -> Option<Vec<u32>> {
        let stripped = synthesize_shadow_terrain_no_discard_fsh(self.fragment, self.config)?;
        let key = self.key(StageVertexKind::Terrain as u8 | 0x90, &[], 0.0);
        if let Some((_, fs)) = self.cached(key) && !fs.is_empty() {
            return Some(fs);
        }
        let (_, fragment) = self.sources(StageVertexKind::Terrain, &stripped, &[]);
        let fs = compile_glsl450_to_spv(&fragment, naga::ShaderStage::Fragment).ok()?;
        self.store(key, &[], &fs);
        Some(fs)
    }
}

/// Transpiles an OptiFine/Iris GLSL (`120`/`130`/`150`/`330`/`400`/`450`) `(vsh, fsh)` pair into
/// valid Vulkan GLSL `450` compatible with `naga::front::glsl` and our unified descriptor layout.
fn transpile_pair_to_vulkan_glsl450(
    stage: ShaderProgramId,
    vkind: StageVertexKind,
    pp_vsh: &str,
    pp_fsh: &str,
    draw_buffers: &[u8],
    frag_out_locs: &[u32],
    config: &BufferConfig,
) -> (String, String) {
    let v_raw = strip_block_comments_preserve_newlines(pp_vsh);
    let f_raw = strip_block_comments_preserve_newlines(pp_fsh);
    let preamble_vs = build_shared_preamble(stage, config, true);
    let preamble_fs = build_shared_preamble(stage, config, false);
    let v_preamble_macros = collect_defined_macro_names(&preamble_vs);
    let f_preamble_macros = collect_defined_macro_names(&preamble_fs);
    let v_macro_refs: Vec<&str> = v_preamble_macros.iter().map(String::as_str).collect();
    let f_macro_refs: Vec<&str> = f_preamble_macros.iter().map(String::as_str).collect();
    let v_clean = super::preprocess::evaluate_pp_conditionals_and_redefines(&v_raw, &v_macro_refs);
    let f_clean = super::preprocess::evaluate_pp_conditionals_and_redefines(&f_raw, &f_macro_refs);

    // 1. Collect all varyings (`varying` / top-level VS `out` / FS `in`) across both stages so
    //    both sides get identical `layout(location = N)` assignments.
    let mut varyings: BTreeMap<String, VaryingDecl> = BTreeMap::new();
    let v_explicit_outs = collect_varyings(&v_clean, true, &mut varyings);
    let f_explicit_ins = collect_varyings(&f_clean, false, &mut varyings);

    let mut next_loc = 0u32;
    for decl in varyings.values_mut() {
        decl.location = next_loc;
        next_loc += type_location_slots(&decl.ty, &decl.array_suffix);
    }

    // Legacy built-in varyings (`gl_FogFragCoord`, `gl_FrontColor`/`gl_Color`, `gl_TexCoord[0..2]`)
    let uses_fog_frag = v_clean.contains("gl_FogFragCoord") || f_clean.contains("gl_FogFragCoord");
    let uses_legacy_color =
        v_clean.contains("gl_FrontColor") || f_clean.contains("gl_Color");
    let uses_legacy_tc0 = v_clean.contains("gl_TexCoord") || f_clean.contains("gl_TexCoord");

    let fog_loc = next_loc;
    if uses_fog_frag {
        next_loc += 1;
    }
    let col_loc = next_loc;
    if uses_legacy_color {
        next_loc += 1;
    }
    let tc0_loc = next_loc;
    let tc1_loc = next_loc + 1;
    if uses_legacy_tc0 {
        next_loc += 2;
    }

    // GLSL 330/450 `out BlockName { ... } vout;` / `in BlockName { ... } vin;` interface blocks
    let mut iface_blocks: BTreeMap<String, u32> = BTreeMap::new();
    collect_interface_blocks(&v_clean, true, &mut iface_blocks, &mut next_loc);
    collect_interface_blocks(&f_clean, false, &mut iface_blocks, &mut next_loc);

    // 2. Determine fragment output count (`gl_FragData[k]` max index vs `DRAWBUFFERS` count).
    let has_explicit_frag_outs = has_explicit_layout_out(&f_clean);
    let max_frag_data = find_max_frag_data_index(&f_clean);
    let frag_out_count = draw_buffers.len().max(max_frag_data + 1).clamp(1, 8);

    // 3. Emit Vulkan GLSL 450 vertex shader
    let mut vs_out = String::with_capacity(v_clean.len() + 6144);
    vs_out.push_str("#version 450 core\n");
    vs_out.push_str(&preamble_vs);
    vs_out.push_str(&build_uniform_type_overrides(&v_clean));
    vs_out.push_str(&build_saturate_helper_if_needed(&v_clean));
    vs_out.push_str(&build_modf_helper_if_needed(&v_clean));
    vs_out.push_str(&build_vertex_inputs_preamble(vkind, &v_clean));
    vs_out.push_str(&build_attribute_type_overrides(&v_clean));

    // Emit matched varyings as VS `out`
    for decl in varyings.values() {
        let interp = if decl.interp.is_empty() {
            String::new()
        } else {
            format!("{} ", decl.interp)
        };
        vs_out.push_str(&format!(
            "layout(location = {}) {}out {} {}{};\n",
            decl.location, interp, decl.ty, decl.name, decl.array_suffix
        ));
    }
    if uses_fog_frag {
        vs_out.push_str(&format!(
            "layout(location = {fog_loc}) out float _of_v_fog_frag_coord;\n"
        ));
    }
    if uses_legacy_color {
        vs_out.push_str(&format!(
            "layout(location = {col_loc}) out vec4 _of_v_front_color;\n"
        ));
    }
    if uses_legacy_tc0 {
        vs_out.push_str(&format!(
            "layout(location = {tc0_loc}) out vec4 _of_v_texcoord0;\n\
             layout(location = {tc1_loc}) out vec4 _of_v_texcoord1;\n"
        ));
    }

    // Emit user attributes that aren't built-ins as local globals initialized to zero
    let stage_custom_mask =
        config.stage_custom_colortex_mask[stage.custom_texture_stage_group() as usize];
    let non_mip_colortex_mask = !(config.colortex_mip_alloc_mask | stage_custom_mask);
    let (v_body, v_ginit_count) = rewrite_stage_body(
        &v_clean,
        stage,
        true,
        &varyings,
        &iface_blocks,
        &v_explicit_outs,
        frag_out_count,
        has_explicit_frag_outs,
        uses_fog_frag,
        uses_legacy_color,
        uses_legacy_tc0,
        config.shadow_hw_filtering,
        stage_custom_mask,
        non_mip_colortex_mask,
    );
    vs_out.push_str(&v_body);
    vs_out.push_str("\nvoid main() {\n");
    vs_out.push_str("    _of_init_vertex_inputs();\n");
    // Zero-initialize any varying that FS reads but VS might not write
    for decl in varyings.values() {
        if !v_explicit_outs.contains(&decl.name) && decl.array_suffix.is_empty() {
            vs_out.push_str(&format!("    {} = {}(0);\n", decl.name, decl.ty));
        }
    }
    if uses_fog_frag {
        vs_out.push_str("    _of_v_fog_frag_coord = 0.0;\n");
    }
    if uses_legacy_color {
        vs_out.push_str("    _of_v_front_color = _of_gl_Color;\n");
    }
    if uses_legacy_tc0 {
        vs_out.push_str("    _of_v_texcoord0 = _of_gl_MultiTexCoord0;\n");
        vs_out.push_str("    _of_v_texcoord1 = _of_gl_MultiTexCoord1;\n");
    }
    for k in 0..v_ginit_count {
        vs_out.push_str(&format!("    _of_ginit_{k}();\n"));
    }
    vs_out.push_str("    _of_user_main();\n");
    // Exact OpenGL NDC Z [-w, +w] -> Vulkan NDC Z [0, +w] conversion.
    vs_out.push_str("    gl_Position.z = gl_Position.z * 0.5 + gl_Position.w * 0.5;\n");
    vs_out.push_str("}\n");

    // 4. Emit Vulkan GLSL 450 fragment shader
    let mut fs_out = String::with_capacity(f_clean.len() + 6144);
    fs_out.push_str("#version 450 core\n");
    fs_out.push_str(&preamble_fs);
    fs_out.push_str(&build_uniform_type_overrides(&f_clean));
    fs_out.push_str(&build_saturate_helper_if_needed(&f_clean));
    fs_out.push_str(&build_modf_helper_if_needed(&f_clean));

    for decl in varyings.values() {
        let interp = if decl.interp.is_empty() {
            String::new()
        } else {
            format!("{} ", decl.interp)
        };
        fs_out.push_str(&format!(
            "layout(location = {}) {}in {} {}{};\n",
            decl.location, interp, decl.ty, decl.name, decl.array_suffix
        ));
    }
    if uses_fog_frag {
        fs_out.push_str(&format!(
            "layout(location = {fog_loc}) in float _of_v_fog_frag_coord;\n"
        ));
    }
    if uses_legacy_color {
        fs_out.push_str(&format!(
            "layout(location = {col_loc}) in vec4 _of_v_front_color;\n"
        ));
    }
    if uses_legacy_tc0 {
        fs_out.push_str(&format!(
            "layout(location = {tc0_loc}) in vec4 _of_v_texcoord0;\n\
             layout(location = {tc1_loc}) in vec4 _of_v_texcoord1;\n"
        ));
    }
    if !has_explicit_frag_outs {
        let mut used_locs: HashSet<u32> = HashSet::new();
        for i in 0..frag_out_count {
            let loc = if let Some(&mapped) = frag_out_locs.get(i) {
                used_locs.insert(mapped);
                mapped
            } else {
                let mut cand = i as u32;
                while used_locs.contains(&cand) {
                    cand += 1;
                }
                used_locs.insert(cand);
                cand
            };
            fs_out.push_str(&format!(
                "layout(location = {loc}) out vec4 _of_frag_out_{i};\n"
            ));
        }
    }

    let (f_body, f_ginit_count) = rewrite_stage_body(
        &f_clean,
        stage,
        false,
        &varyings,
        &iface_blocks,
        &f_explicit_ins,
        frag_out_count,
        has_explicit_frag_outs,
        uses_fog_frag,
        uses_legacy_color,
        uses_legacy_tc0,
        config.shadow_hw_filtering,
        stage_custom_mask,
        non_mip_colortex_mask,
    );
    fs_out.push_str(&f_body);
    fs_out.push_str("\nvoid main() {\n");
    if !has_explicit_frag_outs {
        for i in 0..frag_out_count {
            fs_out.push_str(&format!("    _of_frag_out_{i} = vec4(0.0, 0.0, 0.0, 1.0);\n"));
        }
    }
    for k in 0..f_ginit_count {
        fs_out.push_str(&format!("    _of_ginit_{k}();\n"));
    }
    fs_out.push_str("    _of_user_main();\n");
    let alpha_test = config.effective_alpha_test(stage);
    if !has_explicit_frag_outs && alpha_test > 0.0 && !stage.is_fullscreen() && !stage.is_shadow() {
        fs_out.push_str(&format!(
            "    if (_of_frag_out_0.a <= {alpha_test:.6}) {{ discard; }}\n"
        ));
    }
    fs_out.push_str("}\n");

    (vs_out, fs_out)
}

fn strip_block_comments_preserve_newlines(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let mut in_block = false;
    while i < bytes.len() {
        if in_block {
            if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                in_block = false;
                i += 2;
                out.push(' ');
            } else {
                if bytes[i] == b'\n' {
                    out.push('\n');
                }
                i += 1;
            }
        } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            in_block = true;
            i += 2;
        } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
    out
}

/// Returns `true` if the active (post-`#ifdef`) fragment shader declares explicit `out` targets
/// rather than legacy `gl_FragColor`/`gl_FragData[N]`.
pub(super) fn fsh_has_explicit_layout_out(pp_fsh: &str) -> bool {
    let clean = super::preprocess::evaluate_pp_conditionals_and_redefines(pp_fsh, &[]);
    has_explicit_layout_out(&clean)
}

/// Returns `true` if the preprocessed vertex shader appears to sample any texture/image buffer
/// (used to narrow Vulkan subpass dependencies to `FRAGMENT_SHADER` when vertex stages never
/// sample render targets, allowing GPU vertex work to overlap with upstream fragment drain).
pub(super) fn vsh_samples_textures(pp_vsh: &str) -> bool {
    let stripped = strip_block_comments_preserve_newlines(pp_vsh);
    let clean = super::preprocess::evaluate_pp_conditionals_and_redefines(&stripped, &[]);
    for line in clean.lines() {
        let code = line.split("//").next().unwrap_or("");
        if code.contains("texture(")
            || code.contains("texture2D(")
            || code.contains("textureLod(")
            || code.contains("texture2DLod(")
            || code.contains("texelFetch(")
            || code.contains("shadow2D")
        {
            return true;
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn rewrite_stage_body(
    src: &str,
    stage: ShaderProgramId,
    is_vertex: bool,
    varyings: &BTreeMap<String, VaryingDecl>,
    iface_blocks: &BTreeMap<String, u32>,
    _stage_varyings: &HashSet<String>,
    frag_out_count: usize,
    has_explicit_frag_outs: bool,
    uses_fog_frag: bool,
    uses_legacy_color: bool,
    uses_legacy_tc0: bool,
    shadow_hw_filtering: bool,
    stage_custom_mask: u16,
    non_mip_colortex_mask: u16,
) -> (String, usize) {
    let mut filtered = String::with_capacity(src.len() + 256);
    let mut brace_depth = 0i32;
    let mut next_bare_frag_out_loc = 0u32;
    let mut shadow_compare_samplers: HashSet<String> = HashSet::new();

    for raw_line in src.lines() {
        let trimmed = raw_line.trim();
        let at_top = brace_depth == 0;
        for ch in trimmed.chars() {
            if ch == '{' {
                brace_depth += 1;
            } else if ch == '}' {
                brace_depth -= 1;
            }
        }
        if trimmed.starts_with("#version") || trimmed.starts_with("#extension") {
            continue;
        }
        if at_top
            && !iface_blocks.is_empty()
            && let Some(bname) = parse_interface_block_header(trimmed, is_vertex)
            && let Some(&bloc) = iface_blocks.get(&bname)
        {
            filtered.push_str(&format!("layout(location = {bloc}) {raw_line}\n"));
            continue;
        }
        let is_layout_in_attr =
            is_vertex && trimmed.starts_with("layout") && trimmed.contains(" in ");
        if at_top && trimmed.ends_with(';') && (!trimmed.contains('(') || is_layout_in_attr) {
            // Auto-assign `layout(location = N)` to bare GLSL 330/400 fragment `out vec4 ...;`
            if !is_vertex && !trimmed.starts_with("layout") && is_bare_frag_out_decl(trimmed) {
                filtered.push_str(&format!("layout(location = {next_bare_frag_out_loc}) {trimmed}\n"));
                next_bare_frag_out_loc += 1;
                continue;
            }
            // Strip user `uniform ...;` declarations for known OptiFine/Iris uniforms & samplers
            // (already injected into `OptifineUniforms` UBO / Set 1 bindings).
            if trimmed.starts_with("uniform ") {
                // Track modern GLSL 330/450 `uniform sampler2DShadow shadowtex0/shadowtex1/shadow/watershadow;`
                // so `texture(shadowtex0, vec3)` compiles cleanly to hardware PCF `sampler2DShadow`.
                if let Some(after_u) = trimmed.strip_prefix("uniform ") {
                    let parts: Vec<&str> = after_u
                        .trim_end_matches(';')
                        .split_whitespace()
                        .filter(|p| !matches!(*p, "lowp" | "mediump" | "highp"))
                        .collect();
                    if parts.len() >= 2 && parts[0] == "sampler2DShadow" {
                        for name_part in parts[1..].join(" ").split(',') {
                            let ident = name_part.trim();
                            if matches!(ident, "shadowtex0" | "shadowtex1" | "shadow" | "watershadow")
                            {
                                shadow_compare_samplers.insert(ident.to_string());
                            }
                        }
                    }
                }
                if is_builtin_optifine_uniform_decl(trimmed) {
                    continue;
                }
                // Unknown custom scalar uniform without binding -> declare as default-zero const/global
                if let Some(fallback_decl) = convert_unknown_uniform_to_global(trimmed) {
                    filtered.push_str(&fallback_decl);
                    filtered.push('\n');
                    continue;
                }
            }
            // Strip `attribute` / VS `in` (or `layout(...) in`) declarations for known OptiFine/Iris
            // attributes (`mc_Entity`, `mc_midTexCoord`, `at_tangent`, `at_midBlock`, `vaPosition`, etc.)
            if trimmed.starts_with("attribute ")
                || (is_vertex
                    && (trimmed.starts_with("in ")
                        || (trimmed.starts_with("layout") && trimmed.contains(" in "))))
            {
                if is_builtin_optifine_attribute_decl(trimmed) {
                    continue;
                }
            }
            // Strip `varying` / top-level VS `out` / FS `in` declarations already emitted with locations
            if !trimmed.starts_with("layout")
                && let Some((_, _, names)) = parse_varying_decl_line(trimmed, is_vertex)
                && names.iter().all(|(n, _)| varyings.contains_key(n))
            {
                continue;
            }
        }
        filtered.push_str(raw_line);
        filtered.push('\n');
    }

    // Lower user-defined functions with `sampler2D` / `sampler2DShadow` parameters into Vulkan
    // GLSL 450 separate `(texture2D, sampler / samplerShadow)` parameter pairs before token/scope
    // rewrites (required by BSL, Complementary, Sildur's, SEUS, Chocapic, Solas, Photon!).
    let lowered_samplers = lower_sampler_function_params(&filtered, stage_custom_mask);

    // Protect struct fields, `.member` accesses, file-scope globals, function parameters, and local
    // variables that shadow OptiFine uniform/sampler macro names (e.g. `struct S { vec3 texture; float shadow; };`,
    // `vec3 shadow = vec3(1.0);`, `vec3 sky(float rainStrength)`, `float near = ...;`) BEFORE token rewrites.
    let sanitized = sanitize_shadowed_uniform_names(&lowered_samplers);

    // Contract exact GLSL left-associative `mat4 * mat4` uniform matrix products (`64` FMAs/vert!)
    // into precomputed CPU UBO matrices / direct player-relative subtraction (100% mathematically
    // identical across Complementary, BSL, Sildur's, SEUS, Photon, Bliss, and MakeUp!).
    let contracted = contract_known_uniform_mat_products(&sanitized, stage, is_vertex);

    // Rewrite tokens safely (word-boundary aware so substrings inside identifiers are untouched!).
    let rewritten = rewrite_glsl_tokens(
        &contracted,
        is_vertex,
        frag_out_count,
        has_explicit_frag_outs,
        uses_fog_frag,
        uses_legacy_color,
        uses_legacy_tc0,
        shadow_hw_filtering,
        &shadow_compare_samplers,
        non_mip_colortex_mask,
    );
    // Because `targets.rs` zero-copy aliases `shadowtex1` to `shadowtex0.view`, collapse
    // `_of_t_shadowtex1` onto `_of_t_shadowtex0` whenever BOTH bindings share the same Naga
    // image class (both compare-only or both sampled-only). This lets the GPU SPIR-V compiler
    // CSE identical `shadowtex0`/`shadowtex1` fetches and fold `shadow1 * 0.9999 > shadow0`
    // branches without violating Naga's single-class-per-binding rule (e.g. `composite1` mixes
    // `texelFetch(shadowtex0, ...)` with `shadow2D(shadowtex1, ...)` and keeps them separate).
    let rewritten = alias_shadowtex1_to_shadowtex0_if_compatible(&rewritten);
    // Hoist non-`const` top-level global initializers (e.g. `vec3 sunVec = GetSunVector();`,
    // `float tAlin = ... ? ... : ...;`, `ivec2 texelCoord = ivec2(gl_FragCoord.xy);`) into
    // in-place `_of_ginit_K()` functions called from `main()` right after `_of_init_vertex_inputs()`.
    // This guarantees:
    //  1) exact macro scope at each declaration site (e.g. before `#define nightVision ...`),
    //  2) vertex inputs/varyings are initialized before globals read them, and
    //  3) `naga::front::glsl` never leaks `LocalVariable` handles during global init validation!
    let (hoisted, ginit_count) = hoist_non_const_global_initializers(&rewritten);
    // Rename `void main()` -> `void _of_user_main()`
    let final_src = rename_main_function(&hoisted);
    (final_src, ginit_count)
}

/// Contracts exact left-associative GLSL `mat4 * mat4` products of constant frame matrices
/// (`shadowModelViewInverse * shadowProjectionInverse * ftransform()`, `shadowProjection * shadowModelView`,
/// `gbufferModelViewInverse * gl_ModelViewMatrix * vec`, `gl_ProjectionMatrix * gbufferModelView`,
/// `gbufferProjection * gbufferModelView`) into precomputed CPU matrices or exact camera-relative
/// subtraction (`3` SUBs instead of `96` FMAs per vertex!).
fn contract_known_uniform_mat_products(
    src: &str,
    stage: ShaderProgramId,
    is_vertex: bool,
) -> String {
    let is_shadow = stage == ShaderProgramId::Shadow;
    let is_world_gbuf = !is_shadow && !stage.is_fullscreen();
    if !src.contains("shadowProjection")
        && !src.contains("gbufferModelView")
        && !src.contains("shadowModelViewInverse")
    {
        return src.to_string();
    }
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + 64);
    let mut i = 0usize;

    #[inline]
    fn skip_ws(bytes: &[u8], mut p: usize) -> usize {
        while p < bytes.len() && matches!(bytes[p], b' ' | b'\t' | b'\r' | b'\n') {
            p += 1;
        }
        p
    }
    #[inline]
    fn read_ident(src: &str, p: usize) -> Option<(&str, usize)> {
        let bytes = src.as_bytes();
        if p >= bytes.len() || !(bytes[p].is_ascii_alphabetic() || bytes[p] == b'_') {
            return None;
        }
        let mut e = p + 1;
        while e < bytes.len() && (bytes[e].is_ascii_alphanumeric() || bytes[e] == b'_') {
            e += 1;
        }
        Some((&src[p..e], e))
    }
    #[inline]
    fn prev_non_ws(bytes: &[u8], mut p: usize) -> Option<u8> {
        while p > 0 {
            p -= 1;
            if !matches!(bytes[p], b' ' | b'\t' | b'\r' | b'\n') {
                return Some(bytes[p]);
            }
        }
        None
    }

    while i < len {
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            let start = i;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            out.push_str(&src[start..i]);
            continue;
        }
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            let Some((id1, p1)) = read_ident(src, i) else {
                out.push(bytes[i] as char);
                i += 1;
                continue;
            };
            // Only contract when `id1` is NOT preceded by `*`, `/`, or `.` so GLSL left-associativity
            // guarantees `(id1 * id2)` is the exact parenthesized AST product.
            let left_ok = !matches!(prev_non_ws(bytes, start), Some(b'*' | b'/' | b'.'));
            if left_ok {
                let s1 = skip_ws(bytes, p1);
                if s1 < len && bytes[s1] == b'*' && bytes.get(s1 + 1) != Some(&b'=') {
                    let s2 = skip_ws(bytes, s1 + 1);
                    if let Some((id2, p2)) = read_ident(src, s2) {
                        // 1) Shadow: `shadowModelViewInverse * shadowProjectionInverse * ftransform()`
                        //    -> exact `vec4(_of_gl_Vertex.xyz - of_u.u_cameraPosition.xyz, 1.0)`!
                        if is_vertex
                            && is_shadow
                            && id1 == "shadowModelViewInverse"
                            && id2 == "shadowProjectionInverse"
                        {
                            let s3 = skip_ws(bytes, p2);
                            if s3 < len && bytes[s3] == b'*' && bytes.get(s3 + 1) != Some(&b'=') {
                                let s4 = skip_ws(bytes, s3 + 1);
                                if let Some((id3, p3)) = read_ident(src, s4)
                                    && id3 == "ftransform"
                                {
                                    let s5 = skip_ws(bytes, p3);
                                    if s5 < len && bytes[s5] == b'(' {
                                        let s6 = skip_ws(bytes, s5 + 1);
                                        if s6 < len && bytes[s6] == b')' {
                                            let s7 = skip_ws(bytes, s6 + 1);
                                            if !matches!(bytes.get(s7), Some(b'.' | b'[')) {
                                                out.push_str(
                                                    "vec4(_of_gl_Vertex.xyz - of_u.u_cameraPosition.xyz, 1.0)",
                                                );
                                                i = s6 + 1;
                                                continue;
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        // 2) World G-buffers: `gbufferModelViewInverse * gl_ModelViewMatrix * <vec_ident>`
                        //    Since `gl_ModelViewMatrix == gbufferModelView * T(-cameraPosition)`,
                        //    the exact product is `T(-cameraPosition) * v`!
                        if is_vertex
                            && is_world_gbuf
                            && id1 == "gbufferModelViewInverse"
                            && (id2 == "gl_ModelViewMatrix" || id2 == "modelViewMatrix")
                        {
                            let s3 = skip_ws(bytes, p2);
                            if s3 < len && bytes[s3] == b'*' && bytes.get(s3 + 1) != Some(&b'=') {
                                let s4 = skip_ws(bytes, s3 + 1);
                                if let Some((id3, p3)) = read_ident(src, s4) {
                                    let s5 = skip_ws(bytes, p3);
                                    if !matches!(bytes.get(s5), Some(b'(' | b'.' | b'[')) {
                                        if id3 == "gl_Vertex" {
                                            out.push_str(
                                                "vec4(_of_gl_Vertex.xyz - of_u.u_cameraPosition.xyz, 1.0)",
                                            );
                                        } else {
                                            out.push_str("vec4((");
                                            out.push_str(id3);
                                            out.push_str(").xyz - of_u.u_cameraPosition.xyz * (");
                                            out.push_str(id3);
                                            out.push_str(").w, (");
                                            out.push_str(id3);
                                            out.push_str(").w)");
                                        }
                                        i = p3;
                                        continue;
                                    }
                                }
                            }
                        }

                        // 3) `shadowProjection * shadowModelView` -> `of_u.u_shadowViewProj`
                        if id1 == "shadowProjection" && id2 == "shadowModelView" {
                            let s3 = skip_ws(bytes, p2);
                            if !matches!(bytes.get(s3), Some(b'.' | b'[')) {
                                out.push_str("of_u.u_shadowViewProj");
                                i = p2;
                                continue;
                            }
                        }

                        // 4) `gbufferProjection * gbufferModelView` or (on world G-buffers)
                        //    `gl_ProjectionMatrix * gbufferModelView` -> `of_u.u_gbufferViewProj`
                        if id2 == "gbufferModelView"
                            && (id1 == "gbufferProjection"
                                || (is_world_gbuf
                                    && (id1 == "gl_ProjectionMatrix"
                                        || id1 == "projectionMatrix")))
                        {
                            let s3 = skip_ws(bytes, p2);
                            if !matches!(bytes.get(s3), Some(b'.' | b'[')) {
                                out.push_str("of_u.u_gbufferViewProj");
                                i = p2;
                                continue;
                            }
                        }
                    }
                }
            }
            out.push_str(id1);
            i = p1;
            continue;
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

/// Emits `#undef`/`#define` type adapters when a pack declares an integer OptiFine uniform with
/// a float/vec2 type (common in GLSL 120 packs, e.g. `uniform float worldTime;`, `uniform vec2 atlasSize;`).
fn build_uniform_type_overrides(src: &str) -> String {
    let mut out = String::new();
    let mut emitted = HashSet::new();
    for raw_line in src.lines() {
        let trimmed = raw_line.trim();
        let Some(after_u) = trimmed.strip_prefix("uniform ") else {
            continue;
        };
        if !trimmed.ends_with(';') || trimmed.contains('(') {
            continue;
        }
        let body = after_u.trim_end_matches(';').trim();
        let toks: Vec<&str> = body.split_whitespace().collect();
        if toks.len() < 2 {
            continue;
        }
        let mut idx = 0usize;
        while idx < toks.len() && matches!(toks[idx], "highp" | "mediump" | "lowp") {
            idx += 1;
        }
        if idx + 1 >= toks.len() {
            continue;
        }
        let ty = toks[idx];
        let names_str = toks[idx + 1..].join(" ");
        for part in names_str.split(',') {
            let name = part.split(['=', '[']).next().unwrap_or("").trim();
            if !emitted.insert(name.to_string()) {
                continue;
            }
            let override_expr: Option<&str> = match (ty, name) {
                ("float", "worldTime") => Some("float(of_u.u_timeInts.x)"),
                ("float", "worldDay") => Some("float(of_u.u_timeInts.y)"),
                ("float", "moonPhase") => Some("float(of_u.u_timeInts.z)"),
                ("float", "frameCounter") => Some("float(of_u.u_timeInts.w)"),
                ("float", "isEyeInWater") => Some("float(of_u.u_stateInts.x)"),
                ("float", "hideGUI") => Some("float(of_u.u_stateInts.y)"),
                ("float", "entityId") => Some("float(of_u.u_stateInts.z)"),
                ("float", "blockEntityId") => Some("float(of_u.u_stateInts.w)"),
                ("float", "heldItemId") => Some("float(of_u.u_heldItems.x)"),
                ("float", "heldBlockLightValue") => Some("float(of_u.u_heldItems.y)"),
                ("float", "heldItemId2") => Some("float(of_u.u_heldItems.z)"),
                ("float", "heldBlockLightValue2") => Some("float(of_u.u_heldItems.w)"),
                ("vec2", "atlasSize") => Some("(of_u.u_atlasAndShadow.xy)"),
                ("vec2", "eyeBrightness") => Some("vec2(of_u.u_eyeBrightness.xy)"),
                ("vec2", "eyeBrightnessSmooth") => Some("vec2(of_u.u_eyeBrightness.zw)"),
                ("int", "viewWidth") => Some("int(of_u.u_viewportAndDt.x)"),
                ("int", "viewHeight") => Some("int(of_u.u_viewportAndDt.y)"),
                ("float", "shadowMapResolution") => Some("(of_u.u_atlasAndShadow.z)"),
                ("int", "shadowMapResolution") => Some("int(of_u.u_atlasAndShadow.z)"),
                ("float", "shadowDistance") => Some("(of_u.u_atlasAndShadow.w)"),
                _ => None,
            };
            if let Some(expr) = override_expr {
                out.push_str(&format!("#undef {name}\n#define {name} {expr}\n"));
            }
        }
    }
    out
}

/// Emits `#undef`/`#define` adapters when an Iris 1.6+ Core-Profile vertex shader declares a
/// built-in vertex attribute with an alternate vector width/type (e.g. `in vec2 vaUV2;`,
/// `in vec4 vaPosition;`, `in vec4 at_midBlock;`, `in vec2 mc_Entity;`).
fn build_attribute_type_overrides(src: &str) -> String {
    let mut out = String::new();
    let mut emitted = HashSet::new();
    for raw_line in src.lines() {
        let trimmed = raw_line.trim();
        if !trimmed.ends_with(';') || trimmed.contains('(') && !trimmed.starts_with("layout") {
            continue;
        }
        let body = if let Some(rest) = trimmed.strip_prefix("attribute ") {
            rest
        } else if let Some(rest) = trimmed.strip_prefix("in ") {
            rest
        } else if trimmed.starts_with("layout")
            && let Some(pos) = trimmed.find(" in ")
        {
            &trimmed[pos + 4..]
        } else {
            continue;
        };
        let toks: Vec<&str> = body.trim_end_matches(';').split_whitespace().collect();
        if toks.len() < 2 {
            continue;
        }
        let mut idx = 0usize;
        while idx < toks.len() && matches!(toks[idx], "highp" | "mediump" | "lowp") {
            idx += 1;
        }
        if idx + 1 >= toks.len() {
            continue;
        }
        let ty = toks[idx];
        let name = toks[idx + 1].split(['=', '[']).next().unwrap_or("").trim();
        if !emitted.insert(name.to_string()) {
            continue;
        }
        let override_expr: Option<&str> = match (ty, name) {
            ("vec4", "vaPosition") => Some("_of_gl_Vertex"),
            ("vec2", "vaUV2") => Some("(_of_gl_MultiTexCoord1.xy)"),
            ("vec4", "at_midBlock") => Some("vec4(_of_at_midBlock, 0.0)"),
            ("vec3", "mc_Entity") => Some("(_of_mc_Entity.xyz)"),
            ("vec2", "mc_Entity") => Some("(_of_mc_Entity.xy)"),
            ("vec2", "mc_midTexCoord") => Some("(_of_mc_midTexCoord.xy)"),
            _ => None,
        };
        if let Some(expr) = override_expr {
            out.push_str(&format!("#undef {name}\n#define {name} {expr}\n"));
        }
    }
    out
}

/// Emits overloaded `saturate(...)` helpers when a pack calls `saturate(...)` without defining it.
fn build_saturate_helper_if_needed(src: &str) -> String {
    if !src.contains("saturate(") {
        return String::new();
    }
    let defines_own = src.lines().any(|l| {
        let t = l.trim();
        t.starts_with("#define saturate")
            || t.starts_with("float saturate(")
            || t.starts_with("vec2 saturate(")
            || t.starts_with("vec3 saturate(")
            || t.starts_with("vec4 saturate(")
    });
    if defines_own {
        return String::new();
    }
    "\nfloat saturate(float x) { return clamp(x, 0.0, 1.0); }\n\
     vec2 saturate(vec2 x) { return clamp(x, vec2(0.0), vec2(1.0)); }\n\
     vec3 saturate(vec3 x) { return clamp(x, vec3(0.0), vec3(1.0)); }\n\
     vec4 saturate(vec4 x) { return clamp(x, vec4(0.0), vec4(1.0)); }\n"
        .to_string()
}

/// Emits standard GLSL 130+ `modf(x, out i)` polyfills when used (`naga::front::glsl` lacks `modf`).
fn build_modf_helper_if_needed(src: &str) -> String {
    if !src.contains("modf(") {
        return String::new();
    }
    "\nfloat modf(float x, out float i) { i = trunc(x); return x - i; }\n\
     vec2 modf(vec2 x, out vec2 i) { i = trunc(x); return x - i; }\n\
     vec3 modf(vec3 x, out vec3 i) { i = trunc(x); return x - i; }\n\
     vec4 modf(vec4 x, out vec4 i) { i = trunc(x); return x - i; }\n"
        .to_string()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TokKind {
    Ident,
    Punct,
    Other,
}

struct GlslTok {
    kind: TokKind,
    text: String,
    is_pp_line: bool,
}

fn tokenize_glsl(src: &str) -> Vec<GlslTok> {
    let bytes = src.as_bytes();
    let mut toks = Vec::with_capacity(src.len() / 3);
    let mut i = 0usize;
    let mut line_start = true;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            toks.push(GlslTok {
                kind: TokKind::Other,
                text: "\n".to_string(),
                is_pp_line: false,
            });
            i += 1;
            line_start = true;
            continue;
        }
        if line_start && (b == b' ' || b == b'\t' || b == b'\r') {
            let start = i;
            while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\r') {
                i += 1;
            }
            toks.push(GlslTok {
                kind: TokKind::Other,
                text: src[start..i].to_string(),
                is_pp_line: false,
            });
            continue;
        }
        if line_start && b == b'#' {
            let start = i;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            toks.push(GlslTok {
                kind: TokKind::Other,
                text: src[start..i].to_string(),
                is_pp_line: true,
            });
            line_start = false;
            continue;
        }
        line_start = false;
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            toks.push(GlslTok {
                kind: TokKind::Ident,
                text: src[start..i].to_string(),
                is_pp_line: false,
            });
        } else if matches!(
            b,
            b'(' | b')' | b'{' | b'}' | b'[' | b']' | b';' | b',' | b'.' | b'='
        ) {
            toks.push(GlslTok {
                kind: TokKind::Punct,
                text: (b as char).to_string(),
                is_pp_line: false,
            });
            i += 1;
        } else {
            let start = i;
            i += 1;
            while i < bytes.len()
                && bytes[i] != b'\n'
                && !(bytes[i].is_ascii_alphabetic() || bytes[i] == b'_')
                && !matches!(
                    bytes[i],
                    b'(' | b')' | b'{' | b'}' | b'[' | b']' | b';' | b',' | b'.' | b'='
                )
            {
                i += 1;
            }
            toks.push(GlslTok {
                kind: TokKind::Other,
                text: src[start..i].to_string(),
                is_pp_line: false,
            });
        }
    }
    toks
}

/// Scope-aware lexical renamer that protects GLSL function parameters & local variables whose
/// names collide with OptiFine uniform/sampler macros (e.g. `float shadow = 1.0;`,
/// `vec3 evalSky(float rainStrength)`, `float near = 0.05, far = 256.0;`).
fn sanitize_shadowed_uniform_names(src: &str) -> String {
    let mut toks = tokenize_glsl(src);
    let next_sig = |toks: &[GlslTok], mut idx: usize| -> Option<usize> {
        while idx < toks.len() {
            let t = &toks[idx];
            if t.kind != TokKind::Other || (!t.is_pp_line && !t.text.trim().is_empty()) {
                return Some(idx);
            }
            idx += 1;
        }
        None
    };
    let prev_sig = |toks: &[GlslTok], mut idx: usize| -> Option<usize> {
        while idx > 0 {
            idx -= 1;
            let t = &toks[idx];
            if t.kind != TokKind::Other || (!t.is_pp_line && !t.text.trim().is_empty()) {
                return Some(idx);
            }
        }
        None
    };

    let mut scopes: Vec<std::collections::HashMap<String, String>> = vec![Default::default()];
    let mut user_struct_types: HashSet<String> = HashSet::new();
    let mut pending_fn_params: Option<std::collections::HashMap<String, String>> = None;
    let mut pending_decl_add: Vec<(String, String)> = Vec::new();
    let mut pending_struct_body = false;
    let mut struct_brace_depth: i32 = 0;
    let mut paren_depth: i32 = 0;
    let mut in_local_decl = false;
    let mut decl_expect_name = false;
    let mut decl_paren_base: i32 = 0;

    let mut i = 0usize;
    while i < toks.len() {
        if toks[i].is_pp_line {
            i += 1;
            continue;
        }
        if toks[i].kind == TokKind::Punct {
            match toks[i].text.as_str() {
                "{" => {
                    if pending_struct_body || struct_brace_depth > 0 {
                        pending_struct_body = false;
                        struct_brace_depth += 1;
                    } else {
                        let mut new_scope = pending_fn_params.take().unwrap_or_default();
                        for (k, v) in pending_decl_add.drain(..) {
                            new_scope.insert(k, v);
                        }
                        scopes.push(new_scope);
                    }
                    in_local_decl = false;
                    decl_expect_name = false;
                    i += 1;
                    continue;
                }
                "}" => {
                    if struct_brace_depth > 0 {
                        struct_brace_depth -= 1;
                    } else if scopes.len() > 1 {
                        scopes.pop();
                    }
                    pending_fn_params = None;
                    pending_decl_add.clear();
                    in_local_decl = false;
                    decl_expect_name = false;
                    i += 1;
                    continue;
                }
                ";" => {
                    if struct_brace_depth == 0 {
                        if let Some(cur) = scopes.last_mut() {
                            for (k, v) in pending_decl_add.drain(..) {
                                cur.insert(k, v);
                            }
                        }
                    } else {
                        pending_decl_add.clear();
                    }
                    pending_struct_body = false;
                    pending_fn_params = None;
                    in_local_decl = false;
                    decl_expect_name = false;
                    i += 1;
                    continue;
                }
                "," if in_local_decl && paren_depth == decl_paren_base => {
                    if struct_brace_depth == 0 {
                        if let Some(cur) = scopes.last_mut() {
                            for (k, v) in pending_decl_add.drain(..) {
                                cur.insert(k, v);
                            }
                        }
                    } else {
                        pending_decl_add.clear();
                    }
                    decl_expect_name = true;
                    i += 1;
                    continue;
                }
                "(" => {
                    // Check for top-level function parameter list: `<ret> <fnName> ( ... ) {` or `;`
                    if scopes.len() == 1 && paren_depth == 0 {
                        let is_fn_hdr = prev_sig(&toks, i)
                            .and_then(|fn_idx| {
                                if toks[fn_idx].kind == TokKind::Ident {
                                    prev_sig(&toks, fn_idx).map(|ret_idx| {
                                        toks[ret_idx].kind == TokKind::Ident
                                            && !matches!(
                                                toks[ret_idx].text.as_str(),
                                                "if" | "else"
                                                    | "for"
                                                    | "while"
                                                    | "do"
                                                    | "switch"
                                                    | "case"
                                                    | "return"
                                                    | "struct"
                                                    | "layout"
                                                    | "uniform"
                                                    | "in"
                                                    | "out"
                                                    | "inout"
                                                    | "varying"
                                                    | "attribute"
                                                    | "const"
                                            )
                                    })
                                } else {
                                    None
                                }
                            })
                            .unwrap_or(false);
                        if is_fn_hdr {
                            // Find matching `)`
                            let mut pd = 1i32;
                            let mut close = i + 1;
                            while close < toks.len() && pd > 0 {
                                if toks[close].kind == TokKind::Punct {
                                    if toks[close].text == "(" {
                                        pd += 1;
                                    } else if toks[close].text == ")" {
                                        pd -= 1;
                                        if pd == 0 {
                                            break;
                                        }
                                    }
                                }
                                close += 1;
                            }
                            let follows_body = next_sig(&toks, close + 1)
                                .is_some_and(|ni| toks[ni].kind == TokKind::Punct && toks[ni].text == "{");
                            let follows_proto = next_sig(&toks, close + 1)
                                .is_some_and(|ni| toks[ni].kind == TokKind::Punct && toks[ni].text == ";");
                            if close < toks.len() && (follows_body || follows_proto) {
                                let mut params_map = std::collections::HashMap::new();
                                // Split param segments between `i + 1..close` by top-level `,`
                                let mut seg_start = i + 1;
                                let mut k = i + 1;
                                let mut sub_p = 0i32;
                                while k <= close {
                                    let is_sep = k == close
                                        || (sub_p == 0
                                            && toks[k].kind == TokKind::Punct
                                            && toks[k].text == ",");
                                    if k < close && toks[k].kind == TokKind::Punct {
                                        if toks[k].text == "(" || toks[k].text == "[" {
                                            sub_p += 1;
                                        } else if toks[k].text == ")" || toks[k].text == "]" {
                                            sub_p -= 1;
                                        }
                                    }
                                    if is_sep {
                                        let idents: Vec<usize> = (seg_start..k)
                                            .filter(|&ti| toks[ti].kind == TokKind::Ident)
                                            .collect();
                                        if idents.len() >= 2 {
                                            let pname_idx = *idents.last().unwrap();
                                            let pname = toks[pname_idx].text.clone();
                                            if is_known_optifine_uniform_name(&pname) {
                                                let renamed = format!("_of_loc_{pname}");
                                                toks[pname_idx].text = renamed.clone();
                                                params_map.insert(pname, renamed);
                                            }
                                        }
                                        seg_start = k + 1;
                                    }
                                    k += 1;
                                }
                                if follows_body && !params_map.is_empty() {
                                    pending_fn_params = Some(params_map);
                                }
                                i = close + 1;
                                continue;
                            }
                        }
                    }
                    paren_depth += 1;
                    i += 1;
                    continue;
                }
                ")" => {
                    paren_depth = (paren_depth - 1).max(0);
                    i += 1;
                    continue;
                }
                _ => {
                    i += 1;
                    continue;
                }
            }
        }

        if toks[i].kind == TokKind::Ident {
            // Detect `struct TypeName { ... }` definitions so field names colliding with OptiFine
            // uniform/sampler macros (`s.shadow`, `s.wetness`, `s.texture`, `s.fogColor`, ...) are
            // safely renamed to `_of_fld_<name>` without polluting lexical variable scopes.
            if toks[i].text == "struct" && paren_depth == 0 {
                if let Some(ni) = next_sig(&toks, i + 1) {
                    if toks[ni].kind == TokKind::Ident {
                        if let Some(n2) = next_sig(&toks, ni + 1)
                            && toks[n2].kind == TokKind::Punct
                            && toks[n2].text == "{"
                        {
                            user_struct_types.insert(toks[ni].text.clone());
                            pending_struct_body = true;
                        }
                    } else if toks[ni].kind == TokKind::Punct && toks[ni].text == "{" {
                        pending_struct_body = true;
                    }
                }
                i += 1;
                continue;
            }

            // Member access after `.`: rename any field name that collides with a `#define`d
            // OptiFine uniform/sampler macro (`s.shadow` -> `s._of_fld_shadow`, `s.texture` -> `s._of_fld_texture`)
            // so the GLSL preprocessor never macro-expands struct fields.
            let after_dot = prev_sig(&toks, i)
                .is_some_and(|pi| toks[pi].kind == TokKind::Punct && toks[pi].text == ".");
            if after_dot {
                if is_known_optifine_uniform_name(&toks[i].text) {
                    toks[i].text = format!("_of_fld_{}", toks[i].text);
                }
                i += 1;
                continue;
            }

            // Detect variable declarations inside struct bodies, function bodies, OR file scope
            // (excluding `uniform`/`in`/`out`/`varying`/`attribute` & function headers):
            // e.g. `float shadow = ...;`, `vec3 fogColor = ...;`, `Surface shadow;`, `struct S { float wetness; };`
            if !in_local_decl
                && (is_glsl_value_type(&toks[i].text) || user_struct_types.contains(&toks[i].text))
            {
                let prev_allows_decl = match prev_sig(&toks, i) {
                    None => true,
                    Some(pi) => {
                        (toks[pi].kind == TokKind::Punct
                            && matches!(toks[pi].text.as_str(), ";" | "{" | "}" | "("))
                            || (toks[pi].kind == TokKind::Ident
                                && matches!(
                                    toks[pi].text.as_str(),
                                    "const" | "highp" | "mediump" | "lowp"
                                ))
                    }
                };
                if prev_allows_decl
                    && let Some(ni) = next_sig(&toks, i + 1)
                    && toks[ni].kind == TokKind::Ident
                {
                    let not_call = next_sig(&toks, ni + 1)
                        .is_none_or(|n2| !(toks[n2].kind == TokKind::Punct && toks[n2].text == "("));
                    if not_call {
                        in_local_decl = true;
                        decl_expect_name = true;
                        decl_paren_base = paren_depth;
                        i += 1;
                        continue;
                    }
                }
            }

            if in_local_decl && decl_expect_name {
                decl_expect_name = false;
                let vname = toks[i].text.clone();
                if is_known_optifine_uniform_name(&vname) {
                    if struct_brace_depth > 0 {
                        toks[i].text = format!("_of_fld_{vname}");
                    } else {
                        let renamed = format!("_of_loc_{vname}");
                        toks[i].text = renamed.clone();
                        pending_decl_add.push((vname, renamed));
                    }
                }
                i += 1;
                continue;
            }

            // Replace identifier if shadowed in any active lexical scope (not inside struct decls)
            if struct_brace_depth == 0 {
                let cur_name = &toks[i].text;
                for scope in scopes.iter().rev() {
                    if let Some(renamed) = scope.get(cur_name) {
                        toks[i].text = renamed.clone();
                        break;
                    }
                }
            }
        }
        i += 1;
    }

    let mut out = String::with_capacity(src.len() + 128);
    for t in toks {
        out.push_str(&t.text);
    }
    out
}

fn find_matching_delimiter(bytes: &[u8], open_idx: usize, open: u8, close: u8) -> Option<usize> {
    let mut depth = 0i32;
    for (i, &byte) in bytes.iter().enumerate().skip(open_idx) {
        if byte == open {
            depth += 1;
        } else if byte == close {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

fn find_matching_paren(bytes: &[u8], open_idx: usize) -> Option<usize> {
    find_matching_delimiter(bytes, open_idx, b'(', b')')
}

fn find_matching_bracket(bytes: &[u8], open_idx: usize) -> Option<usize> {
    find_matching_delimiter(bytes, open_idx, b'[', b']')
}

fn collect_defined_macro_names(src: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in src.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("#define") {
            let rest = rest.trim_start();
            let end = rest
                .find(|c: char| c.is_ascii_whitespace() || c == '(')
                .unwrap_or(rest.len());
            if end > 0 {
                names.push(rest[..end].to_string());
            }
        }
    }
    names
}

fn rename_main_function(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len() + 16);
    let mut i = 0usize;
    let mut brace_depth = 0i32;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            brace_depth += 1;
        } else if bytes[i] == b'}' {
            brace_depth -= 1;
        }
        if brace_depth == 0 && bytes[i..].starts_with(b"main") {
            let prev_ok = i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            let after = i + 4;
            let next_ok =
                after >= bytes.len() || !(bytes[after].is_ascii_alphanumeric() || bytes[after] == b'_');
            if prev_ok && next_ok {
                // Verify followed by `(`
                let mut j = after;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if bytes.get(j) == Some(&b'(') {
                    out.push_str("_of_user_main");
                    i = after;
                    continue;
                }
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

/// Parses Vulkan GLSL `450` via `naga::front::glsl` and compiles to validated SPIR-V bytecode.
pub fn compile_glsl450_to_spv(
    glsl_src: &str,
    stage: naga::ShaderStage,
) -> Result<Vec<u32>, String> {
    let mut frontend = naga::front::glsl::Frontend::default();
    let opts = naga::front::glsl::Options::from(stage);
    let module = frontend.parse(&opts, glsl_src).map_err(|errs| {
        let mut msg = String::new();
        for e in errs.errors.iter().take(6) {
            if !msg.is_empty() {
                msg.push_str("; ");
            }
            let loc_hint = e
                .meta
                .to_range()
                .map(|r| {
                    let start = r.start.min(glsl_src.len());
                    let end = r.end.min(glsl_src.len());
                    let line_no = glsl_src[..start].bytes().filter(|&b| b == b'\n').count() + 1;
                    let line_start = glsl_src[..start].rfind('\n').map_or(0, |p| p + 1);
                    let line_end = glsl_src[start..]
                        .find('\n')
                        .map_or(glsl_src.len(), |p| start + p);
                    let snippet: String = glsl_src[line_start..line_end].trim().chars().take(96).collect();
                    let tok = glsl_src.get(start..end).unwrap_or("");
                    format!(" [L{line_no} `{tok}` in `{snippet}`]")
                })
                .unwrap_or_default();
            msg.push_str(&format!("{:?}{}", e.kind, loc_hint));
        }
        msg
    })?;
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .map_err(|e| format!("naga validate: {e}"))?;

    let spv_opts = naga::back::spv::Options {
        lang_version: (1, 0),
        flags: naga::back::spv::WriterFlags::FORCE_POINT_SIZE,
        bounds_check_policies: naga::proc::BoundsCheckPolicies {
            index: naga::proc::BoundsCheckPolicy::Unchecked,
            buffer: naga::proc::BoundsCheckPolicy::Unchecked,
            image_load: naga::proc::BoundsCheckPolicy::Unchecked,
            binding_array: naga::proc::BoundsCheckPolicy::Unchecked,
        },
        ..Default::default()
    };
    naga::back::spv::write_vec(&module, &info, &spv_opts, None)
        .map_err(|e| format!("naga spv write: {e}"))
}
