//! Adapt built-in uniforms, attributes and GLSL expressions to the Vulkan layout.
use super::{HashSet, find_matching_bracket, find_matching_paren};
use super::interface::{is_glsl_value_type, is_ident};

pub(super) fn is_builtin_optifine_uniform_decl(trimmed: &str) -> bool {
    let body = trimmed.trim_start_matches("uniform ").trim_end_matches(';').trim();
    let toks: Vec<&str> = body.split_whitespace().collect();
    let mut idx = 0usize;
    while idx < toks.len() && matches!(toks[idx], "highp" | "mediump" | "lowp") {
        idx += 1;
    }
    if idx + 1 >= toks.len() {
        return false;
    }
    let ty = toks[idx];
    if ty.starts_with("sampler") || ty.starts_with("isampler") || ty.starts_with("usampler") {
        return true;
    }
    let names_str = toks[idx + 1..].join(" ");
    names_str.split(',').all(|part| {
        let name = part
            .split(['=', '['])
            .next()
            .unwrap_or("")
            .trim();
        is_known_optifine_uniform_name(name)
    })
}

pub(super) fn is_known_optifine_uniform_name(name: &str) -> bool {
    matches!(
        name,
        "gbufferModelView"
            | "gbufferModelViewInverse"
            | "gbufferProjection"
            | "gbufferProjectionInverse"
            | "gbufferPreviousModelView"
            | "gbufferPreviousProjection"
            | "shadowModelView"
            | "shadowModelViewInverse"
            | "shadowProjection"
            | "shadowProjectionInverse"
            | "modelViewMatrix"
            | "modelViewMatrixInverse"
            | "modelViewProjectionMatrix"
            | "projectionMatrix"
            | "projectionMatrixInverse"
            | "normalMatrix"
            | "chunkOffset"
            | "cameraPosition"
            | "cameraPositionInt"
            | "cameraPositionFract"
            | "previousCameraPosition"
            | "previousCameraPositionInt"
            | "previousCameraPositionFract"
            | "relativeEyePosition"
            | "cloudHeight"
            | "eyeAltitude"
            | "darknessFactor"
            | "darknessLightFactor"
            | "playerMood"
            | "biome_precipitation"
            | "biome_category"
            | "centerDepthSmooth"
            | "sunPosition"
            | "moonPosition"
            | "shadowLightPosition"
            | "upPosition"
            | "sunAngle"
            | "shadowAngle"
            | "rainStrength"
            | "thunderStrength"
            | "wetness"
            | "dryness"
            | "skyColor"
            | "fogColor"
            | "fogDensity"
            | "fogStart"
            | "fogEnd"
            | "fogMode"
            | "fogShape"
            | "near"
            | "far"
            | "viewWidth"
            | "viewHeight"
            | "aspectRatio"
            | "frameTime"
            | "frameTimeSmooth"
            | "frameTimeCounter"
            | "framemod2"
            | "framemod4"
            | "framemod8"
            | "framemod600"
            | "eyeBrightnessM"
            | "eyeBrightnessM2"
            | "rainFactor"
            | "isEyeInCave"
            | "inDry"
            | "inRainy"
            | "inSnowy"
            | "starter"
            | "velocity"
            | "maxBlindnessDarkness"
            | "eyePosition"
            | "playerLookVector"
            | "lightningBoltPosition"
            | "currentRenderedItemId"
            | "heavyFog"
            | "isElytraFlying"
            | "inNetherWastes"
            | "inCrimsonForest"
            | "inWarpedForest"
            | "inBasaltDeltas"
            | "inSoulValley"
            | "inPaleGarden"
            | "inSulfurCaves"
            | "inIceCaves"
            | "nightVision"
            | "blindness"
            | "screenBrightness"
            | "alphaTestRef"
            | "entityColor"
            | "atlasSize"
            | "worldTime"
            | "worldDay"
            | "moonPhase"
            | "frameCounter"
            | "eyeBrightness"
            | "eyeBrightnessSmooth"
            | "heldItemId"
            | "heldBlockLightValue"
            | "heldItemId2"
            | "heldBlockLightValue2"
            | "isEyeInWater"
            | "hideGUI"
            | "entityId"
            | "blockEntityId"
            | "renderStage"
            | "shadowMapResolution"
            | "shadowDistance"
            | "texture"
            | "gtexture"
            | "tex"
            | "lightmap"
            | "normals"
            | "specular"
            | "noisetex"
            | "shadowtex0"
            | "shadowtex1"
            | "shadow"
            | "watershadow"
            | "shadowcolor0"
            | "shadowcolor"
            | "shadowcolor1"
            | "depthtex0"
            | "depthtex1"
            | "depthtex2"
            | "gdepthtex"
            | "colortex0"
            | "colortex1"
            | "colortex2"
            | "colortex3"
            | "colortex4"
            | "colortex5"
            | "colortex6"
            | "colortex7"
            | "gcolor"
            | "gdepth"
            | "gnormal"
            | "composite"
            | "gaux1"
            | "gaux2"
            | "gaux3"
            | "gaux4"
    )
}

pub(super) fn convert_unknown_uniform_to_global(trimmed: &str) -> Option<String> {
    let body = trimmed.trim_start_matches("uniform ").trim_end_matches(';').trim();
    let toks: Vec<&str> = body.split_whitespace().collect();
    if toks.len() < 2 {
        return None;
    }
    let mut idx = 0usize;
    while idx < toks.len() && matches!(toks[idx], "highp" | "mediump" | "lowp") {
        idx += 1;
    }
    if idx + 1 >= toks.len() {
        return None;
    }
    let ty = toks[idx];
    if !is_glsl_value_type(ty) {
        return None;
    }
    let names_str = toks[idx + 1..].join(" ");
    let mut decls = Vec::new();
    for part in names_str.split(',') {
        let name = part.split(['=', '[']).next().unwrap_or("").trim();
        if is_ident(name) && !is_known_optifine_uniform_name(name) {
            // Use non-`const` private global (preserving explicit default initializer if present)
            // so expressions like `0.06666 / customUniform` never trigger compile-time div-by-zero
            // `Float literal is infinite` errors in `naga`.
            if let Some((_, init)) = part.split_once('=')
                && !init.trim().is_empty()
            {
                decls.push(format!("{ty} {name} = {};", init.trim()));
            } else {
                decls.push(format!("{ty} {name} = {ty}(0);"));
            }
        }
    }
    if decls.is_empty() {
        None
    } else {
        Some(decls.join("\n"))
    }
}

pub(super) fn is_builtin_optifine_attribute_decl(trimmed: &str) -> bool {
    let body = if let Some(rest) = trimmed.strip_prefix("attribute ") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("in ") {
        rest
    } else if trimmed.starts_with("layout")
        && let Some(pos) = trimmed.find(" in ")
    {
        &trimmed[pos + 4..]
    } else {
        trimmed
    };
    let toks: Vec<&str> = body.trim_end_matches(';').split_whitespace().collect();
    if toks.len() < 2 {
        return false;
    }
    let name = toks.last().copied().unwrap_or("");
    matches!(
        name,
        "mc_Entity"
            | "mc_midTexCoord"
            | "at_tangent"
            | "at_midBlock"
            | "at_velocity"
            | "vaPosition"
            | "vaUV0"
            | "vaUV1"
            | "vaUV2"
            | "vaColor"
            | "vaNormal"
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rewrite_glsl_tokens(
    src: &str,
    is_vertex: bool,
    frag_out_count: usize,
    has_explicit_frag_outs: bool,
    uses_fog_frag: bool,
    uses_legacy_color: bool,
    uses_legacy_tc0: bool,
    shadow_hw_filtering: bool,
    shadow_compare_samplers: &HashSet<String>,
    non_mip_colortex_mask: u16,
) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len() + 256);
    let mut i = 0usize;
    let mut prev_non_ws: Option<u8> = None;
    let mut pending_lod_close: Vec<usize> = Vec::new();
    let is_unconditionally_1mip = |name: &str| {
        if matches!(
            name,
            "depthtex0"
                | "depthtex1"
                | "depthtex2"
                | "gdepthtex"
                | "shadowcolor"
                | "shadowcolor0"
                | "shadowcolor1"
                | "noisetex"
                | "shadowtex0"
                | "shadowtex1"
                | "shadow"
                | "watershadow"
        ) {
            return true;
        }
        let ct_idx: Option<u32> = match name {
            "colortex0" | "gcolor" => Some(0),
            "colortex1" | "gdepth" => Some(1),
            "colortex2" | "gnormal" => Some(2),
            "colortex3" | "composite" => Some(3),
            "colortex4" | "gaux1" => Some(4),
            "colortex5" | "gaux2" => Some(5),
            "colortex6" | "gaux3" => Some(6),
            "colortex7" | "gaux4" => Some(7),
            "colortex8" => Some(8),
            "colortex9" => Some(9),
            "colortex10" => Some(10),
            "colortex11" => Some(11),
            "colortex12" => Some(12),
            "colortex13" => Some(13),
            "colortex14" => Some(14),
            "colortex15" => Some(15),
            _ => None,
        };
        ct_idx.is_some_and(|idx| ((non_mip_colortex_mask >> idx) & 1) != 0)
    };
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &src[start..i];
            if prev_non_ws == Some(b'.') {
                // Member access (e.g. `s.texture`, `s.shadow`): never rewrite as a global sampler/built-in.
                out.push_str(ident);
                prev_non_ws = bytes[i - 1].into();
                continue;
            }
            // Peek next non-whitespace byte
            let mut j = i;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            let next_ch = bytes.get(j).copied();

            match ident {
                // `texture` used as a sampler identifier (NOT `texture(...)` function call!)
                "texture" if next_ch != Some(b'(') => {
                    out.push_str("gtexture");
                }
                // Modern GLSL 330/450 `texture(shadowtex0, vec3)` / `textureProj` / `textureLod`
                // / `textureGrad` (and legacy `texture2D*` forms) on `uniform sampler2DShadow`
                // declarations (BSL v8.4+, Complementary Reimagined, Solas, Photon!)
                "texture"
                | "textureProj"
                | "textureLod"
                | "textureGrad"
                | "texture2D"
                | "texture2DProj"
                | "texture2DLod"
                | "texture2DGrad"
                | "texture2DGradARB"
                    if !shadow_compare_samplers.is_empty() && next_ch == Some(b'(') =>
                {
                    if let Some(close) = find_matching_paren(bytes, j)
                        && let Some((arg0, rest)) = split_top_level_two_args(&src[j + 1..close])
                        && shadow_compare_samplers.contains(arg0.trim())
                    {
                        let tex_ident = match arg0.trim() {
                            "shadowtex0" | "shadow" => Some("_of_t_shadowtex0"),
                            "shadowtex1" | "watershadow" => Some("_of_t_shadowtex1"),
                            _ => None,
                        };
                        if let Some(tname) = tex_ident {
                            let coord = if matches!(
                                ident,
                                "textureLod"
                                    | "texture2DLod"
                                    | "textureGrad"
                                    | "texture2DGrad"
                                    | "texture2DGradARB"
                            ) {
                                split_top_level_two_args(rest)
                                    .map(|(c, _)| c.trim())
                                    .unwrap_or(rest.trim())
                            } else {
                                rest.trim()
                            };
                            if matches!(ident, "textureProj" | "texture2DProj") {
                                out.push_str("textureLod(sampler2DShadow(");
                                out.push_str(tname);
                                out.push_str(", _of_s_shadow), ((");
                                out.push_str(coord);
                                out.push_str(").xyz / (");
                                out.push_str(coord);
                                out.push_str(").w), 0.0)");
                            } else {
                                out.push_str("textureLod(sampler2DShadow(");
                                out.push_str(tname);
                                out.push_str(", _of_s_shadow), (");
                                out.push_str(coord);
                                out.push_str("), 0.0)");
                            }
                            i = close + 1;
                        } else {
                            out.push_str(if matches!(ident, "texture2D" | "texture3D" | "textureCube") {
                                "texture"
                            } else {
                                ident
                            });
                        }
                    } else if matches!(ident, "texture" | "texture2D")
                        && let Some(close) = find_matching_paren(bytes, j)
                        && let Some((arg0, rest)) = split_top_level_two_args(&src[j + 1..close])
                        && split_top_level_two_args(rest).is_none()
                        && is_unconditionally_1mip(arg0.trim())
                    {
                        out.push_str("textureLod");
                        pending_lod_close.push(close);
                    } else {
                        out.push_str(if matches!(ident, "texture2D" | "texture3D" | "textureCube") {
                            "texture"
                        } else {
                            ident
                        });
                    }
                }
                // Explicit-LOD `textureLod(..., 0.0)` for strictly 1-mip built-in samplers
                // (`depthtex0..2`, `noisetex`, `shadowcolor0..1`, non-compare `shadowtex0..1`):
                // mathematically identical to `texture(...)` (mipLevels == 1) while emitting
                // `OpImageSampleExplicitLod` to avoid quad-derivative stalls inside raymarch loops.
                "texture" | "texture2D" if next_ch == Some(b'(') => {
                    if let Some(close) = find_matching_paren(bytes, j)
                        && let Some((arg0, rest)) = split_top_level_two_args(&src[j + 1..close])
                        && split_top_level_two_args(rest).is_none()
                        && is_unconditionally_1mip(arg0.trim())
                    {
                        out.push_str("textureLod");
                        pending_lod_close.push(close);
                    } else {
                        out.push_str("texture");
                    }
                }
                // Legacy GLSL 120 `texture3D(...)` / `textureCube(...)` calls
                "texture3D" | "textureCube" if next_ch == Some(b'(') => {
                    out.push_str("texture");
                }
                // `gl_TextureMatrix[expr]` -> `_of_get_texture_matrix(expr)`
                "gl_TextureMatrix" if next_ch == Some(b'[') => {
                    if let Some(close) = find_matching_bracket(bytes, j) {
                        let inner = &src[j + 1..close];
                        out.push_str("_of_get_texture_matrix(");
                        out.push_str(inner);
                        out.push(')');
                        i = close + 1;
                    } else {
                        out.push_str(ident);
                    }
                }
                // `gl_TexCoord[0]` / `gl_TexCoord[1]` -> `_of_v_texcoord0` / `_of_v_texcoord1`
                "gl_TexCoord" if uses_legacy_tc0 && next_ch == Some(b'[') => {
                    if let Some(close) = find_matching_bracket(bytes, j) {
                        let inner = src[j + 1..close].trim();
                        if inner == "1" {
                            out.push_str("_of_v_texcoord1");
                        } else {
                            out.push_str("_of_v_texcoord0");
                        }
                        i = close + 1;
                    } else {
                        out.push_str(ident);
                    }
                }
                "gl_FogFragCoord" if uses_fog_frag => {
                    out.push_str("_of_v_fog_frag_coord");
                }
                "gl_FrontColor" if uses_legacy_color => {
                    out.push_str("_of_v_front_color");
                }
                "gl_Color" if !is_vertex && uses_legacy_color => {
                    out.push_str("_of_v_front_color");
                }
                "gl_FragColor" if !is_vertex && !has_explicit_frag_outs => {
                    out.push_str("_of_frag_out_0");
                }
                "gl_FragData" if !is_vertex && !has_explicit_frag_outs && next_ch == Some(b'[') => {
                    if let Some(close) = find_matching_bracket(bytes, j) {
                        let idx = src[j + 1..close]
                            .trim()
                            .parse::<usize>()
                            .unwrap_or(0)
                            .min(frag_out_count.saturating_sub(1));
                        out.push_str(&format!("_of_frag_out_{idx}"));
                        i = close + 1;
                    } else {
                        out.push_str(ident);
                    }
                }
                // Rewrite `textureSize(shadowtex0|shadowtex1|shadow|watershadow, lod)` directly
                // to the exact shadow map resolution uniform so shaders combining `shadow2D(shadowtex0, ...)`
                // (`sampler2DShadow`) and `textureSize(shadowtex0, 0)` (`sampler2D`) never conflict in `naga`.
                "textureSize" if next_ch == Some(b'(') => {
                    if let Some(close) = find_matching_paren(bytes, j)
                        && let Some((arg0, lod)) = split_top_level_two_args(&src[j + 1..close])
                    {
                        let trimmed_arg0 = arg0.trim();
                        if matches!(
                            trimmed_arg0,
                            "shadowtex0" | "shadowtex1" | "shadow" | "watershadow"
                        ) {
                            let lod_t = lod.trim();
                            if lod_t == "0" {
                                out.push_str("ivec2(int(of_u.u_atlasAndShadow.z))");
                            } else {
                                out.push_str("max(ivec2(int(of_u.u_atlasAndShadow.z)) >> int(");
                                out.push_str(lod_t);
                                out.push_str("), ivec2(1))");
                            }
                            i = close + 1;
                        } else {
                            out.push_str(ident);
                        }
                    } else {
                        out.push_str(ident);
                    }
                }
                // True Vulkan hardware bilinear PCF (`OpImageSampleDrefImplicitLod`) for
                // `shadow2D`/`shadow2DLod`/`shadow2DProj`/`shadow2DProjLod` (also covers lowered
                // `sampler2DShadow(...)` helper parameters and `uniform sampler2DShadow` even when
                // `shadowHardwareFiltering` is false!).
                "shadow2D" | "shadow2DLod" | "shadow2DProj" | "shadow2DProjLod"
                    if !is_vertex && next_ch == Some(b'(') =>
                {
                    if let Some(close) = find_matching_paren(bytes, j)
                        && let Some((arg0, rest)) = split_top_level_two_args(&src[j + 1..close])
                    {
                        let trimmed_arg0 = arg0.trim();
                        let is_lowered_sh = trimmed_arg0.starts_with("sampler2DShadow(");
                        let is_decl_sh = shadow_compare_samplers.contains(trimmed_arg0);
                        let tex_ident = if shadow_hw_filtering || is_decl_sh {
                            match trimmed_arg0 {
                                "shadowtex0" | "shadow" => Some("_of_t_shadowtex0"),
                                "shadowtex1" | "watershadow" => Some("_of_t_shadowtex1"),
                                _ => None,
                            }
                        } else {
                            None
                        };
                        if tex_ident.is_some() || is_lowered_sh {
                            let coord = if matches!(ident, "shadow2DLod" | "shadow2DProjLod") {
                                split_top_level_two_args(rest)
                                    .map(|(c, _)| c.trim())
                                    .unwrap_or(rest.trim())
                            } else {
                                rest.trim()
                            };
                            out.push_str("vec4(textureLod(");
                            if let Some(tname) = tex_ident {
                                out.push_str("sampler2DShadow(");
                                out.push_str(tname);
                                out.push_str(", _of_s_shadow)");
                            } else {
                                out.push_str(trimmed_arg0);
                            }
                            if matches!(ident, "shadow2DProj" | "shadow2DProjLod") {
                                out.push_str(", ((");
                                out.push_str(coord);
                                out.push_str(").xyz / (");
                                out.push_str(coord);
                                out.push_str(").w), 0.0))");
                            } else {
                                out.push_str(", (");
                                out.push_str(coord);
                                out.push_str("), 0.0))");
                            }
                            i = close + 1;
                        } else {
                            out.push_str(ident);
                        }
                    } else {
                        out.push_str(ident);
                    }
                }
                _ => out.push_str(ident),
            }
            prev_non_ws = bytes[i - 1].into();
        } else {
            while pending_lod_close.last() == Some(&i) {
                pending_lod_close.pop();
                out.push_str(", 0.0");
            }
            out.push(b as char);
            if !b.is_ascii_whitespace() {
                prev_non_ws = Some(b);
            }
            i += 1;
        }
    }
    out
}

/// Because `targets.rs` zero-copy aliases `shadowtex1` directly onto `shadowtex0.view`,
/// collapse `_of_t_shadowtex1` / `shadowtex1` / `watershadow` onto `_of_t_shadowtex0` /
/// `shadowtex0` whenever BOTH bindings are used in this stage AND share the exact same
/// Naga image class (either both exclusively compare-sampled via `_of_s_shadow`, or both
/// exclusively non-compare sampled via `_of_s_nearest`).
pub(super) fn alias_shadowtex1_to_shadowtex0_if_compatible(src: &str) -> String {
    if !src.contains("shadowtex1") && !src.contains("watershadow") {
        return src.to_string();
    }
    let s0_cmp = src.contains("_of_t_shadowtex0, _of_s_shadow");
    let s1_cmp = src.contains("_of_t_shadowtex1, _of_s_shadow");
    let mut s0_reg = src.contains("_of_t_shadowtex0, _of_s_nearest");
    let mut s1_reg = src.contains("_of_t_shadowtex1, _of_s_nearest");
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut prev_non_ws: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if prev_non_ws != Some(b'.') {
                match &src[start..i] {
                    "shadowtex0" | "shadow" => s0_reg = true,
                    "shadowtex1" | "watershadow" => s1_reg = true,
                    _ => {}
                }
            }
            prev_non_ws = Some(bytes[i - 1]);
        } else {
            if !b.is_ascii_whitespace() {
                prev_non_ws = Some(b);
            }
            i += 1;
        }
    }
    let uses_s0 = s0_cmp || s0_reg;
    let uses_s1 = s1_cmp || s1_reg;
    if !(uses_s0 && uses_s1) {
        return src.to_string();
    }
    let merged_cmp = s0_cmp || s1_cmp;
    let merged_reg = s0_reg || s1_reg;
    if merged_cmp && merged_reg {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;
    let mut prev_non_ws: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            let start = i;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            out.push_str(&src[start..i]);
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            out.push_str(&src[start..i]);
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &src[start..i];
            if prev_non_ws != Some(b'.') {
                match ident {
                    "_of_t_shadowtex1" => out.push_str("_of_t_shadowtex0"),
                    "shadowtex1" | "watershadow" => out.push_str("shadowtex0"),
                    _ => out.push_str(ident),
                }
            } else {
                out.push_str(ident);
            }
            prev_non_ws = Some(bytes[i - 1]);
        } else {
            out.push(b as char);
            if !b.is_ascii_whitespace() {
                prev_non_ws = Some(b);
            }
            i += 1;
        }
    }
    out
}

fn split_top_level_two_args(inner: &str) -> Option<(&str, &str)> {
    let bytes = inner.as_bytes();
    let mut depth = 0i32;
    for (idx, &b) in bytes.iter().enumerate() {
        match b {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            b',' if depth == 0 => {
                return Some((&inner[..idx], &inner[idx + 1..]));
            }
            _ => {}
        }
    }
    None
}
