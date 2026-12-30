//! Differential replay of the client-side liquid acceleration contribution at one cell.
use valkyria_world::block_shapes::{BlockStateLookup, compute_liquid_flow_vector};
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::PathBuf;
struct Scene([u16; 5]);
impl BlockStateLookup for Scene {
    fn lookup_block_state(&self, x: i32, y: i32, z: i32) -> u16 {
        match (x, y, z) {
            (8, 64, 8) => self.0[0],
            (9, 64, 8) => self.0[1],
            (9, 65, 8) => self.0[2],
            (9, 63, 8) => self.0[3],
            (8, 64, 7) => self.0[4],
            _ => 0,
        }
    }
}
fn main() -> std::io::Result<()> {
    let dir = PathBuf::from(std::env::args_os().nth(1).expect("path to trace folder"));
    let mut checked = 0;
    let mut mismatch = 0;
    let mut peak = 0f64;
    let mut out = BufWriter::new(File::create(dir.join("flow-diff.tsv"))?);
    for line in BufReader::new(File::open(dir.join("flows.tsv"))?).lines() {
        let line = line?;
        let mut f = line.split_whitespace();
        let world = Scene(std::array::from_fn(|_| f.next().unwrap().parse().unwrap()));
        let target: [f64; 3] = std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
        let v = compute_liquid_flow_vector(&world, 8, 64, 8, world.0[0] >> 4 >= 10);
        for (x, y) in v.iter().zip(target) {
            peak = peak.max((x - y).abs());
        }
        if !v.iter().zip(target).all(|(a, b)| (a - b).abs() < 1e-8) {
            writeln!(out, "{line}\t{v:?}")?;
            mismatch += 1;
        }
        checked += 1;
    }
    out.flush()?;
    println!("{checked} flow samples, {mismatch} vector differences, max {peak}");
    use valkyria_physics::{PlayerInput, PlayerPhysicsState};
    let mut world = valkyria_world::ClientWorld::new();
    for x in 5..=11 {
        for z in 5..=11 {
            world.set_block(x, 63, z, 16);
        }
    }
    let mut p = PlayerPhysicsState::new(0., 0., 0., 0., 0.);
    let mut routes = 0;
    let mut ticks = 0;
    let mut first = true;
    let mut differences = 0;
    let mut largest = 0f64;
    let mut out = BufWriter::new(File::create(dir.join("water-diff.tsv"))?);
    for line in BufReader::new(File::open(dir.join("water.tsv"))?).lines() {
        let line = line?;
        let mut f = line.split_whitespace();
        let _id = f.next().unwrap();
        let tick: u32 = f.next().unwrap().parse().unwrap();
        let [left, right, front, wall] =
            std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
        if tick == 0 {
            world.set_block(8, 64, 8, left);
            world.set_block(9, 64, 8, right);
            world.set_block(8, 64, 7, front);
            world.set_block(8, 64, 9, wall);
            p = PlayerPhysicsState::new(8.82, 64., 8.48, 0., 0.);
            p.on_ground = true;
            routes += 1;
            first = true;
        }
        let expected: [f64; 6] = std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
        let flags: [bool; 2] = std::array::from_fn(|_| f.next().unwrap().parse().unwrap());
        p.tick(PlayerInput::default(), &world);
        let actual = [
            p.pos_x, p.pos_y, p.pos_z, p.motion_x, p.motion_y, p.motion_z,
        ];
        assert!(actual.iter().all(|v| v.is_finite()));
        let received = [p.on_ground, p.in_water];
        let error = actual
            .iter()
            .zip(expected)
            .map(|(x, y)| (x - y).abs())
            .fold(0., f64::max);
        largest = largest.max(error);
        if first && (error > 1e-10 || flags != received) {
            writeln!(out, "{line}\t{actual:?} {received:?} {error}")?;
            differences += 1;
            first = false;
        }
        ticks += 1;
    }
    out.flush()?;
    println!("{routes} water routes, {ticks} steps, {differences} divergent routes, max {largest}");
    if checked == 0 || mismatch != 0 || routes == 0 || differences != 0 {
        std::process::exit(2)
    }
    Ok(())
}
