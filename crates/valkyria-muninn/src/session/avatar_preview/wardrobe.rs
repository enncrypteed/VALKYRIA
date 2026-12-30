//! Original accessories in player-model pixels. Both the store and fitting
//! room use these meshes and the avatar renderer's depth buffer.
use super::N;
use glam::{Quat, Vec2, Vec3, vec3};
use valkyria_models::biped::{LIVING_ENTITY_Y_OFFSET, PLAYER_RENDER_SCALE};
use valkyria_ui::overlay_ui::wardrobe::{ATLAS, ITEMS, Item, Item::*, Outfit};

include!("wing_models.rs");
#[path = "millinery.rs"]
mod millinery;
#[path = "gear.rs"]
pub(super) mod gear;

fn gear_preview<const SIDE:usize>(item:Item,t:f32,pose:impl Fn(Vec3)->Vec3,pixels:&mut [u8],depth:&mut [f32]) {
    gear::faces(item,t,|points,rgb| {
        let p=points.map(&pose);
        for triangle in [[0,1,2],[0,2,3]] {
            raster::<SIDE>(triangle.map(|i|p[i]),[Vec2::ZERO;3],&[255;4],rgb,pixels,depth);
        }
    });
}

pub(super) fn wings(item: Item, t: f32, mut emit: impl FnMut([Vec3; 4], [Vec2; 4])) {
    if item.feather() {return super::feathers::wings(item,t,emit);}
    if item.compact_wing() {return super::compact::wings(item,t,emit);}
    if item == Duskwing {
        return super::dragon::wings(t,emit);
    }
    // Wing loading differs by family. Let the outer flight feathers lag the root.
    let (rate, sweep, lift, depth) = match item {
        Monarch | Moonmoth | Mantis => (3.68, 0.38, 0.085, 0.34),
        Thunder | Prism | Frostbite => (1.84, 0.12, 0.048, 0.65),
        Cinder | Batwing | Voidfin => (2.18, 0.29, 0.128, 0.64),
        Seraph | Raven | Sunbird => (1.91, 0.24, 0.106, 0.82),
        Coral | Sakura | Evergreen | Honeycomb => (1.72, 0.14, 0.057, 0.56),
        _ => (2.14, 0.22, 0.092, 0.72),
    };
    for sign in [-1., 1.] {
        let point = |u: f32, v: f32| {
            let span = u * 24. - 4.;
            let reach = (span / 19.).clamp(0., 1.);
            let phase = t * rate - reach * 0.93;
            let beat = phase.sin() + 0.09 * (2. * phase).sin();
            let tilt = sweep + 0.125 + sweep * beat;
            let bank = lift * (phase - 0.66).sin();
            let flex = (span / 3.).clamp(0., 1.);
            let p = Quat::from_rotation_y(tilt * flex)
                * Quat::from_rotation_z(bank * flex)
                * vec3(span, 16. - v * 32., 0.);
            vec3(
                sign * (p.x + 4.),
                p.y - 3.,
                p.z - 1.62 - 1.68 * ((span + 2.) / 2.).clamp(0., 1.)
                    - reach * (1. - reach) * 5.2
                    + reach * (v - 0.5) * (1.2 + 1.1 * (phase - 0.9).sin()),
            )
        };
        // Give the silhouette thickness at grazing angles. Build the two
        // surfaces a column at a time and close only exposed texel edges.
        let art = wing_pixels(item);
        let occupied = |x: i32, y: i32| {
            (0..24).contains(&x) && (0..32).contains(&y) && art[(y * 24 + x) as usize * 4 + 3] != 0
        };
        let thickness = depth;
        let front: [Vec3; 25] = std::array::from_fn(|i| point(i as f32 / 24., 0.));
        let bottom: [Vec3; 25] = std::array::from_fn(|i| point(i as f32 / 24., 1.));
        let side = |i: usize| Vec3::Z * thickness * (1. - 0.68 * (i as f32 / 24.).powi(2));
        for x in 0..24i32 {
            let i = x as usize;
            let col = |i: usize, y: i32| front[i].lerp(bottom[i], y as f32 / 32.);
            if !(0..32).any(|y| occupied(x, y)) {
                continue;
            }
            let a = x as f32 / 24.;
            let b = (x + 1) as f32 / 24.;
            let uv = [
                Vec2::new(a, 0.),
                Vec2::new(b, 0.),
                Vec2::new(b, 1.),
                Vec2::new(a, 1.),
            ];
            let face = [front[i], front[i + 1], bottom[i + 1], bottom[i]];
            emit(face, uv);
            emit([face[0]-side(i), face[1]-side(i+1), face[2]-side(i+1), face[3]-side(i)], uv);
            for y in 0..32i32 {
                if !occupied(x, y) {
                    continue;
                }
                let color = [Vec2::new((x as f32 + 0.5) / 24., (y as f32 + 0.5) / 32.); 4];
                // Give raised feather ridges, veins and crystal facets a
                // bevel. Use the existing texel, so each palette stays intact.
                let lit = |x:i32,y:i32| {
                    let k = (y*24+x) as usize * 4;
                    (art[k] as u16 + 2*art[k+1] as u16 + art[k+2] as u16) / 4
                };
                if i>=6 && occupied(x,y+1) && lit(x,y)>lit(x,y+1)+43 {
                    let l = col(i,y) - side(i);
                    let r = col(i+1,y) - side(i+1);
                    let dl = col(i,y+1) - side(i);
                    let dr = col(i+1,y+1) - side(i+1);
                    let ridge = Vec3::Z * thickness * 0.56;
                    let a=l.lerp(dl,0.68)-ridge;
                    let b=r.lerp(dr,0.68)-ridge;
                    let uv=[Vec2::new((x as f32+0.25)/24.,(y as f32+0.25)/32.),
                        Vec2::new((x as f32+0.75)/24.,(y as f32+0.25)/32.),
                        Vec2::new((x as f32+0.75)/24.,(y as f32+0.75)/32.),
                        Vec2::new((x as f32+0.25)/24.,(y as f32+0.75)/32.)];
                    emit([l,r,b,a],uv);
                    emit([a,b,dr,dl],color);
                }
                let mut wall = |p: Vec3, q: Vec3, a, b| emit([p, q, q - side(b), p - side(a)], color);
                if !occupied(x - 1, y) {
                    wall(col(i, y), col(i, y + 1), i,i);
                }
                if !occupied(x + 1, y) {
                    wall(col(i + 1, y), col(i + 1, y + 1), i+1,i+1);
                }
                if !occupied(x, y - 1) {
                    wall(col(i, y), col(i + 1, y), i,i+1);
                }
                if !occupied(x, y + 1) {
                    wall(col(i, y + 1), col(i + 1, y + 1), i,i+1);
                }
            }
        }
    }
}

fn wing_preview<const SIDE: usize>(
    item: Item,
    t: f32,
    project: impl Fn(Vec3) -> Vec3,
    pixels: &mut [u8],
    depth: &mut [f32],
) {
    if item.modeled_wing() {return gear_preview::<SIDE>(item,t,project,pixels,depth);}
    let tex = if item.feather(){super::feathers::texture()}else if item.compact_wing(){super::compact::texture(item)} else if item==Duskwing {super::dragon::texture()} else {wing_pixels(item)};
    wings(item, t, |pos, uv| {
        let p = pos.map(&project);
        for tri in [[0, 1, 2], [0, 2, 3]] {
            raster::<SIDE>(
                tri.map(|k| p[k]),
                tri.map(|k| uv[k]),
                tex,
                [if item != Duskwing && !item.compact_wing() && !item.feather() && uv[0] == uv[2] { 0.65 } else { 1. }; 3],
                pixels,
                depth,
            );
        }
    });
}

// With Wavy Capes off, the back panel has a fixed angle even in the sprint preview.
fn drape<const SIDE: usize>(
    t: f32,
    speed: usize,
    wave: f32,
    tex: &[u8],
    project: impl Fn(Vec3) -> Vec3,
    pixels: &mut [u8],
    depth: &mut [f32],
) {
    let gait = if wave > 0. {
        [0., 0.46, 1.][speed.min(2)]
    } else {
        0.
    };
    let rows = if wave > 0. { 16 } else { 1 };
    let mut at = vec3(0., 0., -3.);
    let mut last = [at + Vec3::X * 5., at - Vec3::X * 5.];
    for j in 1..=rows {
        let v = j as f32 / rows as f32;
        let tilt = 0.105
            + gait * (0.62 + 0.07 * (t * 6.).sin())
            + wave * (0.12 + 0.23 * v * (t * 3. - v * 5.).sin());
        let (sn, cs) = tilt.sin_cos();
        at += vec3(0., -cs, -sn) * (16. / rows as f32);
        let row = [at + Vec3::X * 5., at - Vec3::X * 5.];
        let pos = [last[0], last[1], row[1], row[0]].map(&project);
        let v0 = (j - 1) as f32 / rows as f32;
        let uv = [
            Vec2::new(0., v0),
            Vec2::new(1., v0),
            Vec2::new(1., v),
            Vec2::new(0., v),
        ];
        for tri in [[0, 1, 2], [0, 2, 3]] {
            raster::<SIDE>(
                tri.map(|k| pos[k]),
                tri.map(|k| uv[k]),
                tex,
                [1.; 3],
                pixels,
                depth,
            );
        }
        last = row;
    }
}

pub(super) fn artwork(index: usize, t: f32) -> Vec<u8> {
    if let Some(pixels)=super::prints::frame(index,t){return pixels.into_owned();}
    valkyria_models::cape_art::texture(index, t)
}

// Coordinates are head-local skin pixels. The pivot stays at the neck as the head turns.
pub(super) fn hat_faces(item:Item,t:f32,yaw:f32,pitch:f32,mut emit:impl FnMut([Vec3;4],[f32;3])) {
    let pose=Quat::from_rotation_y(-yaw.to_radians()) * Quat::from_rotation_x(pitch.to_radians());
    if item == Halo { return millinery::halo(t,pose,emit); }
    if item.modeled_hat() {
        return gear::faces(item,t,|p,c|emit(p.map(|v|pose*v),c));
    }
    if matches!(item,Onyx|Porcelain) {
        let ivory=item==Porcelain;
        for sign in [-1.,1.] {
            // Polygon rings start just inside the skin's outer layer.
            let ring=|x:f32,y:f32,z:f32,r:f32| -> [Vec3;8] {
                std::array::from_fn(|i| {
                    let a=(i as f32+0.5)*std::f32::consts::FRAC_PI_4;
                    pose*vec3(sign*(x+r*a.cos()),4.+y,z+r*a.sin()*0.89)
                })
            };
            let mut last=ring(3.92,1.9,1.9,0.82);
            for (x,y,z,r) in [(4.32,2.7,1.95,1.04),(4.58,3.55,2.,0.88),(4.52,4.48,2.08,0.63),(4.18,5.25,2.29,0.39),(3.18,6.55,2.77,0.015)] {
                let next=ring(x,y,z,r);
                for i in 0..8 {
                    let j=(i+1)%8;
                    let light=[0.78,1.0,0.99,0.66,0.49,0.62,0.73,0.84][i];
                    let rgb=if ivory {[1.,0.98,0.92]}else{[0.133,0.131,0.161]};
                    emit(if sign>0. {[last[j],last[i],next[i],next[j]]}else{[last[i],last[j],next[j],next[i]]},rgb.map(|c|c*light));
                }
                last=next;
            }
        }
        return;
    }
    super::headwear::boxes(item,t,|lo,hi,rgb| {
        if millinery::edge(item,lo,hi,pose,rgb,&mut emit) {return;}
        let corners:[Vec3;8]=std::array::from_fn(|i| {
            let at=|axis:usize| if i & (1usize<<axis)==0 {lo[axis]} else {hi[axis]};
            pose * vec3(at(0), at(1)+4., at(2))
        });
        for (face,gain) in [
            ([4,5,7,6],1.0), ([1,0,2,3],0.84), ([0,4,6,2],0.80),
            ([5,1,3,7],0.91), ([6,7,3,2],1.09), ([0,1,5,4],0.65)
        ] {
            emit(face.map(|i|corners[i]),rgb.map(|c|(c as f32 * gain/255.).min(1.)));
        }
    });
}

fn hat_preview<const SIDE:usize>(item:Item,t:f32,angles:[f32;2],pose:impl Fn(Vec3)->Vec3,pixels:&mut [u8],depth:&mut [f32]) {
    if let Some(tex)=super::inlay::art(item) {
        super::inlay::panels(item,angles[0],angles[1],|points,uv| {
            let p=points.map(&pose);
            for triangle in [[0,1,2],[0,2,3]] {
                raster::<SIDE>(triangle.map(|i|p[i]),triangle.map(|i|uv[i]),tex,[1.;3],pixels,depth);
            }
        });
    }
    hat_faces(item,t,angles[0],angles[1],|points,rgb| {
        let p=points.map(&pose);
        for triangle in [[0,1,2],[0,2,3]] {
            raster::<SIDE>(triangle.map(|i|p[i]),[Vec2::ZERO;3],&[255;4],rgb,pixels,depth);
        }
    });
}

pub(super) fn equipped<const SIDE: usize>(
    outfit: Outfit,
    angles: [f32;2],
    t: f32,
    speed: usize,
    wave: f32,
    project: impl Fn([f32; 3]) -> Vec3,
    pixels: &mut [u8],
    depth: &mut [f32],
) {
    let pose = |p: Vec3| {
        project(((p / 16. - Vec3::Y * LIVING_ENTITY_Y_OFFSET) * PLAYER_RENDER_SCALE).to_array())
    };
    if let Some(pack) = outfit[1].filter(|i|i.back_gear()) {
        gear_preview::<SIDE>(pack,t,&pose,pixels,depth);
    }
    if let Some(k) = outfit[1].and_then(Item::cape) {
        let tex = artwork(k, if wave <= 0. && k < valkyria_ui::overlay_ui::wardrobe::LOCAL_PRINT { 0. } else { t });
        drape::<SIDE>(t, speed, wave, &tex, pose, pixels, depth);
    }
    if let Some(item) = outfit[0] {
        wing_preview::<SIDE>(item, t, pose, pixels, depth);
    }
    if let Some(item) = outfit[2] {
        hat_preview::<SIDE>(item,t,angles,pose,pixels,depth);
    }
}

pub(super) fn frame(
    catalog_pixels: &[u8],
    outfit: Outfit,
    angles: [f32;2],
    t: f32,
    speed: usize,
    wave: f32,
    project: impl Fn([f32; 3]) -> Vec3,
    pixels: &mut [u8],
    depth: &mut [f32],
) -> super::Upload {
    equipped::<{ 2 * N }>(outfit, angles, t, speed, wave, project, pixels, depth);
    let mut atlas = vec![0; 16*N*N + catalog_pixels.len()];
    atlas[..16 * N * N].copy_from_slice(&pixels[..16 * N * N]);
    atlas[16 * N * N..].copy_from_slice(catalog_pixels);
    (ATLAS, 2 * N as u32, valkyria_ui::overlay_ui::wardrobe::ATLAS_HEIGHT as u32, atlas)
}

// Transparent hat pixels must not expose the inside of the opposite face.
pub(super) fn faces_camera(n: Vec3, sy: f32, cy: f32, sp: f32, cp: f32) -> bool {
    (n.z * cy - n.x * sy) * cp + n.y * sp > 0.
}

pub(super) fn raster<const SIDE: usize>(
    p: [Vec3; 3],
    uv: [Vec2; 3],
    tex: &[u8],
    shade: [f32; 3],
    rgba: &mut [u8],
    depth: &mut [f32],
) {
    let a = p[0];
    let b = p[1] - a;
    let c = p[2] - a;
    let det = b.x * c.y - c.x * b.y;
    if det.abs() < 0.0001 {
        return;
    }
    let inv = det.recip();
    let min = a.min(p[1]).min(p[2]).floor().max(Vec3::ZERO);
    let max = a.max(p[1]).max(p[2]).ceil().min(Vec3::splat(SIDE as f32));
    let width: usize = match tex.len() {
        4 => 1,
        163840 => 160,
        1048576 => 512,
        2560 => 20,
        3072 => 24,
        _ => 64,
    };
    let height = tex.len() / (width * 4);
    let du = uv[1] - uv[0];
    let dv = uv[2] - uv[0];
    for y in min.y as usize..max.y as usize {
        for x in min.x as usize..max.x as usize {
            let dx = x as f32 + 0.5 - a.x;
            let dy = y as f32 + 0.5 - a.y;
            let u = (dx * c.y - dy * c.x) * inv;
            let v = (b.x * dy - b.y * dx) * inv;
            if u < -0.00001 || v < -0.00001 || u + v > 1.00001 {
                continue;
            }
            let i = y * SIDE + x;
            let z = a.z + b.z * u + c.z * v;
            if z <= depth[i] + 0.00001 {
                continue;
            }
            let t = uv[0] + du * u + dv * v;
            let j = (((t.y * height as f32) as usize).min(height - 1) * width
                + ((t.x * width as f32) as usize).min(width - 1))
                * 4;
            if tex[j + 3] < 16 {
                continue;
            }
            depth[i] = z;
            for k in 0..3 {
                rgba[4 * i + k] = (tex[j + k] as f32 * shade[k]).round() as u8;
            }
            rgba[4 * i + 3] = 255;
        }
    }
}

#[test]
fn wings_attach_inside_both_shoulders_throughout_flap() {
    for item in ITEMS.into_iter().filter(|i| i.slot()==0) {
        let anchors =
            |time| {
                let mut points = Vec::new();
                wings(item, time, |quad, uv| {
                    if uv[0] == uv[2] {
                        points.extend(quad.into_iter().filter(|p| {
                            p.x.abs() <= 3. && p.z >= -2. && (-6.0..=0.).contains(&p.y)
                        }));
                    }
                });
                points
            };
        let rest = anchors(0.);
        for sign in [-1., 1.] {
            assert!(rest.iter().any(|p| p.x * sign > 0.), "{item:?}");
        }
        for t in [0.3, 0.7, 1.3, 2.] {
            assert_eq!(rest, anchors(t), "{item:?}");
        }
    }
}
