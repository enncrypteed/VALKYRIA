//! Verify all structure components, including rejected village starts.
//! First argument is the VillageOracle output, second the native recording.
use valkyria_world::worldgen::OverworldGenerator;
use std::fmt::Write as _;
use std::io::{BufWriter, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().collect();
    let input = std::fs::read_to_string(&args[1])?;
    let mut out = BufWriter::new(std::fs::File::create(&args[2])?);
    let mut last = None;
    let mut g = None;
    let mut stats = [0; 3];
    let mut failures = 0;
    let mut parts = 0;
    for line in input.lines() {
        let mut fields = line.split_whitespace();
        let seed: i64 = fields.next().ok_or("seed")?.parse()?;
        let gx: i32 = fields.next().ok_or("cell x")?.parse()?;
        let gz: i32 = fields.next().ok_or("cell z")?.parse()?;
        if last != Some(seed) {
            g = Some(OverworldGenerator::new(seed));
            last = Some(seed);
        }
        let plan = g.as_ref().unwrap().village_plan(gx, gz);
        let status = plan
            .as_ref()
            .map_or(0, |p| if p.sizeable() { 2 } else { 1 });
        stats[status] += 1;
        let (x, z) = g.as_ref().unwrap().village_candidate_chunk(gx, gz);
        let mut row = format!("{seed} {gx} {gz} {x} {z} {status}");
        if let Some(plan) = plan {
            parts += plan.pieces.len();
            for p in plan.pieces {
                write!(
                    &mut row,
                    " {:?},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                    p.kind,
                    p.x0,
                    p.z0,
                    p.x1,
                    p.z1,
                    p.facing,
                    p.depth,
                    plan.desert as u8,
                    p.terrace as u8,
                    p.tall as u8,
                    p.table,
                    p.crops[0],
                    p.crops[1],
                    p.crops[2],
                    p.crops[3]
                )?;
            }
        }
        writeln!(out, "{row}")?;
        if row != line {
            if failures < 5 {
                let i = row
                    .split_whitespace()
                    .zip(line.split_whitespace())
                    .position(|(a, b)| a != b)
                    .unwrap_or_else(|| {
                        row.split_whitespace()
                            .count()
                            .min(line.split_whitespace().count())
                    });
                println!(
                    "seed={seed} grid{x}/{z} field={i} java={:?} rust={:?}",
                    line.split_whitespace().nth(i),
                    row.split_whitespace().nth(i)
                );
            }
            failures += 1;
        }
    }
    out.flush()?;
    println!(
        "absent {} rejected {} villages {} pieces {} mismatches {}",
        stats[0], stats[1], stats[2], parts, failures
    );
    if failures != 0 {
        return Err("village layout differences".into());
    }
    Ok(())
}
