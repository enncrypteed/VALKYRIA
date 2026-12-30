//! On-disk SPIR-V cache keys and program pairs.
use super::{COMPILER_CACHE_VERSION, Path};

#[allow(clippy::too_many_arguments)]
pub(super) fn compute_program_cache_key(
    pack_hash: u64,
    options_hash: u64,
    stem: &str,
    vkind_tag: u8,
    draw_buffers: &[u8],
    frag_out_locs: &[u32],
    shadow_hw: bool,
    stage_custom_mask: u16,
    alpha_test: f32,
) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ COMPILER_CACHE_VERSION;
    let mix = |h: &mut u64, v: u64| {
        *h ^= v;
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    mix(&mut h, pack_hash);
    mix(&mut h, options_hash);
    // Mix vertex & UBO struct ABI sizes directly into the cache key so any future struct layout
    // change automatically invalidates stale `.spvbin` disk binaries.
    mix(&mut h, std::mem::size_of::<crate::GpuTerrainVertex>() as u64);
    mix(&mut h, std::mem::size_of::<crate::EntityVertex>() as u64);
    mix(&mut h, std::mem::size_of::<crate::ParticleVertex>() as u64);
    mix(&mut h, std::mem::size_of::<crate::LineVertex>() as u64);
    mix(&mut h, std::mem::size_of::<super::super::OptifineFrameUniforms>() as u64);
    mix(&mut h, u64::from(vkind_tag));
    mix(&mut h, u64::from(shadow_hw));
    mix(&mut h, u64::from(stage_custom_mask));
    mix(&mut h, u64::from(alpha_test.to_bits()));
    for &b in stem.as_bytes() {
        mix(&mut h, u64::from(b));
    }
    mix(&mut h, 0xff);
    for &d in draw_buffers {
        mix(&mut h, u64::from(d));
    }
    mix(&mut h, 0xfe);
    for &loc in frag_out_locs {
        mix(&mut h, u64::from(loc));
    }
    h
}

pub(super) fn try_load_cached_spv(cache_dir: &Path, key: u64) -> Option<(Vec<u32>, Vec<u32>)> {
    let p = cache_dir.join(format!("{key:016x}.spvbin"));
    let bytes = std::fs::read(&p).ok()?;
    if bytes.len() < 12 || &bytes[0..4] != b"HSPV" {
        return None;
    }
    let v_words = u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize;
    let f_words = u32::from_le_bytes(bytes[8..12].try_into().ok()?) as usize;
    if bytes.len() != 12 + (v_words + f_words) * 4 {
        return None;
    }
    let mut vs = Vec::with_capacity(v_words);
    let mut off = 12usize;
    for _ in 0..v_words {
        vs.push(u32::from_le_bytes(bytes[off..off + 4].try_into().ok()?));
        off += 4;
    }
    let mut fs = Vec::with_capacity(f_words);
    for _ in 0..f_words {
        fs.push(u32::from_le_bytes(bytes[off..off + 4].try_into().ok()?));
        off += 4;
    }
    Some((vs, fs))
}

pub(super) fn store_cached_spv(
    cache_dir: &Path,
    key: u64,
    vs: &[u32],
    fs: &[u32],
) -> std::io::Result<()> {
    std::fs::create_dir_all(cache_dir)?;
    let p = cache_dir.join(format!("{key:016x}.spvbin"));
    let mut buf = Vec::with_capacity(12 + (vs.len() + fs.len()) * 4);
    buf.extend_from_slice(b"HSPV");
    buf.extend_from_slice(&(vs.len() as u32).to_le_bytes());
    buf.extend_from_slice(&(fs.len() as u32).to_le_bytes());
    for &w in vs {
        buf.extend_from_slice(&w.to_le_bytes());
    }
    for &w in fs {
        buf.extend_from_slice(&w.to_le_bytes());
    }
    std::fs::write(&p, buf)
}
