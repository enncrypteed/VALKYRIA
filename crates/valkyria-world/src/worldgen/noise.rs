//! Exact 48-bit Java LCG (`java.util.Random`) and vanilla 1.8.9 Perlin / Simplex noise generators.

mod improved;
mod simplex;
#[cfg(test)]
mod tests;
pub use improved::{NoiseGeneratorImproved, NoiseGeneratorOctaves};
pub use simplex::{NoiseGeneratorPerlin, NoiseGeneratorSimplex};

/// Exact `java.util.Random` 48-bit Linear Congruential Generator backed by [`valkyria_core::JavaLcg`].
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorldGenRng {
    lcg: valkyria_core::JavaLcg,
}

impl WorldGenRng {
    /// Creates a new Java LCG seeded identically to `new java.util.Random(seed)`.
    #[inline]
    pub const fn new(seed: i64) -> Self {
        Self {
            lcg: valkyria_core::JavaLcg::new(seed),
        }
    }

    /// Reseeds this RNG identically to `Random.setSeed(seed)`.
    #[inline]
    pub fn set_seed(&mut self, seed: i64) {
        self.lcg.set_seed(seed);
    }

    /// Returns the raw internal 48-bit state.
    #[inline]
    pub const fn raw_state(&self) -> u64 {
        self.lcg.raw_seed()
    }

    /// Exact `Random.next(int bits)`.
    #[inline]
    pub fn next_bits(&mut self, bits: u32) -> i32 {
        self.lcg.next(bits)
    }

    /// Exact `Random.nextInt()`.
    #[inline]
    pub fn next_i32(&mut self) -> i32 {
        self.lcg.next_i32()
    }

    /// Exact `Random.nextInt(int bound)` with rejection sampling matching Java's implementation.
    #[inline]
    pub fn next_int(&mut self, bound: i32) -> i32 {
        self.lcg.next_int(bound)
    }

    /// Advances the RNG identically to `let _ = self.next_int(5)` without performing an integer
    /// division on the 99.99999986% non-rejection path (100% bit-exact with `next_int(5)`).
    #[inline]
    pub fn skip_next_int_5(&mut self) {
        self.lcg.skip_next_int_5();
    }

    /// Advances the RNG identically to `for _ in 0..n { self.skip_next_int_5(); }`.
    #[inline]
    pub fn skip_next_int_5_n(&mut self, n: usize) {
        self.lcg.skip_next_int_5_n(n);
    }

    /// Advances the RNG identically to `for _ in 0..16 { self.skip_next_int_5(); }`.
    #[inline]
    pub fn skip_next_int_5_x16(&mut self) {
        self.lcg.skip_next_int_5_x16();
    }

    /// Advances the RNG identically to `for _ in 0..11 { self.skip_next_int_5(); }`.
    #[inline]
    pub fn skip_next_int_5_x11(&mut self) {
        self.lcg.skip_next_int_5_x11();
    }

    /// Advances the RNG identically to `for _ in 0..n { let _ = self.next_f64(); }`.
    #[inline]
    pub fn skip_next_f64_n(&mut self, n: usize) {
        self.lcg.skip_next_double_n(n);
    }

    /// Exact `Random.nextLong()`.
    #[inline]
    pub fn next_long(&mut self) -> i64 {
        self.lcg.next_long()
    }

    /// Exact `Random.nextFloat()`.
    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        self.lcg.next_float()
    }

    /// Exact `Random.nextDouble()`.
    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        self.lcg.next_double()
    }

    /// Exact `Random.nextBoolean()`.
    #[inline]
    pub fn next_bool(&mut self) -> bool {
        self.lcg.next_boolean()
    }
}

/// Exact `MathHelper.floor_double_long`.
#[inline]
pub(super) fn floor_double_long(value: f64) -> i64 {
    let i = value as i64;
    if value < i as f64 { i - 1 } else { i }
}

/// Exact `MathHelper.denormalizeClamp`.
#[inline]
pub(super) fn denormalize_clamp(lower: f64, upper: f64, t: f64) -> f64 {
    if t < 0.0 {
        lower
    } else if t > 1.0 {
        upper
    } else {
        lower + (upper - lower) * t
    }
}

/// Both Improved and Simplex consume three offsets followed by the same
/// 256-entry shuffle. Mirror each finalized entry for wraparound lookup.
fn noise_seed(rng: &mut WorldGenRng) -> ([f64; 3], [u8; 512]) {
    let offsets = std::array::from_fn(|_| rng.next_f64() * 256.0);
    let mut permutations = [0; 512];
    for (i, slot) in permutations[..256].iter_mut().enumerate() {
        *slot = i as u8;
    }
    for i in 0..256 {
        let swap_idx = rng.next_int(256 - i as i32) as usize + i;
        permutations.swap(i, swap_idx);
        permutations[i + 256] = permutations[i];
    }
    (offsets, permutations)
}

/// Each set bit selects a Y sample in one horizontal column. A blend at
/// either endpoint still requests both limit banks, matching the original
/// inclusive comparisons. Always sample lower before upper.
pub(super) fn sample_density_limits<const COLUMNS: usize>(
    main: &[f64],
    active: &[u64; COLUMNS],
    [x, z]: [i32; 2],
    [width, height]: [usize; 2],
    [scale_xz, scale_y]: [f64; 2],
    (lower_noise, lower): (&NoiseGeneratorOctaves, &mut [f64]),
    (upper_noise, upper): (&NoiseGeneratorOctaves, &mut [f64]),
) {
    debug_assert_eq!(width * width, COLUMNS);
    let mut lower_masks = [0u64; COLUMNS];
    let mut upper_masks = [0u64; COLUMNS];
    for (column, &mask) in active.iter().enumerate() {
        let mut remaining = mask;
        while remaining != 0 {
            let y = remaining.trailing_zeros() as usize;
            remaining &= remaining - 1;
            let blend = (main[column * height + y] / 10.0 + 1.0) / 2.0;
            if blend <= 1.0 {
                lower_masks[column] |= 1u64 << y;
            }
            if blend >= 0.0 {
                upper_masks[column] |= 1u64 << y;
            }
        }
    }
    lower_noise.generate_noise_octaves_into_masked(
        lower, x, 0, z, width, height, width, scale_xz, scale_y, scale_xz, &lower_masks,
    );
    upper_noise.generate_noise_octaves_into_masked(
        upper, x, 0, z, width, height, width, scale_xz, scale_y, scale_xz, &upper_masks,
    );
}
