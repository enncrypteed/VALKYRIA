//! Replay vanilla 1.8.9 single-step movement and targeting traces without connecting to a server.
use valkyria_physics::PlayerPhysicsState;
use valkyria_world::{ClientWorld, raycast_blocks};
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::PathBuf;
fn main() -> std::io::Result<()> {
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .expect("path to fixture directory"),
    );
    let mut world = ClientWorld::new();
    let mut prior = None;
    let mut totals = [0; 4];
    let mut out = BufWriter::new(File::create(dir.join("motion-diff.tsv"))?);
    for line in BufReader::new(File::open(dir.join("move.tsv"))?).lines() {
        let line = line?;
        let mut f = line.split_whitespace();
        let base: u16 = f.next().unwrap().parse().unwrap();
        let block: u16 = f.next().unwrap().parse().unwrap();
        if prior != Some(base) {
            for x in 5..=11 {
                for z in 5..=11 {
                    world.set_block(x, 63, z, base);
                }
            }
            prior = Some(base);
        }
        world.set_block(8, 64, 8, block);
        let [x, y, z, dx, dy, dz] =
            std::array::from_fn(|_| f.next().unwrap().parse::<f64>().unwrap());
        let mut p = PlayerPhysicsState::new(x, y, z, 0., 0.);
        p.motion_x = dx;
        p.motion_y = dy;
        p.motion_z = dz;
        p.on_ground = f.next().unwrap().parse().unwrap();
        p.sneaking = f.next().unwrap().parse().unwrap();
        p.move_entity(dx, dy, dz, &world);
        let actual = [
            p.pos_x, p.pos_y, p.pos_z, p.motion_x, p.motion_y, p.motion_z,
        ];
        let flags = [
            p.on_ground,
            p.is_collided_horizontally,
            p.is_collided_vertically,
        ];
        let expected: [f64; 6] = std::array::from_fn(|_| f.next().unwrap().parse::<f64>().unwrap());
        let wanted: [bool; 3] = std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
        let exact = actual
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 1e-8);
        if !exact || flags != wanted {
            writeln!(out, "{line}\t{actual:?} {flags:?}")?;
            totals[1] += 1;
        }
        totals[0] += 1;
    }
    out.flush()?;
    let mut out = BufWriter::new(File::create(dir.join("ray-diff.tsv"))?);
    let mut world = ClientWorld::new();
    for line in BufReader::new(File::open(dir.join("ray.tsv"))?).lines() {
        let line = line?;
        let mut f = line.split_whitespace();
        let state = f.next().unwrap().parse().unwrap();
        world.set_block(8, 64, 8, state);
        let axis: usize = f.next().unwrap().parse().unwrap();
        let mut dir = [0.; 3];
        dir[axis] = f.next().unwrap().parse().unwrap();
        let o = std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
        let target = f.next().unwrap();
        let hit = raycast_blocks(&world, o, dir, 2.4);
        let ok = if target == "-" {
            hit.is_none()
        } else {
            let face: u8 = target.parse().unwrap();
            let pos: [f64; 3] = std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
            hit.is_some_and(|h| {
                h.face as u8 == face
                    && h.hit_pos
                        .iter()
                        .zip(pos)
                        .all(|(a, b)| (a - b).abs() <= 1e-6)
            })
        };
        if !ok {
            writeln!(out, "{line}\t{:?}", hit.map(|h| (h.face, h.hit_pos)))?;
            totals[3] += 1
        }
        totals[2] += 1;
    }
    out.flush()?;
    println!(
        "movement {} cases, {} mismatches / ray {} cases, {} mismatches",
        totals[0], totals[1], totals[2], totals[3]
    );
    if totals[0] == 0 || totals[2] == 0 || totals[1] + totals[3] != 0 {
        std::process::exit(2)
    }
    Ok(())
}
