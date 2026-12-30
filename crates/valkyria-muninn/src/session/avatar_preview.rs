//! Offscreen cosmetic viewer. It uses the same player, outer layers and cape
//! meshes as the live world. Only a transparent, depth-tested portrait reaches
//! the UI; the game camera and the player's equipment are untouched.
mod impact;
mod wardrobe;
mod fitting_tiles;
mod headwear;
mod dragon;
mod compact;
mod feathers;
mod prints;
mod studio_motion;
mod inlay;
mod worn;
pub(crate) use worn::{Worn,RemoteOutfits};
use glam::{Vec2, Vec3};
use valkyria_models::{
    armor_layers::{CapePhysicsState, build_styled_cape_mesh},
    biped::PlayerAnimState as Body,
    box_mesh::EntityVertex,
    cosmetics,
    mobs::player::{self, PlayerAnimState},
};
use valkyria_ui::{
    overlay_state::ModId,
    overlay_ui::{AVATAR_PREVIEW_KEY, AvatarInfo, AvatarRequest},
};
use std::time::{Duration, Instant};

const N: usize = 384;
type Upload = (u64, u32, u32, Vec<u8>);

#[derive(Default)]
pub(crate) struct AvatarPreview {
    guest: Option<(Vec<u8>, bool)>,
    catalog_cache: Option<Vec<u8>>,
    local_revision: usize,
    sample: Vec<u8>,
    last: Option<(AvatarRequest, u64, u64, bool, Instant, AvatarInfo)>,
    verts: Vec<EntityVertex>,
    triangles: Vec<u32>,
    depth: Vec<f32>,
    pixels: Vec<u8>,
    walk: Option<Walk>,
    impact: impact::Stage,
    pig_skin: Vec<u8>,
}
impl std::fmt::Debug for AvatarPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AvatarPreview")
            .field("vertices", &self.verts.len())
            .finish()
    }
}

struct Walk {
    tick: u32,
    cape: CapePhysicsState,
    z: f64,
    phase: f32,
    speed: f32,
}
impl Walk {
    fn new() -> Self {
        Self {
            tick: 0,
            cape: CapePhysicsState::at_position([0.; 3], 0.),
            z: 0.,
            phase: 0.,
            speed: 0.,
        }
    }
    fn sample(&mut self, req: AvatarRequest) -> (Body, f32, f32) {
        let now = req.time * 20.;
        let target = now.floor() as u32;
        if target < self.tick || target > self.tick + 8 {
            *self = Self::new();
            self.tick = target.saturating_sub(2);
        }
        let jump = |time: f64| {
            req.jump_start.map_or(0., |start| {
                let t = ((time - start) / 0.67).clamp(0., 1.);
                (4. * t * (1. - t)) as f32
            })
        };
        while self.tick < target {
            self.tick += 1;
            let tick = self.tick as f32;
            let lift = jump(self.tick as f64 / 20.);
            let speed = [0., 0.105, 0.245][req.speed.min(2)];
            self.speed += 0.32 * (speed - self.speed);
            self.z += self.speed as f64;
            self.phase += self.speed * 4.;
            let side = (tick * 0.095).sin() * self.speed * 0.45;
            self.cape
                .tick([side as f64, lift as f64 * 1.1, self.z], 0., lift < 0.005);
        }
        let partial = now.fract() as f32;
        let mut anim = Body::default();
        anim.limb_swing = self.phase + self.speed * 4. * partial;
        anim.limb_swing_amount = (self.speed * 4.).min(1.);
        anim.age_in_ticks = now as f32;
        anim.head_yaw_deg = (now as f32 * 0.059).sin() * 6.;
        anim.head_pitch_deg = (now as f32 * 0.073).sin() * 2.;
        (anim, partial, jump(req.time))
    }
}

impl AvatarPreview {
    pub(crate) fn set_particle_pack(&mut self, snapshot: &valkyria_assets::reload_snapshot::ResourceReloadSnapshot) {
        self.impact=impact::Stage::from_pack(snapshot);
        self.pig_skin.clear();
        if let Some(texture)=snapshot.mob_textures.get("pig") {
            if let Some(image)=image::RgbaImage::from_raw(texture.width,texture.height,texture.rgba.clone()) {
                self.pig_skin=image::imageops::resize(&image,64,32,image::imageops::FilterType::Nearest).into_raw();
            }
        }
        self.last=None;
    }

    pub(crate) fn frame(
        &mut self,
        mut req: AvatarRequest,
        skin: Option<&[u8]>,
        slim: bool,
        cape: Option<&[u8]>,
        info: &mut AvatarInfo,
    ) -> Option<Upload> {
        let rev = crate::local_capes::revision();
        if self.local_revision != rev {
            self.last = None;
            self.catalog_cache = None;
            self.local_revision = rev;
        }
        // The title camera already draws the live avatar. Only the six visible
        // cosmetics and three equipped slots need a texture in the fitting room.
        if let Some(items) = req.fitting_tiles {
            *info = AvatarInfo { available: true, ..AvatarInfo::default() };
            if let Some((prev, ..)) = self.last
                && prev.fitting_tiles == Some(items)
            {
                return None;
            }
            self.last = Some((req, 0, 0, false, Instant::now(), *info));
            return Some(fitting_tiles::build(items));
        }
        let skin = skin.filter(|s| s.len() == 64 * 64 * 4);
        let cape = cape.filter(|s| s.len() == 64 * 32 * 4);
        // Keep simulation time independent of the menu's render frequency.
        let fps = if req.outfit.is_some() { 30. } else { 60. };
        req.time = (req.time * fps).floor() / fps;
        // A refreshed skin can reuse the previous allocation, even with motion disabled.
        let fingerprint = |pixels: &[u8]| {
            use std::hash::{DefaultHasher, Hasher};
            let mut hash = DefaultHasher::new();
            hash.write(pixels);
            hash.finish()
        };
        let key = skin.map_or(0, fingerprint);
        let cloth_key = cape.map_or(0, fingerprint);
        if let Some((prev, k, ck, arms, stamp, meta)) = self.last
            && req == prev
            && k == key
            && ck == cloth_key
            && slim == arms
            && stamp.elapsed() < Duration::from_millis(650)
        {
            *info = meta;
            return None;
        }
        let want_cape = req.id == ModId::WavyCapes;
        let wardrobe_index=req.equipped_cape.and_then(|item|item.cape()).filter(|_|want_cape);
        let needs_fallback=want_cape && wardrobe_index.is_none() && cape.is_none();
        *info = AvatarInfo {
            available: true,
            sample_skin: skin.is_none(),
            sample_cape: needs_fallback && !req.account_only,
            missing_cape: needs_fallback && req.account_only,
            flat_skin: false,
            foot_y: 1.,
        };
        let (rgba, arms) = match skin {
            Some(data) => (data, slim),
            None => {
                let g = self
                    .guest
                    .get_or_insert_with(crate::night_menu::NightMenu::preview_guest);
                (g.0.as_slice(), g.1)
            }
        };
        if let Some(style) = req.finisher {
            self.last = Some((req, key, cloth_key, slim, Instant::now(), *info));
            let t = ((req.time % (style.seconds() + 0.30)) / style.seconds()).min(1.) as f32;
            let use_pig = req.animal && !self.pig_skin.is_empty();
            let (scene,rgba) = if use_pig {
                (super::finishers::Scene::pig(style,t),self.pig_skin.as_slice())
            } else {
                (super::finishers::Scene::sample(style,t,arms),rgba)
            };
            // Sample thin cords, curved edges and fast moving sparks at 2x.
            const SIDE: usize = 2*N;
            self.pixels.resize(SIDE*SIDE*4,0);
            self.pixels.fill(0);
            self.depth.resize(SIDE*SIDE,f32::NEG_INFINITY);
            self.depth.fill(f32::NEG_INFINITY);
            // Fit the entire motion in the preview at the default scale.
            // Keep the camera fixed across frames and respect manual rotation.
            let (cx, focus, extent) = match style.kind {
                0 => (-0.65, if use_pig { 1.10 } else { 1.43 }, 5.32),
                1 => (0., if use_pig { 1.98 } else { 2.36 }, 5.42),
                2 => (0.39, if use_pig { 0.72 } else { 1.1 }, 2.8),
                3 => (0., if use_pig { 1.32 } else { 1.65 }, 4.0),
                11 | 12 => (0., 1.43, 3.42),
                10 => (0., 1.63, 4.12),
                15 | 27 | 28 => (0., 1.16, 3.06),
                _ => (0., 1.07, 2.85),
            };
            let (pitch, yaw) = (req.pitch, req.yaw);
            let rotate = glam::Quat::from_rotation_x(-pitch.to_radians())
                * glam::Quat::from_rotation_y(yaw.to_radians());
            let project=|p| {
                let v=rotate*(Vec3::from_array(p)-Vec3::new(cx,focus,0.));
                Vec3::new(0.5,0.5,0.)*SIDE as f32 + Vec3::new(v.x,-v.y,v.z)*(SIDE as f32*req.zoom/extent)
            };
            static WHITE: [u8;64*64*4] = [255;64*64*4];
            for (mesh,tex) in [(&scene.skin,rgba),(&scene.props,WHITE.as_slice())] {
                for q in mesh.indices.chunks_exact(3) {
                    let v=[q[0],q[1],q[2]].map(|ix|mesh.verts[ix as usize]);
                    let n=rotate*Vec3::from(v[0].normal);
                    let light=(0.80+n.y*0.18+n.z*0.16-n.x*0.12).clamp(0.5,1.1);
                    let tint=std::array::from_fn(|i|v[0].color[i]*light);
                    raster::<SIDE>(v.map(|v|project(v.pos)),v.map(|v|Vec2::from(v.uv)),tex,tint,&mut self.pixels,&mut self.depth);
                }
            }
            let fade=scene.skin.verts.first().or_else(||scene.props.verts.first()).map_or(1.,|v| v.color[3]);
            let resolved=resolve_effect(&self.pixels,fade);
            return Some((AVATAR_PREVIEW_KEY,N as u32,N as u32,resolved));
        }
        if self
            .last
            .is_none_or(|(last, ..)| last.id != req.id || last.outfit.is_some() != req.outfit.is_some() || last.time > req.time)
        {
            self.walk = None;
        }
        let walk = self.walk.get_or_insert_with(Walk::new);
        // The particle viewer uses a fixed target. Only its emitter advances.
        let (body, partial, jump) = if req.impact.is_some() {
            (Body::default(), 0., 0.)
        } else {
            walk.sample(req)
        };
        let mut anim = PlayerAnimState::from(body);
        if req.outfit.is_some(){
            // Look slightly back toward the camera on a three-quarter view.
            let (sin,cos)=req.yaw.to_radians().sin_cos();
            anim.head_yaw_deg=anim.head_yaw_deg*0.4+sin*cos.max(0.)*32.;
            anim.head_pitch_deg=anim.head_pitch_deg*0.5-2.;
        }
        anim.slim_arms = arms;
        anim.head_only = req.head && !want_cape;
        let depth = if want_cape || req.impact.is_some() || req.outfit.is_some() {
            req.layer_depth
        } else if req.custom {
            req.strength
        } else {
            0.
        };
        self.verts.clear();
        self.triangles.clear();
        player::build_player_mesh([0.; 3], &anim, &mut self.verts, &mut self.triangles);
        if !want_cape {
            info.flat_skin = ![
                (32, 0, 64, 16),
                (0, 32, 56, 48),
                (0, 48, 16, 64),
                (48, 48, 64, 64),
            ]
            .iter()
            .any(|&(x, y, w, h)| {
                (y..h).any(|row| (x..w).any(|col| rgba[(row * 64 + col) * 4 + 3] > 16))
            });
        }
        if depth > 0. {
            cosmetics::extrude_skin(
                &mut self.verts,
                &mut self.triangles,
                if anim.head_only { 24 } else { 144 },
                rgba,
                depth,
            );
        }
        let boundary = self.triangles.len();
        let cape_start=self.verts.len();
        let equipped=wardrobe_index.map(|index|{
            let mut atlas=vec![0;64*64*4];
            let t=if req.custom {req.time as f32}else{0.};
            if !prints::hd(index) {worn::pack_cape(&mut atlas,&wardrobe::artwork(index,t));}
            prints::compose(atlas, index,t)
        });
        let texture = if !want_cape || info.missing_cape {
            None
        } else if let Some(tex)=equipped.as_deref(){
            Some(tex)
        } else if let Some(c) = cape {
            Some(c)
        } else {
            if self.sample.is_empty() {
                self.sample = cosmetics::valk_cape();
            }
            Some(self.sample.as_slice())
        };
        if texture.is_some() {
            build_styled_cape_mesh(
                [0.; 3],
                &body,
                &walk.cape,
                partial,
                if req.custom { req.strength } else { 0. },
                req.cape_motion,
                &mut self.verts,
                &mut self.triangles,
            );
        }
        if equipped.is_some(){
            worn::map_cape_uvs(&mut self.verts[cape_start..]);
        }
        let side=if req.outfit.is_some(){2*N}else{N};
        self.pixels.resize(side * side * 4, 0);
        self.pixels.fill(0);
        self.depth.resize(side * side, f32::NEG_INFINITY);
        self.depth.fill(f32::NEG_INFINITY);
        let (sy, cy) = req.yaw.to_radians().sin_cos();
        let (sp, cp) = req.pitch.to_radians().sin_cos();
        let scale = side as f32 * if req.head { 1.02 } else { 0.389 } * req.zoom;
        let focus = if req.head {
            1.64
        } else {
            1.035 + (req.zoom - 1.).max(0.) * 0.22
        };
        let transform = |[x, y, z]: [f32; 3]| {
            let u = x * cy + z * sy;
            let v = y - focus;
            let w = z * cy - x * sy;
            Vec3::new(
                side as f32 * 0.5 + scale * u,
                side as f32 * (0.5 - 0.085 * jump) + scale * (w * sp - v * cp),
                w * cp + v * sp,
            )
        };
        for (i, index) in self.triangles.chunks_exact(3).enumerate() {
            let cape_part = i * 3 >= boundary;
            let tex = if cape_part { texture.unwrap() } else { rgba };
            let v = [index[0], index[1], index[2]].map(|ix| self.verts[ix as usize]);
            let p = v.map(|v| transform(v.pos));
            let uv = v.map(|v| Vec2::from(v.uv));
            let normal = Vec3::from(v[0].normal);
            if !cape_part && !wardrobe::faces_camera(normal, sy, cy, sp, cp) {
                continue;
            }
            let shade = (0.76 + normal.y * 0.19 + (normal.z * cy - normal.x * sy) * 0.14
                - (normal.x * cy + normal.z * sy) * 0.09)
                .clamp(0.52, 1.05);
            if req.outfit.is_some(){
                raster::<{2*N}>(p,uv,tex,[shade;3],&mut self.pixels,&mut self.depth);
            }else{
                raster::<N>(p,uv,tex,[shade;3],&mut self.pixels,&mut self.depth);
            }
        }
        // Measure the opaque boots before wings and capes enter the depth buffer.
        if req.outfit.is_some() {
            info.foot_y=self.pixels.chunks_exact(4).rposition(|p|p[3]>0)
                .map_or(1.,|i|(i/side+1) as f32/side as f32);
        }
        if let Some((kind,style))=req.impact {
            self.impact.draw(kind,style,req.time,scale,transform,&mut self.pixels,&mut self.depth);
        }
        self.last = Some((req, key, cloth_key, slim, Instant::now(), *info));
        if let Some(outfit) = req.outfit {
            // The tile sheet is independent of the player's skin and pose.
            let tiles = self.catalog_cache.get_or_insert_with(fitting_tiles::catalog);
            return Some(wardrobe::frame(tiles,outfit,[anim.head_yaw_deg,anim.head_pitch_deg], req.time as f32, req.speed, req.strength,
                transform, &mut self.pixels, &mut self.depth));
        }
        Some((AVATAR_PREVIEW_KEY, N as u32, N as u32, self.pixels.clone()))
    }
}

// The UI uploads straight RGBA. Average RGB only across covered samples
// to avoid dark fringes on the stage. Coverage and global fade affect alpha.
fn resolve_effect(src: &[u8], fade: f32) -> Vec<u8> {
    let mut dst = vec![0; N * N * 4];
    for (row, out) in src.chunks_exact(16 * N).zip(dst.chunks_exact_mut(4 * N)) {
        let (top, bottom) = row.split_at(8 * N);
        for ((a,b),pixel) in top.chunks_exact(8).zip(bottom.chunks_exact(8)).zip(out.chunks_exact_mut(4)) {
            let count = (a[3] as u16 + a[7] as u16 + b[3] as u16 + b[7] as u16) / 255;
            if count == 0 { continue; }
            for k in 0..3 {
                pixel[k] = ((a[k] as u16 + a[k+4] as u16 + b[k] as u16 + b[k+4] as u16 + count/2) / count) as u8;
            }
            pixel[3] = (fade * count as f32 * 63.75).round() as u8;
        }
    }
    dst
}

use wardrobe::raster;

#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> AvatarRequest {
        AvatarRequest {
            outfit: None,
            fitting_tiles: None,
            equipped_cape: None,
            id: ModId::WavyCapes,
            time: 0.,
            speed: 1,
            yaw: 147.,
            pitch: 7.,
            zoom: 1.,
            head: false,
            custom: true,
            strength: 1.,
            account_only: false,
            cape_motion: [1., 1., 0.],
            layer_depth: 0.,
            jump_start: None,
            impact: None,
            finisher: None,
            animal: false,
        }
    }

    #[test]
    fn effect_edges_preserve_color_and_apply_fade_once() {
        let mut src = vec![0; N * N * 16];
        src[..4].copy_from_slice(&[200, 80, 120, 255]);
        src[8..16].copy_from_slice(&[255, 0, 0, 255, 1, 200, 0, 255]);
        let dst = resolve_effect(&src, 0.5);
        assert_eq!(&dst[..12], &[200, 80, 120, 32, 128, 100, 0, 64, 0, 0, 0, 0]);
    }

    #[test]
    fn particle_target_is_pixel_stable_while_bursts_animate() {
        use valkyria_ui::overlay_state::config::ParticleStyle;
        let mut renderer = AvatarPreview::default();
        let mut info = AvatarInfo::default();
        let still = ParticleStyle { density: 0, ..ParticleStyle::VANILLA };
        let mut req = AvatarRequest {
            id: ModId::Particles,
            speed: 0,
            yaw: -23.,
            pitch: 7.,
            impact: Some((0, still)),
            ..request()
        };
        let base = renderer.frame(req, None, false, None, &mut info).unwrap().3;
        assert!(base.chunks_exact(4).any(|p| p[3] > 0));
        for mode in 0..5 {
            req.impact = Some((mode, still));
            for time in [0.05, 0.18, 0.32, 0.75, 1.55, 1.65] {
                req.time = time;
                let image = renderer.frame(req, None, false, None, &mut info).unwrap().3;
                assert_eq!(image, base, "target changed during mode {mode} at {time}");
            }
        }
        req.impact = Some((0, ParticleStyle::VANILLA));
        req.time = 0.2;
        let hit = renderer.frame(req, None, false, None, &mut info).unwrap().3;
        req.time = 0.35;
        let later = renderer.frame(req, None, false, None, &mut info).unwrap().3;
        assert_ne!(hit, base);
        assert_ne!(hit, later);
        req.impact = Some((0, still));
        req.yaw += 45.;
        let rotated = renderer.frame(req, None, false, None, &mut info).unwrap().3;
        assert_ne!(rotated, base);
    }

    #[test]
    fn paused_cape_responds_to_wind_and_wave_speed() {
        let mut renderer = AvatarPreview::default();
        let mut meta = AvatarInfo::default();
        let mut req = request();
        req.time = 0.42;
        let mut last = Vec::new();
        for motion in [[1.,1.,0.], [1.,1.,18.], [1.6,1.,18.], [1.6,0.5,18.]] {
            req.cape_motion = motion;
            let (_, _, _, pixels) = renderer.frame(req, None, false, None, &mut meta).unwrap();
            assert_ne!(pixels, last);
            last = pixels;
        }
    }

    #[test]
    fn equipped_cape_overrides_account_and_invalidates_the_viewer(){
        use valkyria_ui::overlay_ui::wardrobe::Item;
        let mut viewer=AvatarPreview::default();
        let mut meta=AvatarInfo::default();
        let mut req=request();
        req.account_only=true;req.yaw=180.;req.custom=true;
        req.equipped_cape=Some(Item::Ivory);
        let ivory=viewer.frame(req,None,false,None,&mut meta).unwrap().3;
        assert!(!meta.missing_cape && !meta.sample_cape);
        let account=vec![255;64*32*4];
        assert_eq!(ivory,viewer.frame(req,None,false,Some(&account),&mut meta).unwrap().3);
        req.equipped_cape=Some(Item::Mochi);
        let mochi=viewer.frame(req,None,false,Some(&account),&mut meta).unwrap().3;
        assert_ne!(ivory,mochi);
        req.equipped_cape=None;
        assert_ne!(mochi,viewer.frame(req,None,false,Some(&account),&mut meta).unwrap().3);
        viewer.frame(req,None,false,None,&mut meta).unwrap();
        assert!(meta.missing_cape);
    }
    #[test]
    fn real_cape_layers_and_cached_pause() {
        let mut renderer = AvatarPreview::default();
        let mut meta = AvatarInfo::default();
        let mut req = request();
        let mut frames = Vec::new();
        for t in 0..=45 {
            req.time = t as f64 / 30.;
            let (_, _, _, pixels) = renderer.frame(req, None, false, None, &mut meta).unwrap();
            assert!(meta.available && meta.sample_cape && meta.sample_skin);
            assert!(pixels.chunks_exact(4).filter(|p| p[3] > 0).count() > 5000);
            if t == 0 || t == 45 {
                frames.push(pixels);
            }
        }
        assert_ne!(frames[0], frames[1]);
        assert!(renderer.frame(req, None, false, None, &mut meta).is_none());
        let wavy = renderer.triangles.len();
        req.custom = false;
        renderer.frame(req, None, false, None, &mut meta).unwrap();
        assert!(renderer.triangles.len() < wavy);
        let vanilla = renderer.triangles.len();
        req.account_only = true;
        renderer.frame(req, None, false, None, &mut meta).unwrap();
        assert!(meta.missing_cape && !meta.sample_cape && renderer.triangles.len() < vanilla);
        let cape = vec![230u8; 64 * 32 * 4];
        renderer
            .frame(req, None, false, Some(&cape), &mut meta)
            .unwrap();
        assert!(!meta.missing_cape && !meta.sample_cape);
        assert_eq!(renderer.triangles.len(), vanilla);
    }

    #[test]
    fn same_buffer_skin_change_updates_a_stationary_head() {
        let mut renderer = AvatarPreview::default();
        let mut meta = AvatarInfo::default();
        let mut req = request();
        req.id = ModId::SkinLayers;
        req.head = true;
        req.custom = false;
        req.yaw = 0.;
        let mut skin = vec![0; 64 * 64 * 4];
        for y in 0..16 {
            for x in 0..32 {
                skin[(64*y+x)*4..(64*y+x)*4+4].copy_from_slice(&[244, 0, 0, 255]);
            }
        }
        let first = renderer.frame(req, Some(&skin), false, None, &mut meta).unwrap().3;
        assert!(first.chunks_exact(4).any(|p| p[0] > 128 && p[3] == 255));
        assert!(renderer.frame(req, Some(&skin), false, None, &mut meta).is_none());
        for pixel in skin.chunks_exact_mut(4) { pixel.swap(0, 2); }
        let second = renderer.frame(req, Some(&skin), false, None, &mut meta).unwrap().3;
        assert_ne!(first, second);
        assert!(second.chunks_exact(4).any(|p| p[2] > 128 && p[3] == 255));
    }

    #[test]
    fn head_inspector_uses_headwear_and_3d_edges() {
        let mut renderer = AvatarPreview::default();
        let mut meta = AvatarInfo::default();
        let mut req = request();
        req.id = ModId::SkinLayers;
        req.yaw = 12.;
        req.head = true;
        req.custom = false;
        let (mut skin, slim) = crate::night_menu::NightMenu::preview_guest();
        for y in 8..11 {
            for x in 40..48 {
                skin[(y * 64 + x) * 4 + 3] = 255;
            }
        }
        let flat = renderer
            .frame(req, Some(&skin), slim, None, &mut meta)
            .unwrap()
            .3;
        assert_eq!(renderer.verts.len(), 48);
        req.custom = true;
        let extruded = renderer
            .frame(req, Some(&skin), slim, None, &mut meta)
            .unwrap()
            .3;
        assert_ne!(flat, extruded);
        assert!(!meta.sample_skin && !meta.flat_skin);
        assert!(renderer.verts.len() > 48);
    }
}

#[cfg(test)]
mod wardrobe_tests {
    use super::N;
    use valkyria_ui::overlay_ui::wardrobe::{ATLAS, ITEMS, Item::*};
    use crate::session::AvatarPreview;
    use valkyria_ui::overlay_state::{OverlayPage, OverlayRuntime};
    use valkyria_ui::overlay_ui::{AvatarInfo, avatar_request};

    #[test]
    #[ignore = "Exports the six-item wardrobe motion review when requested"]
    fn export_wardrobe_review() {
        use std::{io::Write,process::{Command,Stdio}};
        let Some(path)=std::env::var_os("VALKYRIA_WARDROBE_REVIEW") else {return;};
        let mut encoder=Command::new("ffmpeg").args(["-v","error","-y","-f","rawvideo","-pix_fmt","rgba","-s","1152x768","-r","24","-i","pipe:0","-c:v","libx264","-threads","4","-preset","fast","-crf","15","-pix_fmt","yuv420p","-movflags","+faststart"]).arg(path).stdin(Stdio::piped()).spawn().unwrap();
        let mut input=encoder.stdin.take().unwrap();
        let mut rt=OverlayRuntime::default();
        rt.open_menu();rt.page=OverlayPage::Wardrobe;
        let mut req=avatar_request(&mut rt,0.).unwrap();
        let mut actors:[AvatarPreview;6]=std::array::from_fn(|_|AvatarPreview::default());
        let mut frame=vec![0u8;N*N*6*4];
        for i in 0..192 {
            req.time=i as f64/24.;
            let phase=(i as f32/192.)*std::f32::consts::TAU;
            req.yaw=180.+phase.sin()*24.;
            for (j,piece) in [Mochi,Koi,Ivory,Aurora,Seraph,Monarch].into_iter().enumerate() {
                let mut outfit=[None;3];outfit[piece.slot()]=Some(piece);
                req.outfit=Some(outfit);
                req.zoom=if j<3{1.15}else{0.85};
                let (_,_,_,img)=actors[j].frame(req,None,false,None,&mut AvatarInfo::default()).unwrap();
                for y in 0..N {
                    let k=((y+(j/3)*N)*3*N+(j%3)*N)*4;
                    for x in 0..N {
                        let src=(y*2*N+x)*4;
                        let a=img[src+3] as f32/255.;
                        let falloff=1.-((x as f32/192.-1.).powi(2)+(y as f32/192.-1.).powi(2)).min(1.);
                        for ch in 0..3 {
                            let bg=[13.,12.,18.][ch]+piece.details().1[ch] as f32*0.15*falloff;
                            frame[k+x*4+ch]=(a*img[src+ch] as f32+(1.-a)*bg).round() as u8;
                        }
                        frame[k+x*4+3]=255;
                    }
                }
            }
            input.write_all(&frame).unwrap();
        }
        drop(input);
        assert!(encoder.wait().unwrap().success());
    }

    #[test]
    #[ignore="Render a three-piece wardrobe turntable"]
    fn export_regalia() {
        use std::{io::Write,process::{Command,Stdio}};
        let dir=std::path::PathBuf::from(std::env::var_os("VALK_COLLECTION").unwrap());
        let mut rt=OverlayRuntime::default();
        rt.open_menu(); rt.page=OverlayPage::Wardrobe;
        let mut req=avatar_request(&mut rt,0.).unwrap();
        let mut players:[AvatarPreview;3]=std::array::from_fn(|_|AvatarPreview::default());
        let mut encoder=Command::new("ffmpeg").args(["-v","error","-y","-f","rawvideo","-pix_fmt","rgba","-s","1536x512","-r","30","-i","pipe:0","-c:v","libx264","-threads","4","-preset","fast","-crf","15","-pix_fmt","yuv420p","-movflags","+faststart"]).arg(dir.join("Turntable.mp4")).stdin(Stdio::piped()).spawn().unwrap();
        let mut input=encoder.stdin.take().unwrap();
        let mut frame=vec![255u8;1536*512*4];
        let latest=std::env::var_os("VALK_AFTERHOURS").is_some();
        for i in 0..if latest {360}else{180} {
            let beat=(i as f32/180.)*std::f32::consts::TAU;
            req.time=i as f64/30.;
            let set=if std::env::var_os("VALK_STUDIO_PRINTS").is_some(){
                [[Lucky,LunarMoth,LastEmber],[RainCity,SunkenCity,Voyage],[Veiled,StormSigil,VioletPeak],[Wisteria,SilverFang,AstralKnight]][i/90]
            }else if std::env::var_os("VALK_CAPE_TRIAL").is_some(){
                [[FourLeaf,MuchWow,Rift],[Risk,KingBlade,RiskPaper],[BlueCave,BlueMoon,VioletPeak],[StormSigil,Cathedral,SixSeven]][i/90]
            }else if latest {[[Blame,SixSeven,Adore],[Daydream,Snowfall,Voyage],[Risk,Sleep,RainCode],[WhiteSteel,Cathedral,KingBlade]][i/90]}else{[Duskwing,Crown,Headphones]};
            for (j,piece) in set.into_iter().enumerate() {
                let mut outfit=[None;3];outfit[piece.slot()]=Some(piece);
                req.outfit=Some(outfit);
                req.zoom=if j==0 {0.88}else{0.87};
                req.pitch=if j==0 {4.}else{9.};
                req.yaw=match j {0=>173.+beat.sin()*62.,1=>19.+beat.sin()*58.,_=>-41.-beat.sin()*60.};
                if latest {
                    let swing=(i as f32/90.*std::f32::consts::TAU).sin();
                    req.pitch=[3.;3][j];
                    req.zoom=1.15;
                    req.yaw=180.+swing*15.;
                }
                let (_,_,_,img)=players[j].frame(req,None,false,None,&mut AvatarInfo::default()).unwrap();
                for y in 0..512 {
                    for x in 0..512 {
                        let dx=(x as f32-256.)/256.;
                        let dy=(y as f32-248.)/256.;
                        let k=(y*1536+j*512+x)*4;
                        let center=if latest {380.}else{[384.,202.,231.][j]};
                        let scale=if latest {193.}else{[384.,170.,156.][j]};
                        let sx=(384.+dx*scale) as usize;
                        let sy=(center+(y as f32-256.)*scale/256.) as usize;
                        let src=(sy*768+sx)*4;
                        let a=img[src+3] as f32/255.;
                        let tint=piece.details().1;
                        for c in 0..3 {
                            let bg=if latest { [52.,55.,68.][c] }else{ [11.,12.,20.][c] }+tint[c] as f32*0.14*(1.-dx*dx-dy*dy).max(0.);
                            frame[k+c]=(a*img[src+c] as f32+(1.-a)*bg).round() as u8;
                        }
                    }
                }
            }
            if i==0 {image::save_buffer(dir.join("Regalia.png"),&frame,1536,512,image::ColorType::Rgba8).unwrap();}
            input.write_all(&frame).unwrap();
        }
        drop(input);
        assert!(encoder.wait().unwrap().success());
    }

    #[test]
    #[ignore="Export original pixel collection with the live wardrobe renderer"]
    fn export_pixel_collection() {
        let path=std::path::PathBuf::from(std::env::var_os("VALK_COLLECTION").unwrap());
        let mut rt=OverlayRuntime::default();
        rt.open_menu(); rt.page=OverlayPage::Wardrobe;
        let mut req=avatar_request(&mut rt,0.).unwrap();
        let mut actor=AvatarPreview::default();
        let latest=std::env::var_os("VALK_AFTERHOURS").is_some();
        let trial=[Lucky,LunarMoth,RainCity,SunkenCity,Veiled,VioletPeak,Voyage,StormSigil,LastEmber,Spinal,Fallen,Ascend,Fracture,SilverFang,Wisteria,Solstice,Offline,NightRose,BlackLotus,TwoRavens,Halberd,AstralKnight,Ivory,ShatteredSky,PaleSwan,RocketLaunch,Ronin,Ouroboros];
        let mut all=ITEMS.into_iter().filter(|x|x.cape().is_some() && !x.retired()).collect::<Vec<_>>();
        all.sort_by_key(|x| x.cape());
        let (pieces,cols)=if std::env::var_os("VALK_GEAR").is_some(){(&valkyria_ui::overlay_ui::wardrobe::GEAR[..],3)}else if std::env::var_os("VALK_ALL_CAPES").is_some(){(&all[..],12)}else if std::env::var_os("VALK_CAPE_TRIAL").is_some(){(&trial[..],4)}else if latest {(&ITEMS[128..],8)}else{(&ITEMS[18..51],4)};
        let mut sheet=image::RgbaImage::new(cols as u32*320,pieces.len().div_ceil(cols) as u32*320);
        for (i,piece) in pieces.iter().copied().enumerate() {
            let slot=piece.slot();
            let mut outfit=[None;3];outfit[slot]=Some(piece);
            req.outfit=Some(outfit);
            req.time=1.5;
            req.yaw=if matches!(piece,PearlBow|Ribbon|NoirBow){167.}else{[165.,176.,18.][slot]};
            req.pitch=if slot==2 {7.} else {3.};
            req.zoom=if piece==Heaven {0.775}else if latest {[1.04,1.15,0.92][slot]}else{[0.89,1.15,0.93][slot]};
            let (_,_,_,img)=actor.frame(req,None,false,None,&mut AvatarInfo::default()).unwrap();
            let thumb=image::RgbaImage::from_raw(768,768,img[..768*768*4].to_vec()).unwrap();
            let mut canvas=image::RgbaImage::from_fn(768,768,|x,y|{
                let d=((x as f32-384.).hypot(y as f32-360.)/485.).min(1.);
                let tint=piece.details().1.map(|c|((1.-d)*c as f32*0.18) as u8);
                image::Rgba([44+tint[0],46+tint[1],57+tint[2],255])
            });
            image::imageops::overlay(&mut canvas,&thumb,0,0);
            canvas.save(path.join(format!("{piece:?}.png"))).unwrap();
            let small=image::imageops::resize(&canvas,320,320,image::imageops::FilterType::Lanczos3);
            image::imageops::replace(&mut sheet,&small,(i%cols*320) as i64,(i/cols*320) as i64);
        }
        sheet.save(path.join("Collection.png")).unwrap();
    }

    #[test]
    fn each_accessory_renders_on_the_model_and_in_its_own_tile() {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        rt.page = OverlayPage::Wardrobe;
        let mut req = avatar_request(&mut rt, 0.).unwrap();
        let mut renderer = AvatarPreview::default();
        let mut info = AvatarInfo::default();
        let mut shot = |outfit, time| {
            req.outfit = Some(outfit);
            req.time = time;
            let (key, w, h, img) = renderer.frame(req, None, false, None, &mut info).unwrap();
            assert_eq!((key, w, h), (ATLAS, 768, valkyria_ui::overlay_ui::wardrobe::ATLAS_HEIGHT as u32));
            img
        };
        let empty = shot([None;3], 0.);
        for item in ITEMS.into_iter().chain(valkyria_ui::overlay_ui::wardrobe::GEAR).chain(valkyria_ui::overlay_ui::wardrobe::bundled()) {
            let i = item.tile();
            if item.retired() { continue; }
            let mut outfit=[None;3];outfit[item.slot()]=Some(item);
            let image = shot(outfit, 0.);
            let mut changed = 0;
            let mut visible = 0;
            for (y, row) in image.chunks_exact(8 * N).enumerate() {
                if y>=2*N && (y-2*N) / 48 == i / 16 {
                    let x = ((i % 16) * 48) * 4;
                    visible += row[x..x + 4*48]
                        .chunks_exact(4)
                        .filter(|p| p[3] != 0)
                        .count();
                }
                if y>=2*N {continue;}
                let base = &empty[8*N*y..8*N*(y+1)];
                changed += row[..8 * N]
                    .iter()
                    .zip(base)
                    .filter(|(a, b)| a != b)
                    .count();
            }
            assert!(
                visible > 200 && changed > 100,
                "{item:?} {visible} {changed}"
            );
        }
        let mix = [Some(Seraph),Some(Mochi),Some(Crown)];
        assert_ne!(shot(mix, 0.2), shot(mix, 0.6));
    }
}
