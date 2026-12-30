//! Emit biome IDs and X-fastest block states for TerrainOracle and RegionOracle.
use valkyria_world::worldgen::{
    EndGenerator, NetherGenerator, OverworldGenerator, OverworldWorldType,
};
use std::io::{BufWriter, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args_os().collect();
    let text = std::fs::read_to_string(&a[1])?;
    let mut out = BufWriter::new(std::fs::File::create(&a[2])?);
    let mut last = None;
    let mut overworld = None;
    let mut nether = None;
    let mut end = None;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let mut cols = line.split_whitespace();
        let kind = cols.next().ok_or("world type")?;
        let seed = cols.next().ok_or("seed")?.parse::<i64>()?;
        let x = cols.next().ok_or("x")?.parse::<i32>()?;
        let z = cols.next().ok_or("z")?.parse::<i32>()?;
        if last != Some((kind, seed)) {
            last = Some((kind, seed));
            match kind {
                "end" => end = Some(EndGenerator::new(seed)),
                "nether" => nether = Some(NetherGenerator::new(seed)),
                _ => {
                    overworld = Some(OverworldGenerator::new_with_options(
                        seed,
                        match kind {
                            "populated" | "structures" => OverworldWorldType::Default,
                            _ => OverworldWorldType::from_level_type(kind),
                        },
                        "",
                        kind == "structures",
                    ))
                }
            }
        }
        let chunk = match kind {
            "end" => end.as_ref().unwrap().generate_raw_chunk(x, z),
            "nether" => nether.as_ref().unwrap().generate_raw_chunk(x, z),
            "populated" | "structures" => overworld.as_ref().unwrap().generate_chunk(x, z),
            _ => overworld.as_ref().unwrap().generate_raw_chunk(x, z),
        };
        out.write_all(&chunk.biomes)?;
        for y in 0..256 {
            for z in 0..16 {
                for x in 0..16 {
                    out.write_all(&chunk.get_block(x, y, z).to_be_bytes())?;
                }
            }
        }
    }
    out.flush()?;
    Ok(())
}
