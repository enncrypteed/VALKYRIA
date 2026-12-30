//! Rolling frame durations, independent of the FPS label refresh rate.
use std::{collections::VecDeque, time::Instant};

#[derive(Debug, Default)]
pub(crate) struct FrameStats {
    last: Option<Instant>,
    frames: VecDeque<f32>,
    scratch: Vec<f32>,
    span: f64,
    since_low: f64,
    since_avg: f64,
    values: [Option<u32>; 2],
}

impl FrameStats {
    pub(crate) fn sample(&mut self, mode: i16) -> [Option<u32>; 2] {
        if mode == 0 {
            if self.last.is_some() {
                *self = Self::default();
            }
            return [None; 2];
        }
        let now = Instant::now();
        if let Some(last) = self.last.replace(now) {
            self.add(now.duration_since(last).as_secs_f32(), mode);
        }
        self.values
    }
    fn add(&mut self, dt: f32, mode: i16) {
        if !dt.is_finite() || dt > 1. {
            *self = Self::default();
            return;
        }
        if dt <= 0. {
            return;
        }
        let dt64 = dt as f64;
        self.frames.push_back(dt);
        self.span += dt64;
        self.since_low += dt64;
        self.since_avg += dt64;
        while self.frames.len() > 262144 || self.span - self.frames[0] as f64 >= 10. {
            self.span -= self.frames.pop_front().unwrap() as f64;
        }
        if mode & 1 == 0 {
            self.values[0] = None;
        } else if self.span >= 0.999 && (self.values[0].is_none() || self.since_avg >= 0.25) {
            self.since_avg = 0.;
            let mut sum = 0.;
            let mut count = 0;
            for &d in self.frames.iter().rev() {
                sum += d as f64;
                count += 1;
                if sum >= 0.999999 {
                    break;
                }
            }
            self.values[0] = Some((count as f64 / sum).round() as u32);
        }
        if mode & 2 == 0 {
            self.values[1] = None;
        } else if self.span >= 0.999 && (self.values[1].is_none() || self.since_low >= 1.) {
            self.since_low = 0.;
            self.scratch.clear();
            self.scratch.extend(self.frames.iter().copied());
            let n = self.scratch.len().div_ceil(100);
            // Partition only once per second. No sort on the frame path.
            self.scratch
                .select_nth_unstable_by(n - 1, |a, b| b.total_cmp(a));
            let sum: f64 = self.scratch[..n].iter().map(|d| *d as f64).sum();
            self.values[1] = Some((n as f64 / sum).round() as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frame_durations_control_average_and_lows() {
        let mut stats = FrameStats::default();
        for _ in 0..99 {
            stats.add(0.01, 3);
        }
        assert_eq!(stats.values, [None; 2]);
        stats.add(0.1, 3);
        // Last second contains 90 ten-ms frames and one 100-ms hitch.
        // The slowest frame is 10 FPS in the longer lows window.
        assert_eq!(stats.values, [Some(91), Some(10)]);
        for _ in 0..1200 {
            stats.add(0.01, 3);
        }
        assert_eq!(stats.values, [Some(100), Some(100)]);
        stats.add(0.01, 1);
        assert_eq!(stats.values[1], None);
        stats.add(2., 3);
        assert!(stats.frames.is_empty());
        assert_eq!(stats.values, [None; 2]);
    }
}
