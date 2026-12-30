//! Undo records are complete gestures, independent of HUD layout history.
use crate::overlay_state::config::ReticleOptions;
use std::collections::VecDeque;

const N: usize = ReticleOptions::GRID_SIZE;

#[derive(Clone, Debug, Default)]
pub(super) struct PixelTools {
    pub mirror: [bool; 2],
    undo: VecDeque<Vec<u16>>,
    redo: Vec<Vec<u16>>,
    profile: String,
    current: Vec<u16>,
    brush: Option<(usize, usize, bool)>,
}

impl PixelTools {
    pub fn sync(&mut self, profile: &str, pixels: &[u16]) {
        if profile != self.profile || self.current != pixels {
            *self = Self {
                profile: profile.to_owned(),
                current: pixels.to_vec(),
                ..Default::default()
            };
        }
    }

    pub fn release(&mut self) {
        self.brush = None;
    }

    fn checkpoint(&mut self, pixels: &[u16]) {
        if self.undo.len() == 128 {
            self.undo.pop_front();
        }
        self.undo.push_back(pixels.to_vec());
        self.redo.clear();
    }

    pub fn clear(&mut self, pixels: &mut Vec<u16>) {
        self.release();
        if pixels.iter().any(|&v| v != 0) {
            self.checkpoint(pixels);
            pixels.clear();
            self.current.clear();
        }
    }

    pub fn step(&mut self, pixels: &mut Vec<u16>, forward: bool) -> bool {
        self.release();
        let Some(next) = (if forward {
            self.redo.pop()
        } else {
            self.undo.pop_back()
        }) else {
            return false;
        };
        let old = std::mem::replace(pixels, next);
        if forward {
            self.undo.push_back(old);
        } else {
            self.redo.push(old);
        }
        self.current.clone_from(pixels);
        true
    }

    pub fn start(&mut self, pixels: &mut Vec<u16>, x: usize, y: usize) {
        if x >= N || y >= N {
            return;
        }
        self.checkpoint(pixels);
        pixels.resize(N, 0);
        self.brush = Some((x, y, pixels[y] & (1 << x) == 0));
        self.paint(pixels, x, y);
    }

    pub fn paint(&mut self, pixels: &mut Vec<u16>, x: usize, y: usize) -> bool {
        let Some((sx, sy, on)) = self.brush else {
            return false;
        };
        if x >= N || y >= N || pixels.len() != N {
            return false;
        }
        // Interpolate across events so fast cursor movement leaves no gaps.
        let steps = x.abs_diff(sx).max(y.abs_diff(sy)).max(1);
        for i in 0..=steps {
            let at = |a: usize, b: usize| (a * (steps - i) + b * i + steps / 2) / steps;
            let col = at(sx, x);
            let row = at(sy, y);
            let mut mask = 1u16 << col;
            if self.mirror[0] {
                mask |= 1 << (N - 1 - col);
            }
            for &r in [row, N - 1 - row].iter().take(1 + self.mirror[1] as usize) {
                if on {
                    pixels[r] |= mask;
                } else {
                    pixels[r] &= !mask;
                }
            }
        }
        self.brush = Some((x, y, on));
        if self.current == *pixels {
            return false;
        }
        self.current.clone_from(pixels);
        true
    }
}
