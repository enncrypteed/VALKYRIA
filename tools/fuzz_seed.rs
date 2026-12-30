//! Runtime seed override shared only by offline gameplay tests.
pub fn seed(default: u64) -> u64 {
    let seed = match std::env::var("VALK_FUZZ_SEED") {
        Ok(value) => value.parse::<u64>().expect("VALK_FUZZ_SEED must be a decimal u64"),
        Err(std::env::VarError::NotPresent) => default,
        Err(err) => panic!("invalid VALK_FUZZ_SEED: {err}"),
    };
    assert_ne!(seed, 0, "xorshift requires a nonzero seed");
    eprintln!("{} VALK_FUZZ_SEED={seed}", std::thread::current().name().unwrap_or("fuzz"));
    seed
}

/// Small deterministic generator for the CPU property tests.
#[allow(dead_code)]
pub fn generator(default: u64) -> impl FnMut() -> u32 {
    let mut state = seed(default);
    move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 32) as u32
    }
}
