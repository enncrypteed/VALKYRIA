//! Reticle shape, user-drawn pixels and encoded PNG payloads.

use super::super::decode_base64url;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrosshairStyle {
    #[default]
    Plus,
    Dot,
    Circle,
    Pixels,
    Png,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReticleOptions {
    #[serde(rename = "crosshair_style")]
    pub style: CrosshairStyle,
    #[serde(rename = "crosshair_size")]
    pub size: u8,
    #[serde(rename = "crosshair_gap")]
    pub gap: u8,
    #[serde(rename = "crosshair_color")]
    pub color: [u8; 3],
    #[serde(skip_serializing_if = "String::is_empty")]
    pub png: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cutout: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pixels: Vec<u16>,
}

impl Default for ReticleOptions {
    fn default() -> Self {
        Self {
            style: CrosshairStyle::Plus,
            size: 14,
            gap: 0,
            color: [255; 3],
            png: String::new(),
            cutout: false,
            pixels: Vec::new(),
        }
    }
}

impl ReticleOptions {
    /// Each row in the pixel editor is a 15-bit mask.
    pub const GRID_SIZE: usize = 15;
    pub const MIN_SIZE: u8 = 4;
    pub const MAX_SIZE: u8 = 64;
    pub const MAX_GAP: u8 = 8;

    /// Presets store raw 32x32 RGBA bytes as unpadded URL-safe base64.
    pub const RGBA_BYTES: usize = 32 * 32 * 4;
    pub const ENCODED_LEN: usize = (Self::RGBA_BYTES * 8).div_ceil(6);

    pub fn sanitize(&mut self) {
        self.size = self.size.clamp(Self::MIN_SIZE, Self::MAX_SIZE);
        self.gap = self.gap.min(Self::MAX_GAP);
        self.pixels.truncate(Self::GRID_SIZE);
        if self.png.len() != Self::ENCODED_LEN
            || !decode_base64url(&self.png).is_ok_and(|v| v.len() == Self::RGBA_BYTES)
        {
            self.png.clear();
            self.cutout = false;
            if self.style == CrosshairStyle::Png {
                self.style = CrosshairStyle::Plus;
            }
        }
    }
}

impl ReticleOptions {
    /// Recover the image without ever rewriting the stored, full-color source.
    pub fn image_rgba(&self) -> Option<Vec<u8>> {
        if self.png.len() != Self::ENCODED_LEN {
            return None;
        }
        let mut pixels = decode_base64url(&self.png).ok()?;
        if pixels.len() != Self::RGBA_BYTES {
            return None;
        }
        if !self.cutout {
            return Some(pixels);
        }
        // Infer a matte from the corners of the visible bounds. Only remove
        // connected pixels, preserving internal detail and transparent padding.
        let (mut l, mut r, mut t, mut b) = (32, 0, 32, 0);
        for (i, p) in pixels.chunks_exact(4).enumerate() {
            if p[3] < 32 {
                continue;
            }
            l = l.min(i % 32);
            r = r.max(i % 32);
            t = t.min(i / 32);
            b = b.max(i / 32);
        }
        if l >= r || t >= b {
            return Some(pixels);
        }
        let seeds = [t * 32 + l, t * 32 + r, b * 32 + l, b * 32 + r];
        let first = seeds.iter().copied().find(|&i| pixels[4 * i + 3] >= 128)?;
        let key = [
            pixels[4 * first],
            pixels[4 * first + 1],
            pixels[4 * first + 2],
        ];
        let mut todo = seeds.to_vec();
        while let Some(i) = todo.pop() {
            let p = &mut pixels[4 * i..4 * i + 4];
            if p[3] == 0 || (0..3).any(|j| p[j].abs_diff(key[j]) > 36) {
                continue;
            }
            p[3] = 0;
            if i % 32 > l {
                todo.push(i - 1);
            }
            if i % 32 < r {
                todo.push(i + 1);
            }
            if i / 32 > t {
                todo.push(i - 32);
            }
            if i / 32 < b {
                todo.push(i + 32);
            }
        }
        pixels.chunks_exact(4).any(|p| p[3] > 0).then_some(pixels)
    }

    pub(crate) fn trace_pixels(&mut self) -> bool {
        let Some(pixels) = self.image_rgba() else {
            return false;
        };
        let n = Self::GRID_SIZE;
        let mut rows = vec![0u16; n];
        for (i, p) in pixels.chunks_exact(4).enumerate() {
            if p[3] < 48 {
                continue;
            }
            let x = (i % 32 * 2 + 1) * n / 64;
            let y = (i / 32 * 2 + 1) * n / 64;
            rows[y] |= 1 << x;
        }
        if rows.iter().all(|&r| r == 0) {
            return false;
        }
        self.pixels = rows;
        self.style = CrosshairStyle::Pixels;
        true
    }
}

#[cfg(test)]
mod import_tests {
    use super::*;
    use crate::overlay_state::encode_base64url;
    #[test]
    fn cutout_preserves_enclosed_regions_and_trace_keeps_source() {
        let mut bytes=vec![255;4096];
        for y in 7..25 {
            for x in 7..25 {
                if x==7 || x==24 || y==7 || y==24 {
                    bytes[(y*32+x)*4..(y*32+x)*4+3].fill(0);
                }
            }
        }
        let source=encode_base64url(&bytes);
        let mut r=ReticleOptions{style:CrosshairStyle::Png,png:source.clone(),cutout:true,..Default::default()};
        let result=r.image_rgba().unwrap();
        assert_eq!(result[3],0);
        assert_eq!(result[(16*32+16)*4+3],255);
        assert!(r.trace_pixels());
        assert_eq!(r.style,CrosshairStyle::Pixels);
        assert_eq!(r.png,source);
        assert_eq!(r.pixels.len(),15);
        assert_eq!(r.pixels[0],0);
        assert_ne!(r.pixels[7]&(1<<7),0);
        r.cutout=false;
        assert_eq!(r.image_rgba().unwrap(),bytes);
    }

    #[test]
    fn a_solid_or_corrupt_import_cannot_clear_a_drawing() {
        let mut r=ReticleOptions{png:encode_base64url(&[255;4096]),cutout:true,pixels:vec![4],..Default::default()};
        assert!(!r.trace_pixels());
        assert_eq!(r.pixels,vec![4]);
        r.png="bad".into();
        assert!(r.image_rgba().is_none());
    }
}
