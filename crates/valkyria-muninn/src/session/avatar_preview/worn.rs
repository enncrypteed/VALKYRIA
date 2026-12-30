//! Local and remote cosmetic layers. The account cape and the player's skin keep their own GPU textures.
use super::wardrobe;
use valkyria_ui::overlay_ui::wardrobe::Item;
use glam::{Vec2, Vec3};
use valkyria_models::{
    EntityVertex, PLAYER_RENDER_SCALE, PlayerAnimState, armor_layers::CapePhysicsState,
    biped::LIVING_ENTITY_Y_OFFSET,
};
use valkyria_render::{EntityBatchTexture, LitEntityBatch};
use valkyria_ui::overlay_ui::wardrobe::Outfit;

// Double-resolution cape occupies the bottom half, mirrored wing in columns 40..64.
pub(crate) const KEY: u64 = u64::from_be_bytes(*b"VlkLocal");

#[derive(Default)]
pub(crate) struct Worn {
    texture: Option<u64>,
    outfit: Outfit,
    stamp: Option<u32>,
    paused: bool,
    moving_print: bool,
}
impl Worn {
    fn atlas_key(&self) -> u64 {
        if self.texture.is_none() && self.outfit[1].and_then(Item::cape).is_some_and(super::prints::hd) {
            valkyria_render::HD_OUTFIT_KEY
        } else {self.texture.unwrap_or(KEY)}
    }
    pub(crate) fn has_cape(&self) -> bool {
        self.outfit[1].is_some()
    }
    pub(crate) fn sync(
        &mut self,
        outfit: Outfit,
        visible: bool,
        now: f64,
        reduced: bool,
        wavy: bool,
        uploads: &mut Vec<(u64, Vec<u8>)>,
    ) {
        let animated_print=outfit[1].and_then(Item::cape).is_some_and(super::prints::animated);
        let animate = (wavy || animated_print) && !reduced;
        if self.outfit != outfit || self.paused != reduced || self.moving_print != animate {
            self.moving_print = animate;
            self.outfit = outfit;
            self.paused = reduced;
            self.stamp = None;
        }
        if !visible || outfit == [None;3] {
            self.stamp = None;
            return;
        }
        let tick = (now * 12.).floor() as u32;
        let stamp = if self.has_cape() && animate && (animated_print || outfit[1].and_then(Item::cape).is_some_and(|k| !super::prints::hd(k))) {
            tick
        } else {
            tick / 12 * 12
        };
        if self.stamp == Some(stamp) {
            return;
        }
        self.stamp = Some(stamp);
        let mut tex = vec![0; 64 * 64 * 4];
        if outfit[2].is_some() || outfit[1].is_some_and(Item::back_gear) || outfit[0].is_some_and(Item::modeled_wing) {
            for y in 0..4 { tex[y*256..y*256+16].fill(255); }
        }
        // Small legacy prints use the standard skin atlas.
        if let Some(k) = outfit[1].and_then(Item::cape).filter(|&k|k<24 && !super::prints::hd(k)) {
            let art = valkyria_models::cape_art::texture(
                k,
                if !animate {
                    0.
                } else {
                    (tick % 96) as f32 / 12.
                },
            );
            pack_cape(&mut tex, &art);
        }
        if let Some(item) = outfit[0].filter(|i| *i == Item::Duskwing || i.compact_wing() || i.feather()) {
            let pixels = if item.feather(){super::feathers::texture()}else if item==Item::Duskwing {super::dragon::texture()} else {super::compact::texture(item)};
            for row in 0..32 {
                let start=row*256+if row<4 {16} else {0};
                let end=(row+1)*256;
                tex[start..end].copy_from_slice(&pixels[start..end]);
            }
        } else if let Some(item) = outfit[0].filter(|i| !i.modeled_wing()) {
            for (y, row) in wardrobe::wing_pixels(item).chunks_exact(24 * 4).enumerate() {
                let at = (y * 64 + 40) * 4;
                tex[at..at + 96].copy_from_slice(row);
            }
        }
        if let Some(art)=outfit[2].and_then(super::inlay::art) {
            for y in 32..64 {
                let start=(y*64+44)*4;
                tex[start..start+80].copy_from_slice(&art[start..start+80]);
            }
        }
        if let Some(key)=self.texture {
            if let Some(index)=outfit[1].and_then(Item::cape).filter(|&i|super::prints::hd(i)){
                let side=if valkyria_render::is_remote_print(key){256}else{64};
                tex=remote_atlas(&tex,index,if reduced{0.}else{tick as f32/12.},side);
            }
        } else if let Some(index)=outfit[1].and_then(Item::cape) {
            tex=super::prints::compose(tex,index,if reduced{0.}else if index >= valkyria_ui::overlay_ui::wardrobe::LOCAL_PRINT {tick as f32/12.}else{(tick%96) as f32/12.});
        }
        uploads.push((self.atlas_key(), tex));
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn batch(
        &self,
        p: [f32; 3],
        anim: &PlayerAnimState,
        cape: &CapePhysicsState,
        partial: f32,
        show_cape: bool,
        wave: f32,
        motion: [f32; 3],
        armor: bool,
        bl: u8,
        sl: u8,
    ) -> Option<LitEntityBatch> {
        if self.outfit[0].is_none() && self.outfit[2].is_none() && !(show_cape && self.has_cape()) {
            return None;
        }
        let t = if self.paused {
            0.
        } else {
            anim.age_in_ticks / 20.
        };
        let unit = PLAYER_RENDER_SCALE / 16.;
        // Match the body joint, including the attack twist and crouch pivot.
        let torso = {
            use valkyria_models::{ModelBiped, MODEL_SCALE, armor_layers::ARMOR_LAYER_1_INFLATE};
            let mut model = ModelBiped::new_player();
            model.set_rotation_angles(anim);
            let world = model.body.world_matrix(ModelBiped::world_transform(p, anim), MODEL_SCALE);
            let pad = if armor { ARMOR_LAYER_1_INFLATE } else { 0. };
            world * glam::Mat4::from_scale(Vec3::new(1., -1., -1.) * MODEL_SCALE)
                * glam::Mat4::from_translation(-Vec3::Z * pad)
        };
        let body = Vec3::from(p) - Vec3::Y * LIVING_ENTITY_Y_OFFSET * PLAYER_RENDER_SCALE;
        let mut verts = Vec::new();
        let mut indices = Vec::new();
        if show_cape && self.outfit[1].and_then(Item::cape).is_some() {
            // Disabled or reduced motion pins the cape to the torso.
            valkyria_models::armor_layers::build_styled_cape_mesh(
                p,
                anim,
                cape,
                partial,
                if self.paused { 0. } else { wave },
                motion,
                &mut verts,
                &mut indices,
            );
            map_cape_uvs(&mut verts);
        }
        let mut add = |points: [Vec3; 4], uv: [Vec2; 4], shade: f32| {
            let pos = points.map(|v| torso.transform_point3(v));
            let normal = (pos[2] - pos[0]).cross(pos[3] - pos[1]).normalize_or_zero();
            let start = verts.len() as u32;
            for k in 0..4 {
                verts.push(EntityVertex {
                    pos: pos[k].to_array(),
                    uv: uv[k].to_array(),
                    normal: normal.to_array(),
                    color: [shade, shade, shade, 1.],
                });
            }
            indices.extend([0, 1, 2, 0, 2, 3, 2, 1, 0, 3, 2, 0].map(|i| i + start));
        };
        if let Some(item) = self.outfit[0].filter(|i| !i.modeled_wing()) {
            wardrobe::wings(item, t, |points, uv| {
                if item==Item::Duskwing || item.compact_wing() || item.feather() {
                    add(points,uv,1.);
                    return;
                }
                add(
                    points,
                    uv.map(|v| Vec2::new((40.05 + v.x * 23.9) / 64., (0.05 + v.y * 31.9) / 64.)),
                    if uv[0] == uv[2] { 0.7 } else { 1. },
                );
            });
        }
        for item in [self.outfit[0].filter(|i| i.modeled_wing()),
                     self.outfit[1].filter(|i| show_cape && i.back_gear())].into_iter().flatten() {
            wardrobe::gear::faces(item,t,|points,rgb| {
                let pos = points.map(|v| torso.transform_point3(v));
                let normal = (pos[1]-pos[0]).cross(pos[3]-pos[0]).normalize_or_zero();
                let start = verts.len() as u32;
                for v in pos {
                    verts.push(EntityVertex {pos:v.to_array(),uv:[2./64.;2],normal:normal.to_array(),
                        color:[rgb[0],rgb[1],rgb[2],1.]});
                }
                indices.extend([0,1,2,0,2,3].map(|i|i+start));
            });
        }
        if let Some(item) = self.outfit[2] {
            let neck = body - Vec3::Y * if anim.is_sneaking {4.2*unit} else {0.};
            super::inlay::panels(item,anim.head_yaw_deg,anim.head_pitch_deg,|points,uv| {
                let normal=(points[1]-points[0]).cross(points[3]-points[0]).normalize_or_zero();
                let start=verts.len() as u32;
                for (v,tex) in points.into_iter().zip(uv) {
                    verts.push(EntityVertex{pos:(neck+v*unit).to_array(),uv:tex.to_array(),
                        normal:normal.to_array(),color:[1.;4]});
                }
                indices.extend([0,1,2,0,2,3,2,1,0,3,2,0].map(|i|i+start));
            });
            wardrobe::hat_faces(item,t,anim.head_yaw_deg,anim.head_pitch_deg,|points,rgb| {
                let normal=(points[1]-points[0]).cross(points[3]-points[0]).normalize_or_zero();
                let start=verts.len() as u32;
                for v in points {
                    verts.push(EntityVertex {
                        pos:(neck+v*unit).to_array(),uv:[2./64.;2],normal:normal.to_array(),
                        color:[rgb[0],rgb[1],rgb[2],1.],
                    });
                }
                indices.extend([0,1,2,0,2,3].map(|i|i+start));
            });
        }
        Some(LitEntityBatch::opaque(
            EntityBatchTexture::CachedPlayerSkin(self.atlas_key()),
            verts,
            indices,
            bl,
            sl,
        ))
    }
}

// Every combination has a stable, bounded texture key. Players wearing the
// same items share one upload, but animate from their own pose and cape state.
#[derive(Default)]
pub(crate) struct RemoteOutfits {
    revision: Option<(u64, u64)>,
    players: std::collections::HashMap<[u8; 16], u64>,
    layers: std::collections::HashMap<u64, Worn>,
}
impl RemoteOutfits {
    pub(crate) fn get(&self, id: &[u8; 16]) -> Option<&Worn> {
        self.layers.get(self.players.get(id)?)
    }

    pub(crate) fn sync(
        &mut self,
        badges: &crate::badges::Badges,
        entities: &valkyria_entities::EntityStore,
        now: f64,
        reduced: bool,
        wavy: bool,
        uploads: &mut Vec<(u64, Vec<u8>)>,
    ) {
        let version = (badges.revision, entities.nametag_version());
        if self.revision != Some(version) {
            self.revision = Some(version);
            self.players.clear();
            let mut keys = std::collections::HashMap::new();
            let mut hd_count = 0;
            if badges.has_outfits() {
                for (_, entity) in entities.iter() {
                    let valkyria_entities::EntityKind::Player { uuid, .. } = entity.kind else {
                        continue;
                    };
                    let Some(outfit) = badges.outfit(uuid) else {
                        continue;
                    };
                    let [wing,cape]=crate::badges::encode(outfit);
                    if wing==0 && cape==0 {continue;}
                    let key=*keys.entry((wing,cape)).or_insert_with(|| {
                        let hd=outfit[1].and_then(Item::cape).is_some_and(super::prints::hd)
                            && hd_count<valkyria_render::REMOTE_PRINT_LIMIT;
                        if hd {hd_count+=1;}
                        let [hi,lo]=cape.to_be_bytes();
                        u64::from_be_bytes([b'V',b'l',b'k',b'R',if hd {b'C'}else{b'S'},wing as u8,hi,lo])
                    });
                    self.players.insert(uuid, key);
                    self.layers.entry(key).or_insert_with(|| Worn {
                        texture: Some(key),
                        outfit,
                        ..Default::default()
                    });
                }
            }
            self.layers
                .retain(|key, _| self.players.values().any(|k| k == key));
        }
        for layer in self.layers.values_mut() {
            layer.sync(layer.outfit, true, now, reduced, wavy, uploads);
        }
    }
}

// Sample a bundled print into the standard cape layout. The preview and
// local player retain the full 512px atlas. Remote players share one
// 256px atlas per distinct outfit, including both faces and the folded edge.
fn remote_atlas(base:&[u8],index:usize,t:f32,side:usize)->Vec<u8>{
    let Some(art)=super::prints::frame(index,t) else{return base.to_vec()};
    let scale=side/64;
    let mut dst=vec![0;side*side*4];
    // The top half contains the legacy 64px wing layer.
    for y in 0..32 {
        let start=y*scale*side*4;
        for x in 0..64 {
            let at=(y*64+x)*4;
            if base[at+3]==0 {continue;}
            for px in dst[start+x*scale*4..start+(x+1)*scale*4].chunks_exact_mut(4){
                px.copy_from_slice(&base[at..at+4]);
            }
        }
        for j in 1..scale {dst.copy_within(start..start+side*4,start+j*side*4);}
    }
    let stride=8/scale;
    for y in 0..32*scale{
        let at=(side/2+y)*side*4;
        for x in 0..20*scale {
            let src=(y*160+x)*stride*4;
            let col=std::array::from_fn::<_,4,_>(|k|{
                let p=src+k;
                let step=4*(stride-1);
                ((art[p] as u16+art[p+step] as u16+art[p+step*160] as u16+art[p+step*161] as u16+2)/4) as u8
            });
            let dest=at+(x+2*scale)*4;
            dst[dest..dest+4].copy_from_slice(&col);
        }
        let edge=at+2*scale*4;
        for i in 0..2*scale {dst.copy_within(edge..edge+4,at+i*4);}
        let mid=at+22*scale*4;
        dst.copy_within(at..mid,mid);
    }
    dst
}

// Shared by the settings viewer and the third-person layer.
pub(super) fn pack_cape(tex: &mut [u8], art: &[u8]) {
    if art.len()!=20*32*4 { return; }
    for y in 0..32usize {
        for x in 0..44usize {
            let u = (x % 22).saturating_sub(2);
            let src = (y * 20 + u) * 4;
            let dest = ((y + 32) * 64 + x) * 4;
            tex[dest..dest + 4].copy_from_slice(&art[src..src + 4]);
        }
    }
}
pub(super) fn map_cape_uvs(verts: &mut [EntityVertex]) {
    for v in verts {
        v.uv[0] *= 2.;
        v.uv[1] = (32.05 + (v.uv[1] * 32. - 1.).clamp(0., 16.) * 1.99375) / 64.;
    }
}

#[test]
fn headwear_follows_neck_and_coexists_with_both_back_layers() {
    use valkyria_ui::overlay_ui::wardrobe::{ITEMS,Item::*};
    let mut layer=Worn::default();
    let mut uploads=vec![];
    let cape=CapePhysicsState::at_position([0.;3],0.);
    let draw=|layer:&Worn,yaw:f32|layer.batch([0.;3],&PlayerAnimState{head_yaw_deg:yaw,..Default::default()},&cape,0.,true,0.,[0.;3],false,14,15).unwrap();
    for hat in ITEMS.into_iter().chain(valkyria_ui::overlay_ui::wardrobe::GEAR).filter(|x|x.slot()==2) {
        layer.sync([None,None,Some(hat)],true,0.,false,false,&mut uploads);
        let a=draw(&layer,0.);
        let b=draw(&layer,90.);
        assert!(!a.verts.is_empty());
        assert_eq!(a.verts.len(),b.verts.len());
        assert!(a.indices.iter().all(|i| (*i as usize)<a.verts.len()));
        for (u,v) in a.verts.iter().zip(&b.verts) {
            assert!((u.pos[1]-v.pos[1]).abs()<0.0001);
            assert!((u.pos[0]-v.pos[2]).abs()<0.0001);
        }
        layer.sync([Some(Frostbite),Some(Eclipse),Some(hat)],true,0.,false,true,&mut uploads);
        assert!(draw(&layer,0.).verts.len()>a.verts.len()+24);
    }
}

#[test]
fn wardrobe_local_hd_flower_and_synced_flower_use_separate_textures() {
    let mut local=Worn::default();
    let mut remote=Worn{texture:Some(93),..Default::default()};
    let outfit=[None,Some(Item::Ivory),None];
    let mut uploads=vec![];
    for layer in [&mut local,&mut remote] {
        layer.sync(outfit,true,0.,true,true,&mut uploads);
    }
    assert_eq!(uploads[0].0,valkyria_render::HD_OUTFIT_KEY);
    assert_eq!(uploads[0].1.len(),512*512*4);
    assert_eq!(uploads[1].0,93);
    assert_eq!(uploads[1].1.len(),64*64*4);
    assert!(uploads[1].1.iter().any(|&v|v>0));
}

#[test]
fn coupe_tracks_torso_in_world() {
    use valkyria_models::{ModelBiped, MODEL_SCALE, armor_layers::ARMOR_LAYER_1_INFLATE};
    let mut layer = Worn::default();
    layer.sync([None,Some(Item::NineEleven),None],true,0.,false,false,&mut vec![]);
    let p = [4_f32,64.,-6.];
    let cape = CapePhysicsState::at_position(p.map(f64::from),0.);
    for is_sneaking in [false,true] {
        for armor in [false,true] {
            let anim = PlayerAnimState { is_sneaking, body_yaw_deg: 73., swing_progress: 0.31, ..Default::default() };
            let batch = layer.batch(p,&anim,&cape,0.,true,0.,[0.;3],armor,14,15).unwrap();
            let mut model = ModelBiped::new_player();
            model.set_rotation_angles(&anim);
            let local = model.body.world_matrix(ModelBiped::world_transform(p,&anim), MODEL_SCALE).inverse();
            let back = 2. + if armor { ARMOR_LAYER_1_INFLATE } else { 0. };
            let mut touched = [[false;2];2];
            for v in batch.verts.iter() {
                let q = local.transform_point3(Vec3::from(v.pos))/MODEL_SCALE;
                assert!(q.z >= back - 0.001);
                if (q.z-back).abs() < 0.001 {
                    touched[usize::from(q.y>6.)][usize::from(q.x>0.)] = true;
                }
            }
            assert_eq!(touched, [[true;2];2]);
        }
    }
}

#[test]
fn wardrobe_back_gear_follows_animated_torso() {
    use valkyria_models::{ModelBiped, MODEL_SCALE};
    use valkyria_ui::overlay_ui::wardrobe::GEAR;
    let mut layer = Worn::default();
    let pos = [0.;3];
    let cape = CapePhysicsState::at_position([0.;3], 0.);
    for item in GEAR.into_iter().filter(|i| i.back_gear()) {
        layer.sync([None,Some(item),None],true,0.,false,false,&mut vec![]);
        let mut original = Vec::new();
        wardrobe::gear::faces(item,0.,|points,_|original.extend(points));
        for crouched in [false,true] {
            let anim = PlayerAnimState {
                is_sneaking:crouched, body_yaw_deg: -54., swing_progress:0.23,
                ..Default::default()
            };
            let batch=layer.batch(pos,&anim,&cape,0.,true,0.,[0.;3],false,14,15).unwrap();
            let mut model=ModelBiped::new_player();
            model.set_rotation_angles(&anim);
            let world=ModelBiped::world_transform(pos,&anim);
            let inv=model.body.world_matrix(world,MODEL_SCALE).inverse();
            assert_eq!(batch.verts.len(), original.len(), "{item:?}");
            for (vertex,source) in batch.verts.iter().zip(&original) {
                let local=inv.transform_point3(Vec3::from(vertex.pos))/MODEL_SCALE;
                assert!((local-*source*Vec3::new(1.,-1.,-1.)).length()<0.001,"{item:?}");
            }
        }
    }
}

#[test]
fn wardrobe_remote_collection_uses_the_same_print_and_pauses(){
    use valkyria_ui::overlay_ui::wardrobe::{COLLECTION,Item::*};
    for &(item,_,_,count) in &COLLECTION {
        let outfit=[Some(Aurora),Some(item),None];
        let key = u64::from_be_bytes(*b"VlkRCxyz");
        let mut layer=Worn{texture:Some(key),..Default::default()};
        let mut uploads=Vec::new();
        layer.sync(outfit,true,0.,false,false,&mut uploads);
        let (id,tex)=uploads.pop().unwrap();
        assert_eq!(id,key);
        assert_eq!(tex.len(),256*256*4);
        let start=128*256*4+32;
        let has_ink=tex[start..start+128*256*4-32].chunks_exact(4).any(|p|p[3]!=0);
        assert!(has_ink,"{item:?}");
        layer.sync(outfit,true,0.5,false,false,&mut uploads);
        assert_eq!(uploads.len(),usize::from(count>1));
        layer.sync(outfit,true,0.5,true,false,&mut uploads);
        assert_eq!(uploads.last().unwrap().1,tex);
        if item==Print085 {
            assert_ne!(uploads[0].1,tex);
        }
    }
}
