//! Shader declarations and vertex inputs for each draw layout.
use super::{BufferConfig, ShaderProgramId, StageVertexKind};

pub(super) fn build_shared_preamble(
    stage: ShaderProgramId,
    config: &BufferConfig,
    is_vertex: bool,
) -> String {
    let mut s = String::with_capacity(4096);
    s.push_str(
        r#"
#define MC_VERSION 10809
#define MC_GL_VERSION 450
#define MC_GLSL_VERSION 450
#define MC_OS_WINDOWS
#define MC_RENDER_QUALITY 1.0
#define MC_SHADOW_QUALITY 1.0
#define gl_MaxDrawBuffers 8
// Standard OptiFine / Iris texture format constants (`const int colortexNFormat = RGBA16F;`)
#define R8 0
#define RG8 1
#define RGB8 2
#define RGBA 3
#define RGBA8 3
#define R16 4
#define RG16 5
#define RGB16 6
#define RGBA16 7
#define R16F 8
#define RG16F 9
#define RGB16F 10
#define RGBA16F 11
#define R32F 12
#define RG32F 13
#define RGB32F 14
#define RGBA32F 15
#define R11F_G11F_B10F 16
#define RGB10_A2 17
#define RGB10_A2UI 18
#define RGBA8_SNORM 19
#define RGB8_SNORM 28
#define RG8_SNORM 29
#define R8_SNORM 30
#define R16_SNORM 31
#define RG16_SNORM 32
#define RGB16_SNORM 20
#define RGBA16_SNORM 21
#define R32I 22
#define R32UI 23
#define RG32I 24
#define RG32UI 25
#define RGBA32I 26
#define RGBA32UI 27

layout(set = 0, binding = 0) uniform OptifineUniforms {
    mat4 u_gbufferModelView;
    mat4 u_gbufferModelViewInverse;
    mat4 u_gbufferProjection;
    mat4 u_gbufferProjectionInverse;
    mat4 u_gbufferPreviousModelView;
    mat4 u_gbufferPreviousProjection;
    mat4 u_shadowModelView;
    mat4 u_shadowModelViewInverse;
    mat4 u_shadowProjection;
    mat4 u_shadowProjectionInverse;
    mat4 u_gl_ModelViewMatrix;
    mat4 u_gl_ProjectionMatrix;
    mat4 u_gl_ModelViewProjectionMatrix;
    mat4 u_gl_NormalMatrix;
    mat4 u_gbufferViewProj;
    mat4 u_shadowViewProj;
    vec4 u_cameraPosition;
    vec4 u_previousCameraPosition;
    vec4 u_sunPosition;
    vec4 u_moonPosition;
    vec4 u_shadowLightPosition;
    vec4 u_upPosition;
    vec4 u_skyColor;
    vec4 u_fogColor;
    vec4 u_fogAndClip;
    vec4 u_viewportAndDt;
    vec4 u_timeAndFx;
    vec4 u_entityColor;
    vec4 u_atlasAndShadow;
    ivec4 u_timeInts;
    ivec4 u_eyeBrightness;
    ivec4 u_heldItems;
    ivec4 u_stateInts;
    ivec4 u_stageInts;
    ivec4 u_blockIdTable[8];
    vec4 u_animParams;
} of_u;

layout(set = 1, binding = 0) uniform sampler _of_s_linear;
layout(set = 1, binding = 1) uniform sampler _of_s_nearest;
layout(set = 1, binding = 2) uniform sampler _of_s_repeat;
layout(set = 1, binding = 3) uniform samplerShadow _of_s_shadow;
layout(set = 1, binding = 4) uniform texture2D _of_t_gtexture;
layout(set = 1, binding = 5) uniform texture2D _of_t_lightmap;
layout(set = 1, binding = 6) uniform texture2D _of_t_normals;
layout(set = 1, binding = 7) uniform texture2D _of_t_specular;
layout(set = 1, binding = 8) uniform texture2D _of_t_noisetex;
layout(set = 1, binding = 9) uniform texture2D _of_t_shadowtex0;
layout(set = 1, binding = 10) uniform texture2D _of_t_shadowtex1;
layout(set = 1, binding = 11) uniform texture2D _of_t_shadowcolor0;
layout(set = 1, binding = 12) uniform texture2D _of_t_shadowcolor1;
layout(set = 1, binding = 13) uniform texture2D _of_t_depthtex0;
layout(set = 1, binding = 14) uniform texture2D _of_t_depthtex1;
layout(set = 1, binding = 15) uniform texture2D _of_t_depthtex2;
layout(set = 1, binding = 16) uniform texture2D _of_t_colortex0;
layout(set = 1, binding = 17) uniform texture2D _of_t_colortex1;
layout(set = 1, binding = 18) uniform texture2D _of_t_colortex2;
layout(set = 1, binding = 19) uniform texture2D _of_t_colortex3;
layout(set = 1, binding = 20) uniform texture2D _of_t_colortex4;
layout(set = 1, binding = 21) uniform texture2D _of_t_colortex5;
layout(set = 1, binding = 22) uniform texture2D _of_t_colortex6;
layout(set = 1, binding = 23) uniform texture2D _of_t_colortex7;
layout(set = 1, binding = 24) uniform texture2D _of_t_colortex8;
layout(set = 1, binding = 25) uniform texture2D _of_t_colortex9;
layout(set = 1, binding = 26) uniform texture2D _of_t_colortex10;
layout(set = 1, binding = 27) uniform texture2D _of_t_colortex11;
layout(set = 1, binding = 28) uniform texture2D _of_t_colortex12;
layout(set = 1, binding = 29) uniform texture2D _of_t_colortex13;
layout(set = 1, binding = 30) uniform texture2D _of_t_colortex14;
layout(set = 1, binding = 31) uniform texture2D _of_t_colortex15;

// Standard OptiFine / Iris uniform macros (redirect transparently into OptifineUniforms UBO)
#define gbufferModelView of_u.u_gbufferModelView
#define gbufferModelViewInverse of_u.u_gbufferModelViewInverse
#define gbufferProjection of_u.u_gbufferProjection
#define gbufferProjectionInverse of_u.u_gbufferProjectionInverse
#define gbufferPreviousModelView of_u.u_gbufferPreviousModelView
#define gbufferPreviousProjection of_u.u_gbufferPreviousProjection
#define shadowModelView of_u.u_shadowModelView
#define shadowModelViewInverse of_u.u_shadowModelViewInverse
#define shadowProjection of_u.u_shadowProjection
#define shadowProjectionInverse of_u.u_shadowProjectionInverse
#define gl_ModelViewMatrix of_u.u_gl_ModelViewMatrix
#define gl_ProjectionMatrix of_u.u_gl_ProjectionMatrix
#define gl_ModelViewProjectionMatrix of_u.u_gl_ModelViewProjectionMatrix
#define gl_NormalMatrix mat3(of_u.u_gl_NormalMatrix)
#define gl_NormalScale 1.0
#define gl_FogCoord 0.0
#define modelViewMatrix of_u.u_gl_ModelViewMatrix
#define projectionMatrix of_u.u_gl_ProjectionMatrix
#define modelViewProjectionMatrix of_u.u_gl_ModelViewProjectionMatrix
#define normalMatrix mat3(of_u.u_gl_NormalMatrix)
#define chunkOffset vec3(0.0)
#define cameraPosition (of_u.u_cameraPosition.xyz)
#define cameraPositionInt ivec3(floor(of_u.u_cameraPosition.xyz))
#define cameraPositionFract fract(of_u.u_cameraPosition.xyz)
#define eyeAltitude (of_u.u_cameraPosition.w)
#define darknessFactor 0.0
#define darknessLightFactor 0.0
#define playerMood 0.0
#define biome_precipitation 1
#define biome_category 0
#define cloudHeight 128.0
#define relativeEyePosition vec3(0.0)
#define previousCameraPosition (of_u.u_previousCameraPosition.xyz)
#define previousCameraPositionInt ivec3(floor(of_u.u_previousCameraPosition.xyz))
#define previousCameraPositionFract fract(of_u.u_previousCameraPosition.xyz)
#define centerDepthSmooth (of_u.u_previousCameraPosition.w)
#define sunPosition (of_u.u_sunPosition.xyz)
#define sunAngle (of_u.u_sunPosition.w)
#define moonPosition (of_u.u_moonPosition.xyz)
#define shadowAngle (of_u.u_moonPosition.w)
#define shadowLightPosition (of_u.u_shadowLightPosition.xyz)
#define rainStrength (of_u.u_shadowLightPosition.w)
#define thunderStrength (of_u.u_shadowLightPosition.w * 0.5)
#define upPosition (of_u.u_upPosition.xyz)
#define wetness (of_u.u_upPosition.w)
#define dryness (1.0 - of_u.u_upPosition.w)
#define skyColor (of_u.u_skyColor.rgb)
#define screenBrightness (of_u.u_skyColor.w)
#define fogColor (of_u.u_fogColor.rgb)
#define fogDensity (of_u.u_fogColor.w)
#define fogStart (of_u.u_fogAndClip.x)
#define fogEnd (of_u.u_fogAndClip.y)
#define near (of_u.u_fogAndClip.z)
#define far (of_u.u_fogAndClip.w)
#define viewWidth (of_u.u_viewportAndDt.x)
#define viewHeight (of_u.u_viewportAndDt.y)
#define aspectRatio (of_u.u_viewportAndDt.z)
#define frameTime (of_u.u_viewportAndDt.w)
#define frameTimeSmooth max(of_u.u_viewportAndDt.w, 0.0005)
#define frameTimeCounter (of_u.u_timeAndFx.x)
#define framemod2 float(of_u.u_timeInts.w % 2)
#define framemod4 float(of_u.u_timeInts.w % 4)
#define framemod8 float(of_u.u_timeInts.w % 8)
#define framemod600 float(of_u.u_timeInts.w % 600)
#define eyeBrightnessM clamp(float(of_u.u_eyeBrightness.w) / 240.0, 0.0, 1.0)
#define eyeBrightnessM2 (float(of_u.u_eyeBrightness.y) > 239.0 ? 1.0 : 0.0)
#define rainFactor (of_u.u_shadowLightPosition.w)
#define isEyeInCave ((of_u.u_stateInts.x == 0 && of_u.u_cameraPosition.w < 5.0) ? clamp(1.0 - float(of_u.u_eyeBrightness.w) / 240.0, 0.0, 1.0) : 0.0)
#define inDry 0.0
#define inRainy 1.0
#define inSnowy 0.0
#define starter clamp(of_u.u_timeAndFx.x * 0.5, 0.0, 1.0)
#define velocity length(of_u.u_cameraPosition.xyz - of_u.u_previousCameraPosition.xyz)
#define maxBlindnessDarkness (of_u.u_timeAndFx.z)
#define eyePosition (of_u.u_cameraPosition.xyz)
#define playerLookVector normalize(vec3(-of_u.u_gbufferModelView[0][2], -of_u.u_gbufferModelView[1][2], -of_u.u_gbufferModelView[2][2]))
#define lightningBoltPosition vec4(0.0)
#define currentRenderedItemId (of_u.u_heldItems.x)
#define heavyFog false
#define isElytraFlying false
#define inNetherWastes 1.0
#define inCrimsonForest 0.0
#define inWarpedForest 0.0
#define inBasaltDeltas 0.0
#define inSoulValley 0.0
#define inPaleGarden 0.0
#define inSulfurCaves 0.0
#define inIceCaves 0.0
#define nightVision (of_u.u_timeAndFx.y)
#define blindness (of_u.u_timeAndFx.z)
#define alphaTestRef (of_u.u_timeAndFx.w)
#define entityColor (of_u.u_entityColor)
#define atlasSize (ivec2(of_u.u_atlasAndShadow.xy))
#define worldTime (of_u.u_timeInts.x)
#define worldDay (of_u.u_timeInts.y)
#define moonPhase (of_u.u_timeInts.z)
#define frameCounter (of_u.u_timeInts.w)
#define eyeBrightness (of_u.u_eyeBrightness.xy)
#define eyeBrightnessSmooth (of_u.u_eyeBrightness.zw)
#define heldItemId (of_u.u_heldItems.x)
#define heldBlockLightValue (of_u.u_heldItems.y)
#define heldItemId2 (of_u.u_heldItems.z)
#define heldBlockLightValue2 (of_u.u_heldItems.w)
#define isEyeInWater (of_u.u_stateInts.x)
#define hideGUI (of_u.u_stateInts.y)
#define entityId (of_u.u_stateInts.z)
#define blockEntityId (of_u.u_stateInts.w)
#define renderStage (of_u.u_stageInts.x)
#define fogMode (of_u.u_stageInts.y)
#define fogShape 0

struct _OfGlFogParameters {
    vec4 color;
    float density;
    float start;
    float end;
    float scale;
};
_OfGlFogParameters _of_get_gl_fog() {
    _OfGlFogParameters f;
    f.color = vec4(of_u.u_fogColor.rgb, 1.0);
    f.density = of_u.u_fogColor.w;
    f.start = of_u.u_fogAndClip.x;
    f.end = of_u.u_fogAndClip.y;
    f.scale = 1.0 / max(of_u.u_fogAndClip.y - of_u.u_fogAndClip.x, 1.0);
    return f;
}
#define gl_Fog _of_get_gl_fog()

// Combined texture+sampler aliases (naga Vulkan GLSL 450 separate texture2D + sampler!)
#define gtexture sampler2D(_of_t_gtexture, _of_s_nearest)
#define tex sampler2D(_of_t_gtexture, _of_s_nearest)
#define lightmap sampler2D(_of_t_lightmap, _of_s_linear)
#define normals sampler2D(_of_t_normals, _of_s_nearest)
#define specular sampler2D(_of_t_specular, _of_s_nearest)
#define noisetex sampler2D(_of_t_noisetex, _of_s_repeat)
#define shadowtex0 sampler2D(_of_t_shadowtex0, _of_s_nearest)
#define shadowtex1 sampler2D(_of_t_shadowtex1, _of_s_nearest)
#define shadow sampler2D(_of_t_shadowtex0, _of_s_nearest)
#define watershadow sampler2D(_of_t_shadowtex1, _of_s_nearest)
#define shadowcolor0 sampler2D(_of_t_shadowcolor0, _of_s_linear)
#define shadowcolor sampler2D(_of_t_shadowcolor0, _of_s_linear)
#define shadowcolor1 sampler2D(_of_t_shadowcolor1, _of_s_linear)
#define depthtex0 sampler2D(_of_t_depthtex0, _of_s_nearest)
#define depthtex1 sampler2D(_of_t_depthtex1, _of_s_nearest)
#define depthtex2 sampler2D(_of_t_depthtex2, _of_s_nearest)
#define gdepthtex depthtex0
"#,
    );
    let custom_mask = config.stage_custom_colortex_mask[stage.custom_texture_stage_group() as usize];
    for i in 0..super::super::MAX_COLORTEX {
        let samp = if (custom_mask & (1u16 << i)) != 0 {
            "_of_s_repeat"
        } else {
            "_of_s_linear"
        };
        s.push_str(&format!(
            "#define colortex{i} sampler2D(_of_t_colortex{i}, {samp})\n"
        ));
    }
    s.push_str(
        r#"#define gcolor colortex0
#define gdepth colortex1
#define gnormal colortex2
#define composite colortex3
#define gaux1 colortex4
#define gaux2 colortex5
#define gaux3 colortex6
#define gaux4 colortex7

// Legacy GLSL 120 texture & shadow lookup compatibility helpers (`texture2D`/`texture3D`/`textureCube`
// function calls are rewritten token-aware so the Vulkan GLSL 450 `texture2D` type remains intact!).
#define texture2DLod textureLod
#define texture2DGradARB textureGrad
#define texture2DGrad textureGrad
#define texture2DProj textureProj
#define texture2DProjLod textureProjLod
#define texture2DProjGradARB textureProjGrad
#define texture2DProjGrad textureProjGrad
vec4 _of_shadow_cmp(float depth_sample, float ref_z) {
    return vec4(ref_z <= depth_sample ? 1.0 : 0.0);
}
"#,
    );
    if is_vertex {
        s.push_str(
            r#"
#define gl_VertexID gl_VertexIndex
#define gl_InstanceID gl_InstanceIndex
"#,
        );
    }
    if matches!(stage, ShaderProgramId::Shadow) {
        s.push_str(
            r#"
#define modelViewMatrixInverse of_u.u_shadowModelViewInverse
#define projectionMatrixInverse of_u.u_shadowProjectionInverse
#define gl_ModelViewMatrixInverse of_u.u_shadowModelViewInverse
#define gl_ModelViewMatrixInverseTranspose transpose(of_u.u_shadowModelViewInverse)
#define gl_ProjectionMatrixInverse of_u.u_shadowProjectionInverse
#define gl_ModelViewProjectionMatrixInverse (of_u.u_shadowModelViewInverse * of_u.u_shadowProjectionInverse)
"#,
        );
    } else {
        s.push_str(
            r#"
#define modelViewMatrixInverse of_u.u_gbufferModelViewInverse
#define projectionMatrixInverse of_u.u_gbufferProjectionInverse
#define gl_ModelViewMatrixInverse of_u.u_gbufferModelViewInverse
#define gl_ModelViewMatrixInverseTranspose transpose(of_u.u_gbufferModelViewInverse)
#define gl_ProjectionMatrixInverse of_u.u_gbufferProjectionInverse
#define gl_ModelViewProjectionMatrixInverse (of_u.u_gbufferModelViewInverse * of_u.u_gbufferProjectionInverse)
"#,
        );
    }
    s.push_str(
        r#"
#define shadow2D(s, p) _of_shadow_cmp(texture(s, (p).xy).r, (p).z)
#define shadow2DLod(s, p, lod) _of_shadow_cmp(textureLod(s, (p).xy, lod).r, (p).z)
#define shadow2DProj(s, p) shadow2D(s, (p).xyz / (p).w)
#define shadow2DProjLod(s, p, lod) shadow2DLod(s, (p).xyz / (p).w, lod)
"#,
    );

    // gl_TextureMatrix[0..2] helper (works in both VS and FS)
    s.push_str(
        r#"
mat4 _of_get_texture_matrix(int idx) {
    if (idx == 1) {
        // Maps gl_MultiTexCoord1 [0..240] -> exact [0.5/16 .. 15.5/16] lightmap texel center!
        return mat4(
            vec4(1.0 / 256.0, 0.0, 0.0, 0.0),
            vec4(0.0, 1.0 / 256.0, 0.0, 0.0),
            vec4(0.0, 0.0, 1.0, 0.0),
            vec4(0.5 / 16.0, 0.5 / 16.0, 0.0, 1.0)
        );
    }
    return mat4(1.0);
}
"#,
    );
    s
}

pub(super) fn build_vertex_inputs_preamble(vkind: StageVertexKind, v_clean: &str) -> String {
    let mut s = String::with_capacity(2048);
    s.push_str(
        r#"
vec4 _of_gl_Vertex;
vec4 _of_gl_MultiTexCoord0;
vec4 _of_gl_MultiTexCoord1;
vec4 _of_gl_Color;
vec3 _of_gl_Normal;
vec4 _of_mc_Entity;
vec4 _of_mc_midTexCoord;
vec4 _of_at_tangent;
vec3 _of_at_midBlock;

#define gl_Vertex _of_gl_Vertex
#define gl_MultiTexCoord0 _of_gl_MultiTexCoord0
#define gl_MultiTexCoord1 _of_gl_MultiTexCoord1
#define gl_MultiTexCoord2 _of_gl_MultiTexCoord1
#define gl_Color _of_gl_Color
#define gl_Normal _of_gl_Normal
#define mc_Entity _of_mc_Entity
#define mc_midTexCoord _of_mc_midTexCoord
#define at_tangent _of_at_tangent
#define at_midBlock _of_at_midBlock
#define at_velocity vec3(0.0)
#define vaPosition (_of_gl_Vertex.xyz)
#define vaUV0 (_of_gl_MultiTexCoord0.xy)
#define vaUV1 ivec2(0, 0)
#define vaUV2 (ivec2(_of_gl_MultiTexCoord1.xy))
#define vaColor _of_gl_Color
#define vaNormal _of_gl_Normal
#define ftransform() (of_u.u_gl_ModelViewProjectionMatrix * _of_gl_Vertex)
"#,
    );

    match vkind {
        StageVertexKind::Terrain => {
            let need_normal = v_clean.contains("gl_Normal") || v_clean.contains("vaNormal");
            let need_tangent = v_clean.contains("at_tangent");
            let need_entity = v_clean.contains("mc_Entity");
            let need_mid_tex = v_clean.contains("mc_midTexCoord");
            let need_mid_block = v_clean.contains("at_midBlock");
            s.push_str(
                r#"
layout(location = 0) in uvec4 _of_in_pos_light;
layout(location = 1) in vec2 _of_in_uv;
layout(location = 2) in vec4 _of_in_color_shade;
"#,
            );
            if need_normal {
                s.push_str(
                    r#"
const vec3 _OF_TERRAIN_NORMALS[8] = vec3[8](
    vec3(0.0, 1.0, 0.0), vec3(0.0, -1.0, 0.0), vec3(0.0, 0.0, -1.0), vec3(0.0, 0.0, 1.0),
    vec3(-1.0, 0.0, 0.0), vec3(1.0, 0.0, 0.0), vec3(1.0, 0.0, 0.0), vec3(1.0, 0.0, 0.0)
);
"#,
                );
            }
            if need_tangent {
                s.push_str(
                    r#"
const vec4 _OF_TERRAIN_TANGENTS[8] = vec4[8](
    vec4(1.0, 0.0, 0.0, 1.0), vec4(1.0, 0.0, 0.0, 1.0), vec4(-1.0, 0.0, 0.0, 1.0), vec4(1.0, 0.0, 0.0, 1.0),
    vec4(0.0, 0.0, 1.0, 1.0), vec4(0.0, 0.0, -1.0, 1.0), vec4(0.0, 0.0, -1.0, 1.0), vec4(0.0, 0.0, -1.0, 1.0)
);
"#,
                );
            }
            s.push_str(
                r#"
void _of_init_vertex_inputs() {
    uint _of_inst = uint(gl_InstanceIndex);
    int _of_dx = int(_of_inst & 0x7FFu) - 1024;
    int _of_dz = int((_of_inst >> 11u) & 0x7FFu) - 1024;
    uint _of_ym = (_of_inst >> 22u) & 0x1Fu;
    float _of_cam_cx = floor(of_u.u_cameraPosition.x * 0.0625);
    float _of_cam_cz = floor(of_u.u_cameraPosition.z * 0.0625);
    float _of_wx = (_of_cam_cx + float(_of_dx)) * 16.0 + float(_of_in_pos_light.x) * (1.0 / 2048.0) - 2.0;
    float _of_wz = (_of_cam_cz + float(_of_dz)) * 16.0 + float(_of_in_pos_light.z) * (1.0 / 2048.0) - 2.0;
    float _of_wy = (_of_ym == 31u)
        ? (float(_of_in_pos_light.y) * (1.0 / 128.0) - 68.0)
        : ((float(_of_ym) + of_u.u_animParams.y) * 16.0 + float(_of_in_pos_light.y) * (1.0 / 2048.0) - 2.0);
    vec3 _of_wpos = vec3(_of_wx, _of_wy, _of_wz);
    _of_gl_Vertex = vec4(_of_wpos, 1.0);
    _of_gl_MultiTexCoord0 = vec4(_of_in_uv, 0.0, 1.0);
    _of_gl_MultiTexCoord1 = vec4(
        float(_of_in_pos_light.w & 0xFFu),
        float((_of_in_pos_light.w >> 8u) & 0xFFu),
        0.0,
        1.0
    );
    _of_gl_Color = vec4(_of_in_color_shade.rgb, 1.0);
"#,
            );
            if need_normal || need_tangent || need_entity {
                s.push_str("    uint meta = uint(_of_in_color_shade.a * 255.0 + 0.5);\n");
                if need_normal || need_tangent {
                    s.push_str("    uint nidx = meta & 7u;\n");
                }
                if need_normal {
                    s.push_str("    _of_gl_Normal = _OF_TERRAIN_NORMALS[nidx];\n");
                }
                if need_tangent {
                    s.push_str("    _of_at_tangent = _OF_TERRAIN_TANGENTS[nidx];\n");
                }
                if need_entity {
                    s.push_str(
                        "    uint cls = (meta >> 3u) & 31u;\n\
                             int block_id = of_u.u_blockIdTable[cls >> 2u][cls & 3u];\n\
                             _of_mc_Entity = vec4(float(block_id), 0.0, 0.0, 1.0);\n",
                    );
                }
            }
            if need_mid_tex {
                s.push_str(
                    "    vec2 tiles = max(of_u.u_atlasAndShadow.xy * 0.0625, vec2(1.0));\n\
                         _of_mc_midTexCoord = vec4((floor(_of_in_uv * tiles) + vec2(0.5)) / tiles, 0.0, 1.0);\n",
                );
            }
            if need_mid_block {
                s.push_str("    _of_at_midBlock = vec3(0.5) - fract(_of_wpos);\n");
            }
            s.push_str("}\n");
        }
        StageVertexKind::Entity => {
            s.push_str(
                r#"
layout(location = 0) in vec3 _of_in_pos;
layout(location = 1) in vec2 _of_in_uv;
layout(location = 2) in vec3 _of_in_normal;
layout(location = 3) in vec4 _of_in_color;

void _of_init_vertex_inputs() {
    _of_gl_Vertex = vec4(_of_in_pos, 1.0);
    _of_gl_MultiTexCoord0 = vec4(_of_in_uv, 0.0, 1.0);
    _of_gl_MultiTexCoord1 = vec4(vec2(of_u.u_eyeBrightness.xy), 0.0, 1.0);
    _of_gl_Color = _of_in_color;
    _of_gl_Normal = normalize(_of_in_normal + vec3(0.0, 1e-6, 0.0));
    _of_mc_Entity = vec4(float(of_u.u_stateInts.z), 0.0, 0.0, 1.0);
    _of_mc_midTexCoord = vec4(_of_in_uv, 0.0, 1.0);
    vec3 up_ref = abs(_of_gl_Normal.y) > 0.9 ? vec3(1.0, 0.0, 0.0) : vec3(0.0, 1.0, 0.0);
    _of_at_tangent = vec4(normalize(cross(up_ref, _of_gl_Normal)), 1.0);
    _of_at_midBlock = vec3(0.0);
}
"#,
            );
        }
        StageVertexKind::Particle => {
            s.push_str(
                r#"
layout(location = 0) in vec3 _of_in_pos;
layout(location = 1) in vec2 _of_in_uv;
layout(location = 2) in vec4 _of_in_color;

void _of_init_vertex_inputs() {
    _of_gl_Vertex = vec4(_of_in_pos, 1.0);
    _of_gl_MultiTexCoord0 = vec4(_of_in_uv, 0.0, 1.0);
    _of_gl_MultiTexCoord1 = vec4(240.0, 240.0, 0.0, 1.0);
    _of_gl_Color = _of_in_color;
    _of_gl_Normal = vec3(0.0, 1.0, 0.0);
    _of_mc_Entity = vec4(0.0);
    _of_mc_midTexCoord = vec4(_of_in_uv, 0.0, 1.0);
    _of_at_tangent = vec4(1.0, 0.0, 0.0, 1.0);
    _of_at_midBlock = vec3(0.0);
}
"#,
            );
        }
        StageVertexKind::Line => {
            s.push_str(
                r#"
layout(location = 0) in vec3 _of_in_pos;
layout(location = 1) in vec4 _of_in_color;

void _of_init_vertex_inputs() {
    _of_gl_Vertex = vec4(_of_in_pos, 1.0);
    _of_gl_MultiTexCoord0 = vec4(0.0, 0.0, 0.0, 1.0);
    _of_gl_MultiTexCoord1 = vec4(240.0, 240.0, 0.0, 1.0);
    _of_gl_Color = _of_in_color;
    _of_gl_Normal = vec3(0.0, 1.0, 0.0);
    _of_mc_Entity = vec4(0.0);
    _of_mc_midTexCoord = vec4(0.0, 0.0, 0.0, 1.0);
    _of_at_tangent = vec4(1.0, 0.0, 0.0, 1.0);
    _of_at_midBlock = vec3(0.0);
}
"#,
            );
        }
        StageVertexKind::Fullscreen => {
            s.push_str(
                r#"
void _of_init_vertex_inputs() {
    vec2 uv = vec2(0.0, 0.0);
    if (gl_VertexIndex == 1) {
        uv = vec2(2.0, 0.0);
    } else if (gl_VertexIndex == 2) {
        uv = vec2(0.0, 2.0);
    }
    vec2 ndc = uv * 2.0 - vec2(1.0);
    _of_gl_Vertex = vec4(ndc, 0.0, 1.0);
    _of_gl_MultiTexCoord0 = vec4(uv, 0.0, 1.0);
    _of_gl_MultiTexCoord1 = vec4(240.0, 240.0, 0.0, 1.0);
    _of_gl_Color = vec4(1.0);
    _of_gl_Normal = vec3(0.0, 0.0, 1.0);
    _of_mc_Entity = vec4(0.0);
    _of_mc_midTexCoord = vec4(uv, 0.0, 1.0);
    _of_at_tangent = vec4(1.0, 0.0, 0.0, 1.0);
    _of_at_midBlock = vec3(0.0);
}
"#,
            );
        }
        StageVertexKind::GpuEntityBox => {
            s.push_str(
                r#"
layout(location = 0) in vec4 _of_inst_row0;
layout(location = 1) in vec4 _of_inst_row1;
layout(location = 2) in vec4 _of_inst_row2;
layout(location = 3) in uvec4 _of_inst_meta;

const vec3 _OF_CUBE_CORNERS[8] = vec3[8](
    vec3(0.0, 0.0, 0.0),
    vec3(1.0, 0.0, 0.0),
    vec3(1.0, 1.0, 0.0),
    vec3(0.0, 1.0, 0.0),
    vec3(0.0, 0.0, 1.0),
    vec3(1.0, 0.0, 1.0),
    vec3(1.0, 1.0, 1.0),
    vec3(0.0, 1.0, 1.0)
);
const uvec4 _OF_FACE_QUADS[6] = uvec4[6](
    uvec4(5u, 1u, 2u, 6u),
    uvec4(0u, 4u, 7u, 3u),
    uvec4(5u, 4u, 0u, 1u),
    uvec4(2u, 3u, 7u, 6u),
    uvec4(1u, 0u, 3u, 2u),
    uvec4(4u, 5u, 6u, 7u)
);
const uint _OF_QUAD_TRI[6] = uint[6](0u, 1u, 2u, 0u, 2u, 3u);

void _of_init_vertex_inputs() {
    uint vid = uint(gl_VertexIndex);
    uint face = vid / 6u;
    uint tri_i = vid % 6u;
    uint uv_ps = _of_inst_meta.x;
    uint mpack = _of_inst_meta.y;
    uint cpack = _of_inst_meta.z;
    uint flags = (mpack >> 8u) & 15u;
    bool mirrored = (flags & 1u) != 0u;
    uint q_slot = _OF_QUAD_TRI[tri_i];
    if (mirrored) {
        q_slot = 3u - q_slot;
    }

    uvec4 q = _OF_FACE_QUADS[face];
    vec3 c0 = _OF_CUBE_CORNERS[q.x];
    vec3 c1 = _OF_CUBE_CORNERS[q.y];
    vec3 c2 = _OF_CUBE_CORNERS[q.z];
    uint corner_idx = (q_slot < 2u) ? ((q_slot == 1u) ? q.y : q.x) : ((q_slot == 3u) ? q.w : q.z);
    vec4 local_p = vec4(_OF_CUBE_CORNERS[corner_idx], 1.0);
    vec3 world_pos = vec3(
        dot(_of_inst_row0, local_p),
        dot(_of_inst_row1, local_p),
        dot(_of_inst_row2, local_p)
    );

    vec3 e1_local = c1 - c0;
    vec3 e2_local = c2 - c0;
    vec3 e1_w = vec3(dot(_of_inst_row0.xyz, e1_local), dot(_of_inst_row1.xyz, e1_local), dot(_of_inst_row2.xyz, e1_local));
    vec3 e2_w = vec3(dot(_of_inst_row0.xyz, e2_local), dot(_of_inst_row1.xyz, e2_local), dot(_of_inst_row2.xyz, e2_local));
    vec3 raw_n = cross(e1_w, e2_w) * (mirrored ? -1.0 : 1.0);
    float n_len_sq = dot(raw_n, raw_n);
    vec3 normal = (n_len_sq > 1e-12) ? (raw_n * inversesqrt(n_len_sq)) : vec3(0.0, 1.0, 0.0);

    float u = float(uv_ps & 255u);
    float tv = float((uv_ps >> 8u) & 255u);
    float dx = float((uv_ps >> 16u) & 255u);
    float dy = float((uv_ps >> 24u) & 255u);
    float dz = float(mpack & 255u);
    float u1 = u;
    float v1 = tv;
    float u2 = u;
    float v2 = tv;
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
    float uv_u = ((q_slot == 0u || q_slot == 3u) ? u2 : u1) * 0.015625;
    float uv_v = ((q_slot == 2u || q_slot == 3u) ? v2 : v1) * 0.015625;

    float bl = float((mpack >> 12u) & 15u);
    float sl = float((mpack >> 16u) & 15u);
    if ((flags & 2u) != 0u) {
        bl = 15.0;
        sl = 15.0;
    }
    vec4 col = vec4(
        float(cpack & 255u),
        float((cpack >> 8u) & 255u),
        float((cpack >> 16u) & 255u),
        float((cpack >> 24u) & 255u)
    ) * (1.0 / 255.0);

    _of_gl_Vertex = vec4(world_pos, 1.0);
    _of_gl_MultiTexCoord0 = vec4(uv_u, uv_v, 0.0, 1.0);
    _of_gl_MultiTexCoord1 = vec4(bl * 16.0, sl * 16.0, 0.0, 1.0);
    _of_gl_Color = col;
    _of_gl_Normal = normalize(normal + vec3(0.0, 1e-6, 0.0));
    _of_mc_Entity = vec4(float(of_u.u_stateInts.z), 0.0, 0.0, 1.0);
    _of_mc_midTexCoord = vec4(uv_u, uv_v, 0.0, 1.0);
    vec3 up_ref = abs(_of_gl_Normal.y) > 0.9 ? vec3(1.0, 0.0, 0.0) : vec3(0.0, 1.0, 0.0);
    _of_at_tangent = vec4(normalize(cross(up_ref, _of_gl_Normal)), 1.0);
    _of_at_midBlock = vec3(0.0);
}
"#,
            );
        }
        StageVertexKind::GpuExtrudedItem => {
            s.push_str(
                r#"
layout(location = 0) in vec3 _of_ex_pos;
layout(location = 1) in vec2 _of_ex_uv;
layout(location = 2) in uint _of_ex_nl;
layout(location = 3) in vec4 _of_ex_c0;
layout(location = 4) in vec4 _of_ex_c1;
layout(location = 5) in vec4 _of_ex_c2;
layout(location = 6) in vec4 _of_ex_base;
layout(location = 7) in vec4 _of_ex_ov;
layout(location = 8) in vec4 _of_ex_lm;

void _of_init_vertex_inputs() {
    vec3 c0 = _of_ex_c0.xyz;
    vec3 c1 = _of_ex_c1.xyz;
    vec3 c2 = _of_ex_c2.xyz;
    vec3 c3 = vec3(_of_ex_c0.w, _of_ex_c1.w, _of_ex_c2.w);
    if (_of_ex_lm.z > 0.5) {
        float age_t = _of_ex_c1.x + of_u.u_animParams.x;
        float hover = _of_ex_c0.w;
        float bob = sin(age_t * 0.1 + hover) * 0.1 + 0.1;
        float rot_y = age_t * 0.05 + hover;
        float sin_y = sin(rot_y);
        float cos_y = cos(rot_y);
        float s = _of_ex_c1.z;
        float z_off = _of_ex_c1.y;
        c0 = vec3(cos_y * s, 0.0, -sin_y * s);
        c1 = vec3(0.0, s, 0.0);
        c2 = vec3(sin_y * s, 0.0, cos_y * s);
        c3 = vec3(_of_ex_c0.x + sin_y * z_off, _of_ex_c0.y + bob + 0.25, _of_ex_c0.z + cos_y * z_off);
    }
    vec3 world_pos = c0 * _of_ex_pos.x + c1 * _of_ex_pos.y + c2 * _of_ex_pos.z + c3;

    vec3 raw_nx = cross(c1, c2);
    vec3 raw_ny = cross(c2, c0);
    vec3 raw_nz = cross(c0, c1);
    float lx = dot(raw_nx, raw_nx);
    float ly = dot(raw_ny, raw_ny);
    float lz = dot(raw_nz, raw_nz);
    vec3 nx = (lx > 1e-12) ? (raw_nx * inversesqrt(lx)) : vec3(1.0, 0.0, 0.0);
    vec3 ny = (ly > 1e-12) ? (raw_ny * inversesqrt(ly)) : vec3(0.0, 1.0, 0.0);
    vec3 nz = (lz > 1e-12) ? (raw_nz * inversesqrt(lz)) : vec3(0.0, 0.0, 1.0);

    uint ncode = _of_ex_nl & 255u;
    vec3 wn = nx;
    if (ncode == 1u) {
        wn = -nx;
    } else if (ncode == 2u) {
        wn = ny;
    } else if (ncode == 3u) {
        wn = -ny;
    } else if (ncode == 4u) {
        wn = nz;
    } else if (ncode == 5u) {
        wn = -nz;
    }
    vec4 col = ((_of_ex_nl >> 8u) != 0u) ? _of_ex_ov : _of_ex_base;

    _of_gl_Vertex = vec4(world_pos, 1.0);
    _of_gl_MultiTexCoord0 = vec4(_of_ex_uv, 0.0, 1.0);
    _of_gl_MultiTexCoord1 = vec4(_of_ex_lm.x * 16.0, _of_ex_lm.y * 16.0, 0.0, 1.0);
    _of_gl_Color = col;
    _of_gl_Normal = normalize(wn + vec3(0.0, 1e-6, 0.0));
    _of_mc_Entity = vec4(float(of_u.u_stateInts.z), 0.0, 0.0, 1.0);
    _of_mc_midTexCoord = vec4(_of_ex_uv, 0.0, 1.0);
    vec3 up_ref = abs(_of_gl_Normal.y) > 0.9 ? vec3(1.0, 0.0, 0.0) : vec3(0.0, 1.0, 0.0);
    _of_at_tangent = vec4(normalize(cross(up_ref, _of_gl_Normal)), 1.0);
    _of_at_midBlock = vec3(0.0);
}
"#,
            );
        }
        StageVertexKind::GpuDroppedBlock => {
            s.push_str(
                r#"
struct _OfDroppedBlockInst {
    vec4 pos_rot;
    uint side_tint_rgba8;
    uint top_tint_rgba8;
    uint meta_packed;
    float scale;
};
struct _OfDroppedBlockUvSet {
    vec4 face_uvs[6];
    vec4 center_pad;
    vec4 half_pad;
};
layout(std430, set = 2, binding = 0) readonly buffer _OfDroppedInstances {
    _OfDroppedBlockInst _of_db_inst[];
};
layout(std430, set = 2, binding = 1) readonly buffer _OfDroppedUvSets {
    _OfDroppedBlockUvSet _of_db_uvs[];
};

const vec3 _OF_DB_CLUSTER[5] = vec3[5](
    vec3(0.0, 0.0, 0.0),
    vec3(0.07211214304, 0.02491743676, -0.01848757267),
    vec3(-0.002575761173, 0.07685644925, 0.1363935024),
    vec3(-0.02669012733, -0.08350791782, 0.06762894988),
    vec3(-0.08549709618, 0.05365375057, 0.0770919621)
);
const vec3 _OF_DB_CORNERS[24] = vec3[24](
    vec3(-1.0,  1.0, -1.0), vec3(-1.0,  1.0,  1.0), vec3( 1.0,  1.0,  1.0), vec3( 1.0,  1.0, -1.0),
    vec3(-1.0, -1.0,  1.0), vec3(-1.0, -1.0, -1.0), vec3( 1.0, -1.0, -1.0), vec3( 1.0, -1.0,  1.0),
    vec3(-1.0,  1.0,  1.0), vec3(-1.0, -1.0,  1.0), vec3( 1.0, -1.0,  1.0), vec3( 1.0,  1.0,  1.0),
    vec3( 1.0,  1.0, -1.0), vec3( 1.0, -1.0, -1.0), vec3(-1.0, -1.0, -1.0), vec3(-1.0,  1.0, -1.0),
    vec3( 1.0,  1.0,  1.0), vec3( 1.0, -1.0,  1.0), vec3( 1.0, -1.0, -1.0), vec3( 1.0,  1.0, -1.0),
    vec3(-1.0,  1.0, -1.0), vec3(-1.0, -1.0, -1.0), vec3(-1.0, -1.0,  1.0), vec3(-1.0,  1.0,  1.0)
);
const vec3 _OF_DB_NORMALS[6] = vec3[6](
    vec3( 0.0,  1.0,  0.0),
    vec3( 0.0, -1.0,  0.0),
    vec3( 0.0,  0.0,  1.0),
    vec3( 0.0,  0.0, -1.0),
    vec3( 1.0,  0.0,  0.0),
    vec3(-1.0,  0.0,  0.0)
);
const uint _OF_DB_TRI[6] = uint[6](0u, 1u, 2u, 0u, 2u, 3u);

void _of_init_vertex_inputs() {
    uint vid = uint(gl_VertexIndex);
    uint iid = uint(gl_InstanceIndex);
    _OfDroppedBlockInst inst = _of_db_inst[iid];
    uint uv_idx = inst.meta_packed & 0xFFFFu;
    float bl = float((inst.meta_packed >> 16u) & 0xFu);
    float sl = float((inst.meta_packed >> 20u) & 0xFu);
    uint cluster_idx = min((inst.meta_packed >> 24u) & 0x7u, 4u);
    _OfDroppedBlockUvSet uv_set = _of_db_uvs[uv_idx];

    uint face = vid / 6u;
    uint q_slot = _OF_DB_TRI[vid % 6u];
    vec3 sign_v = _OF_DB_CORNERS[face * 4u + q_slot];
    vec3 elem_local = uv_set.center_pad.xyz + sign_v * uv_set.half_pad.xyz;
    bool tipped = (inst.meta_packed & 0x80000000u) != 0u;
    bool gpu_anim = (inst.meta_packed & 0x40000000u) != 0u;
    vec3 p_pre = _OF_DB_CLUSTER[cluster_idx] + elem_local * ((tipped || gpu_anim) ? 0.25 : inst.scale);
    vec3 n0 = _OF_DB_NORMALS[face];
    if (tipped) {
        float sx = sin(inst.scale), cx = cos(inst.scale);
        mat2 pitch = mat2(cx, sx, -sx, cx);
        p_pre.yz = pitch * p_pre.yz;
        n0.yz = pitch * n0.yz;
    }

    vec3 base_pos = inst.pos_rot.xyz;
    float rot_y = inst.pos_rot.w;
    if (gpu_anim) {
        float age_t = inst.scale + of_u.u_animParams.x;
        float hover = inst.pos_rot.w;
        float bob = sin(age_t * 0.1 + hover) * 0.1 + 0.1;
        base_pos.y += bob + 0.25;
        rot_y = age_t * 0.05 + hover;
    }
    float sin_y = sin(rot_y);
    float cos_y = cos(rot_y);
    vec3 world_pos = base_pos + vec3(
        p_pre.x * cos_y + p_pre.z * sin_y,
        p_pre.y,
        -p_pre.x * sin_y + p_pre.z * cos_y
    );


    vec3 wn = vec3(
        n0.x * cos_y + n0.z * sin_y,
        n0.y,
        -n0.x * sin_y + n0.z * cos_y
    );

    vec4 rect = uv_set.face_uvs[face];
    float uv_u = (q_slot == 2u || q_slot == 3u) ? rect.z : rect.x;
    float uv_v = (q_slot == 1u || q_slot == 2u) ? rect.w : rect.y;

    uint tint_p = (face == 0u) ? inst.top_tint_rgba8 : inst.side_tint_rgba8;
    vec4 col = vec4(
        float(tint_p & 0xFFu),
        float((tint_p >> 8u) & 0xFFu),
        float((tint_p >> 16u) & 0xFFu),
        float((tint_p >> 24u) & 0xFFu)
    ) * (1.0 / 255.0);

    _of_gl_Vertex = vec4(world_pos, 1.0);
    _of_gl_MultiTexCoord0 = vec4(uv_u, uv_v, 0.0, 1.0);
    _of_gl_MultiTexCoord1 = vec4(bl * 16.0, sl * 16.0, 0.0, 1.0);
    _of_gl_Color = col;
    _of_gl_Normal = normalize(wn + vec3(0.0, 1e-6, 0.0));
    _of_mc_Entity = vec4(float(of_u.u_stateInts.z), 0.0, 0.0, 1.0);
    _of_mc_midTexCoord = vec4(uv_u, uv_v, 0.0, 1.0);
    vec3 up_ref = abs(_of_gl_Normal.y) > 0.9 ? vec3(1.0, 0.0, 0.0) : vec3(0.0, 1.0, 0.0);
    _of_at_tangent = vec4(normalize(cross(up_ref, _of_gl_Normal)), 1.0);
    _of_at_midBlock = vec3(0.0);
}
"#,
            );
        }
        StageVertexKind::GpuParticle => {
            s.push_str(
                r#"
layout(std140, set = 2, binding = 0) uniform _OfParticleGlobals {
    vec4 cam_right_t;
    vec4 cam_up_pad;
} _of_pg;
struct _OfParticleInst {
    vec4 prev_pos_scale0;
    vec4 pos_scale1;
    vec4 uv_rect;
    vec4 color0;
    vec4 extra;
};
layout(std430, set = 2, binding = 1) readonly buffer _OfParticles {
    _OfParticleInst _of_p_inst[];
};

void _of_init_vertex_inputs() {
    uint vid = uint(gl_VertexIndex);
    uint iid = uint(gl_InstanceIndex);
    _OfParticleInst inst = _of_p_inst[iid];
    float t = clamp(_of_pg.cam_right_t.w, 0.0, 1.0);
    float mode = inst.extra.y;

    float sx = -1.0;
    float sy = -1.0;
    if (vid == 1u) {
        sx = 1.0;
        sy = -1.0;
    } else if (vid == 2u || vid == 4u) {
        sx = 1.0;
        sy = 1.0;
    } else if (vid == 5u) {
        sx = -1.0;
        sy = 1.0;
    }

    vec4 uv_rect = inst.uv_rect;
    vec3 world_pos = vec3(0.0);
    float alpha = mix(inst.color0.a, inst.extra.x, t);

    if (mode > 1.5) {
        uint frame = uint(((inst.uv_rect.x + t) * 15.0) / max(inst.uv_rect.y, 1.0));
        if (frame > 15u) {
            world_pos = of_u.u_cameraPosition.xyz;
            alpha = 0.0;
        } else {
            float u0 = float(frame % 4u) * 0.25;
            float v0 = float(frame / 4u) * 0.25;
            uv_rect = vec4(u0, v0, u0 + 0.24975, v0 + 0.24975);
            vec3 center = mix(inst.prev_pos_scale0.xyz, inst.pos_scale1.xyz, t);
            float half_sz = mix(inst.prev_pos_scale0.w, inst.pos_scale1.w, t);
            world_pos = center
                + _of_pg.cam_right_t.xyz * (sx * half_sz)
                + _of_pg.cam_up_pad.xyz * (sy * half_sz);
        }
    } else if (mode > 0.5) {
        vec3 p = inst.pos_scale1.xyz;
        world_pos = vec3(p.x + sx * 0.125, p.y + 0.005, p.z - sy * 0.125);
    } else {
        vec3 center = mix(inst.prev_pos_scale0.xyz, inst.pos_scale1.xyz, t);
        float half_sz = mix(inst.prev_pos_scale0.w, inst.pos_scale1.w, t);
        world_pos = center
            + _of_pg.cam_right_t.xyz * (sx * half_sz)
            + _of_pg.cam_up_pad.xyz * (sy * half_sz);
    }

    float uv_u = (sx > 0.0) ? uv_rect.z : uv_rect.x;
    float uv_v = (sy > 0.0) ? uv_rect.y : uv_rect.w;

    _of_gl_Vertex = vec4(world_pos, 1.0);
    _of_gl_MultiTexCoord0 = vec4(uv_u, uv_v, 0.0, 1.0);
    _of_gl_MultiTexCoord1 = vec4(240.0, 240.0, 0.0, 1.0);
    _of_gl_Color = vec4(inst.color0.rgb, alpha);
    _of_gl_Normal = vec3(0.0, 1.0, 0.0);
    _of_mc_Entity = vec4(0.0);
    _of_mc_midTexCoord = vec4(uv_u, uv_v, 0.0, 1.0);
    _of_at_tangent = vec4(1.0, 0.0, 0.0, 1.0);
    _of_at_midBlock = vec3(0.0);
}
"#,
            );
        }
    }
    s
}
