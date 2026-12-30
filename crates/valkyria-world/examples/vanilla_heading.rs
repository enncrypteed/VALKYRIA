//! Replay vanilla's jump and move-with-heading calls over successive ticks.
//! Use --inputs after the directory to replay raw movement keys instead.
use valkyria_physics::PlayerPhysicsState;
use valkyria_world::ClientWorld;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::PathBuf;
fn main() -> std::io::Result<()> {
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .expect("path to fixture directory"),
    );
    let keys = std::env::args_os().nth(2).is_some_and(|s| s == "--inputs");
    let mut world = ClientWorld::new();
    let mut p = PlayerPhysicsState::new(0., 0., 0., 0., 0.);
    let mut totals = [0; 3];
    let mut first = true;
    let mut max_error = 0f64;
    let mut out = BufWriter::new(File::create(dir.join(if keys {
        "inputs-diff.tsv"
    } else {
        "heading-diff.tsv"
    }))?);
    for line in BufReader::new(File::open(dir.join(if keys {
        "inputs.tsv"
    } else {
        "heading.tsv"
    }))?)
    .lines()
    {
        let line = line?;
        let mut f = line.split_whitespace();
        let _route: u32 = f.next().unwrap().parse().unwrap();
        let tick: u32 = f.next().unwrap().parse().unwrap();
        let base: u16 = f.next().unwrap().parse().unwrap();
        let block: u16 = f.next().unwrap().parse().unwrap();
        let yaw: f32 = f.next().unwrap().parse().unwrap();
        if tick == 0 {
            for x in 5..=11 {
                for z in 5..=11 {
                    world.set_block(x, 63, z, base);
                }
            }
            world.set_block(8, 64, 8, block);
            p = PlayerPhysicsState::new(8.5, 64., 7.23, yaw, 0.);
            p.on_ground = true;
            first = true;
            totals[0] += 1;
        }
        if keys {
            let mask: u8 = f.next().unwrap().parse().unwrap();
            let input = valkyria_physics::PlayerInput {
                forward: mask & 1 != 0,
                backward: mask & 2 != 0,
                left: mask & 4 != 0,
                right: mask & 8 != 0,
                jump: mask & 16 != 0,
                sneak: mask & 32 != 0,
                sprint: mask & 64 != 0,
                using_item: f.next().unwrap().parse().unwrap(),
            };
            p.tick(input, &world);
        } else {
            let sprint: bool = f.next().unwrap().parse().unwrap();
            p.set_sprinting(sprint);
            p.sneaking = f.next().unwrap().parse().unwrap();
            if f.next().unwrap() == "true" {
                p.jump()
            }
            let strafe = f.next().unwrap().parse().unwrap();
            let forward = f.next().unwrap().parse().unwrap();
            p.move_entity_with_heading(strafe, forward, &world);
        }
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
        let input_diff = keys
            && [p.sprinting, p.sneaking]
                != std::array::from_fn(|_| f.next().unwrap().parse::<bool>().unwrap());
        let peak = actual
            .iter()
            .zip(expected)
            .map(|(a, b)| (a - b).abs())
            .fold(0., f64::max);
        assert!(actual.iter().all(|v| v.is_finite()));
        max_error = max_error.max(peak);
        if (peak > 1e-8 || flags != wanted || input_diff) && first {
            writeln!(
                out,
                "{line}\t{actual:?} {flags:?} {peak} sprint={} sneak={}",
                p.sprinting, p.sneaking
            )?;
            totals[2] += 1;
            first = false;
        }
        totals[1] += 1;
    }
    out.flush()?;
    println!(
        "{} routes, {} movement steps, {} divergent routes, max absolute error {}",
        totals[0], totals[1], totals[2], max_error
    );
    if totals[0] == 0 || totals[2] != 0 {
        std::process::exit(2)
    }
    Ok(())
}
