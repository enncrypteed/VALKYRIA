//! Compare the actual collision/selection routines against offline vanilla samples.
//! Input (tab separated): packed state, neighbor mask (-X,+X,-Z,+Z,-Y,+Y),
//! neighbor state, collision boxes, selection box and slipperiness.
use valkyria_physics::Aabb;
use valkyria_world::{
    block_props,
    block_shapes::{BlockStateLookup, selection_bounds_for_block},
    physics_bridge::push_block_collision_aabbs,
};
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};

struct Scene {
    state: u16,
    mask: u8,
    adjacent: u16,
}
impl BlockStateLookup for Scene {
    fn lookup_block_state(&self, x: i32, y: i32, z: i32) -> u16 {
        let side = match (x - 8, y - 64, z - 8) {
            (0, 0, 0) => return self.state,
            (-1, 0, 0) => 1,
            (1, 0, 0) => 2,
            (0, 0, -1) => 4,
            (0, 0, 1) => 8,
            (0, -1, 0) => 16,
            (0, 1, 0) => 32,
            _ => return 0,
        };
        if self.mask & side != 0 {
            self.adjacent
        } else {
            0
        }
    }
}
type Bounds = [f64; 6];
fn local(bb: Aabb) -> Bounds {
    [
        bb.min_x - 8.,
        bb.min_y - 64.,
        bb.min_z - 8.,
        bb.max_x - 8.,
        bb.max_y - 64.,
        bb.max_z - 8.,
    ]
}
fn parse(s: &str) -> Vec<Bounds> {
    if s == "-" {
        return Vec::new();
    }
    s.split(';')
        .map(|b| {
            let mut values = b.split(',');
            let a = std::array::from_fn(|_| values.next().unwrap().parse().unwrap());
            assert!(values.next().is_none());
            a
        })
        .collect()
}
fn compare(a: &mut [Bounds], b: &mut [Bounds]) -> bool {
    a.sort_by(|x, y| x.partial_cmp(y).unwrap());
    b.sort_by(|x, y| x.partial_cmp(y).unwrap());
    a.len() == b.len()
        && a.iter()
            .flatten()
            .zip(b.iter().flatten())
            .all(|(x, y)| (x - y).abs() <= 1e-6)
}
fn main() -> std::io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let source = BufReader::new(File::open(args.next().expect("path to vanilla TSV"))?);
    let mut out = BufWriter::new(File::create(args.next().expect("path to deltas TSV"))?);
    let query = Aabb::new(5., 61., 5., 11., 67., 11.);
    let mut counts = [0usize; 5];
    let mut boxes = Vec::new();
    let mut ids = std::collections::BTreeSet::new();
    let mut states = std::collections::BTreeSet::new();
    for line in source.lines() {
        let line = line?;
        let mut fields = line.split('\t');
        let mut next = || fields.next().expect("short vanilla record");
        let s = Scene {
            state: next().parse().unwrap(),
            mask: next().parse().unwrap(),
            adjacent: next().parse().unwrap(),
        };
        let id = s.state >> 4;
        ids.insert(id);
        states.insert(s.state);
        let mut collision = parse(next());
        let mut select = parse(next());
        let slip: f32 = next().parse().unwrap();
        counts[0] += 1;
        boxes.clear();
        push_block_collision_aabbs(&s, 8, 64, 8, s.state, query, &mut boxes);
        let mut actual: Vec<_> = boxes.iter().copied().map(local).collect();
        if !compare(&mut collision, &mut actual) {
            counts[1] += 1;
            writeln!(
                out,
                "{}\t{}\t{}\tcollision\t{:?}\t{:?}",
                s.state, s.mask, s.adjacent, collision, actual
            )?;
        }
        // A raw Block outline is not a selectable shape for air or fluids.
        if !matches!(id, 0 | 8..=11) {
            counts[4] += 1;
            let mut outline: Vec<_> = selection_bounds_for_block(&s, 8, 64, 8, s.state)
                .map(local)
                .into_iter()
                .collect();
            if !compare(&mut select, &mut outline) {
                counts[2] += 1;
                writeln!(
                    out,
                    "{}\t{}\t{}\toutline\t{:?}\t{:?}",
                    s.state, s.mask, s.adjacent, select, outline
                )?;
            }
        }
        let friction = block_props(s.state).slipperiness;
        if friction != slip {
            counts[3] += 1;
            writeln!(
                out,
                "{}\t{}\t{}\tfriction\t{}\t{}",
                s.state, s.mask, s.adjacent, slip, friction
            )?;
        }
    }
    out.flush()?;
    println!(
        "{} block IDs, {} states, {} cases",
        ids.len(),
        states.len(),
        counts[0]
    );
    println!(
        "{} collision differences, {} outline differences ({} checked), {} friction differences",
        counts[1], counts[2], counts[4], counts[3]
    );
    if counts[0] == 0 || counts[1..4] != [0; 3] {
        std::process::exit(2)
    }
    Ok(())
}
