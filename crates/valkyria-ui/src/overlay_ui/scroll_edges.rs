//! Opacity at the exposed ends of a scroll viewport. The window material,
//! fixed controls and scrollbar stay outside the mask.
use super::canvas::Canvas;
use crate::quad::{UiDrawList, UiVertex};
use crate::screens::{ScreenBatch, ScreenDrawBatches, ScreenTexture};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Edges {
    top: f32,
    bottom: f32,
    depth: f32,
    top_depth: f32,
    before: f32,
    after: f32,
}

/// Exactly the runs covered by a scroll fade. A retained page can compare
/// the small, unexpanded input before producing 25 copies of each edge quad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct BlurPass {
    edges: Edges,
    start: (usize, usize),
    end: (usize, usize),
}

impl BlurPass {
    pub(super) fn shift(mut self, removed: usize, added: usize) -> Self {
        self.start.0 = self.start.0 - removed + added;
        self.end.0 = self.end.0 - removed + added;
        self
    }

    fn range(self, i: usize, len: usize) -> Option<(usize, usize)> {
        (self.start.0..=self.end.0).contains(&i).then_some((
            if i == self.start.0 { self.start.1 } else { 0 },
            if i == self.end.0 { self.end.1 } else { len },
        ))
    }

    pub(super) fn same_range(self, i: usize, other: Self, j: usize, len: usize) -> bool {
        self.edges == other.edges && self.range(i, len) == other.range(j, len)
    }

    pub(super) fn expand_batch(
        self, i: usize, batch: &mut crate::screens::ScreenBatch, scratch: &mut Vec<UiVertex>,
    ) {
        let Some((begin, end)) = self.range(i, batch.vertices.len()) else { return };
        // Test the immutable slice before requesting editable storage.
        let start = self.edges.bottom - self.edges.depth;
        if batch.vertices[begin..end].iter().any(|v| v.pos[1] > start) {
            self.edges.blur_bottom(batch, begin, end, scratch);
        }
    }

    /// Compare compact inputs before expanding each edge quad into 25 samples.
    /// The pass and both sets of runs must use the same local origin.
    pub(super) fn expand_reusing(
        self,
        batches: &mut [(ScreenTexture, ScreenBatch)],
        previous: Option<(Self, &ScreenDrawBatches, &ScreenDrawBatches)>,
    ) -> (ScreenDrawBatches, bool) {
        let count = batches.len();
        let mut unchanged = previous.is_some_and(|(_, raw, _)| raw.batches.len() == count);
        let mut raw = ScreenDrawBatches::new();
        raw.batches.reserve(count);
        let mut scratch = Vec::new();
        for (i, (texture, batch)) in batches.iter_mut().enumerate() {
            let matched = previous.and_then(|(prior, inputs, outputs)| {
                let matches = |k: usize| {
                    let input = inputs.batches.get(k)?;
                    (input.0 == *texture
                        && prior.same_range(k, self, i, batch.vertices.len())
                        && input.1.same_geometry(batch))
                        .then(|| (k, input.clone(), outputs.batches[k].1.clone()))
                };
                // A changing button can shift every later run together.
                matches(i).or_else(|| {
                    let k = inputs.batches.len().checked_sub(count - i)?;
                    if k == i { None } else { matches(k) }
                })
            });
            if let Some((k, input, result)) = matched {
                unchanged &= i == k;
                // Keep the existing immutable input instead of allocating a
                // new identity for equivalent geometry on every pointer move.
                raw.batches.push(input);
                *batch = result;
            } else {
                unchanged = false;
                batch.freeze();
                raw.batches.push((*texture, batch.clone()));
                self.expand_batch(i, batch, &mut scratch);
                batch.freeze();
            }
        }
        (raw, unchanged)
    }

    pub(super) fn expand(self, frame: &mut ScreenDrawBatches) {
        let mut scratch = Vec::new();
        for (i, (_, list)) in frame.batches[self.start.0..=self.end.0].iter_mut().enumerate() {
            self.expand_batch(i + self.start.0, list, &mut scratch);
        }
    }
}

/// A filtered still is also the immutable page snapshot. Remember the
/// input identity and the precise viewport that produced it.
#[derive(Clone, Debug, Default)]
pub(super) struct FadeCache {
    edges: Option<Edges>,
    runs: Vec<(u64, usize, crate::screens::ScreenBatch)>,
}

impl FadeCache {
    pub(super) fn clear(&mut self) {
        self.runs.clear();
    }
}

impl Canvas<'_> {
    pub(super) fn scroll_edges(
        &mut self,
        mark: (usize, usize),
        bounds: [f32; 2],
        offset: f32,
        overflow: f32,
        depth: f32,
    ) {
        if let Some(blur) = self.fade_scroll_edges(mark, bounds, offset, overflow, [depth; 2], None) {
            blur.expand(&mut self.batches);
        }
    }
    pub(super) fn fade_scroll_edges(
        &mut self,
        mark: (usize, usize),
        [top, bottom]: [f32; 2],
        offset: f32,
        overflow: f32,
        [top_depth, depth]: [f32; 2],
        cache: Option<&mut FadeCache>,
    ) -> Option<BlurPass> {
        if !self.modern_menu || overflow <= 0.5 || bottom <= top || self.batches.batches.is_empty() {
            return None;
        }
        let depth = depth.min((bottom - top) * 0.25);
        if depth < 1. {
            return None;
        }
        let offset = offset.clamp(0., overflow);
        let top_depth = top_depth.clamp(1., depth);
        let edges = Edges {
            top_depth,
            top,
            bottom,
            depth,
            before: (offset / top_depth).min(1.),
            after: ((overflow - offset) / depth).min(1.),
        };
        let mut scratch = Vec::new();
        let (start, mut skip) = mark;
        let mut local = FadeCache::default();
        let cache = cache.unwrap_or(&mut local);
        if cache.edges != Some(edges) {
            cache.clear();
            cache.edges = Some(edges);
        }
        let mut used = 0;
        for (_, list) in &mut self.batches.batches[start..] {
            let frozen = list.frozen();
            if let Some((id, _)) = frozen
                && let Some((stored, before, result)) = cache.runs.get(used)
                && *stored == id && *before == skip
            {
                *list = result.clone();
                used += 1;
                skip = 0;
                continue;
            }
            let untouched = frozen.is_some() && list.vertices[skip..].iter().all(|v| {
                (edges.before == 0. || v.pos[1] >= edges.top + edges.top_depth)
                    && (edges.after == 0. || v.pos[1] <= edges.bottom - edges.depth)
            });
            if !untouched {
                edges.apply(list, skip, &mut scratch);
            }
            if let Some((id, _)) = frozen {
                list.freeze();
                let next = (id, skip, list.clone());
                if let Some(old) = cache.runs.get_mut(used) {
                    *old = next;
                } else {
                    cache.runs.push(next);
                }
                used += 1;
            }
            skip = 0;
        }
        cache.runs.truncate(used);
        (edges.after > 0.).then(|| BlurPass { edges, start: mark, end: self.vertex_mark() })
    }
}

impl Edges {
    fn opacity(&self, y: f32) -> f32 {
        let (distance, hidden, depth) = if y < self.top + self.top_depth {
            (y - self.top, self.before, self.top_depth)
        } else {
            (self.bottom - y, self.after, self.depth)
        };
        let t = (1. - distance / depth).clamp(0., 1.);
        1. - hidden * t * t * (3. - 2. * t)
    }

    // Sample only the scrolling geometry. This keeps fixed controls, the
    // backdrop and the scrollbar out of the filter on both GPU backends.
    fn blur_bottom(&self, list: &mut UiDrawList, skip: usize, end: usize, scratch: &mut Vec<UiVertex>) {
        let start = self.bottom - self.depth;
        let old = list.vertices.len();
        let Some(first) = list.vertices[skip..end]
            .chunks_exact(4)
            .position(|q| q.iter().any(|v| v.pos[1] > start))
        else {
            return;
        };
        let first = skip + first * 4;
        // Keep only the unexpanded tail in scratch. A row of controls can
        // otherwise copy megabytes of generated samples twice per frame.
        scratch.clear();
        scratch.extend_from_slice(&list.vertices[first..]);
        list.vertices.truncate(first);
        let spread = (self.depth * 0.105).min(6.);
        let radius = |v: &UiVertex| ((v.pos[1] - start) / self.depth).clamp(0., 1.) * self.after * spread;
        let quads = scratch[..end-first].as_chunks::<4>().0;
        let copies = quads.iter().filter(|q| q.iter().any(|v| radius(v) >= 0.1)).count();
        list.vertices.reserve_exact(scratch.len() + copies * 4 * 24);
        list.indices.reserve_exact(copies * 6 * 24);
        // Separable five-tap binomial kernel. Resolve its weights for
        // source-over blending so opaque surfaces retain their opacity.
        const W: [f32; 5] = [1., 4., 6., 4., 1.];
        for q in quads {
            let radii = [radius(&q[0]), radius(&q[1]), radius(&q[2]), radius(&q[3])];
            if radii.iter().all(|r| *r < 0.1) {
                list.vertices.extend_from_slice(q);
                continue;
            }
            let alpha = std::array::from_fn::<_, 4, _>(|i| q[i].color[3].clamp(0., 1.));
            let mut remaining = 1.;
            for (j, wy) in W.iter().enumerate() {
                for (i, wx) in W.iter().enumerate() {
                    let weight = wx * wy / 256.;
                    remaining -= weight;
                    let quad = std::array::from_fn::<_, 4, _>(|k| {
                        let mut v = q[k];
                        v.pos[0] += (i as f32 - 2.) * radii[k];
                        v.pos[1] += (j as f32 - 2.) * radii[k];
                        let a = alpha[k];
                        v.color[3] = a * weight / (1. - a * remaining);
                        v
                    });
                    list.vertices.extend_from_slice(&quad);
                }
            }
        }
        // Controls appended after the mask (e.g. the scrollbar) stay sharp.
        // The entire list uses the same sequential 0,1,2,0,2,3 index pattern.
        list.vertices.extend_from_slice(&scratch[end-first..]);
        for b in (old as u32..list.vertices.len() as u32).step_by(4) {
            list.indices
                .extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
        }
    }

    fn apply(&self, list: &mut UiDrawList, skip: usize, scratch: &mut Vec<UiVertex>) {
        // A group background can span the whole viewport. Multiplying only its
        // four corners would also dim the center. Cut tall quads at fade stops,
        // preserving UVs (including distance fields), gradients and draw order.
        let d = self.depth;
        let stops = [
            self.top + self.top_depth * 0.33,
            self.top + self.top_depth * 0.67,
            self.top + self.top_depth,
            self.bottom - d,
            self.bottom - d * 0.67,
            self.bottom - d * 0.33,
        ];
        let mut first_cut = list.vertices.len();
        scratch.clear();
        for (i, q) in list.vertices[skip..].chunks_exact_mut(4).enumerate() {
            let y0 = q[0].pos[1];
            let y1 = q[2].pos[1];
            let horizontal = q[1].pos[1] == y0 && q[3].pos[1] == y1 && y1 >= y0;
            if horizontal
                && (self.before == 0. || y0 >= self.top + self.top_depth)
                && (self.after == 0. || y1 <= self.bottom - d)
            {
                if !scratch.is_empty() {
                    scratch.extend_from_slice(q);
                }
                continue;
            }
            let mut left = q[0];
            let mut right = q[1];
            let mut emit = |mut band: [UiVertex; 4]| {
                for v in &mut band {
                    v.color[3] *= self.opacity(v.pos[1]);
                }
                scratch.extend_from_slice(&band);
            };
            if horizontal && y1 - y0 > self.top_depth * 0.45 {
                for (n, y) in stops.into_iter().enumerate() {
                    if (if n < 3 { self.before } else { self.after }) == 0. || y <= y0 || y >= y1 {
                        continue;
                    }
                    first_cut = first_cut.min(skip + i * 4);
                    let t = (y - y0) / (y1 - y0);
                    let l = interpolate(q[0], q[3], t, y);
                    let r = interpolate(q[1], q[2], t, y);
                    emit([left, right, r, l]);
                    left = l;
                    right = r;
                }
            }
            if first_cut <= skip + i * 4 {
                emit([left, right, q[2], q[3]]);
            } else {
                for v in q {
                    v.color[3] *= self.opacity(v.pos[1]);
                }
            }
        }
        if scratch.is_empty() {
            return;
        }
        let old_len = list.vertices.len();
        list.vertices.truncate(first_cut);
        list.vertices.extend_from_slice(scratch);
        for base in (old_len as u32..list.vertices.len() as u32).step_by(4) {
            list.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
}

fn interpolate(a: UiVertex, b: UiVertex, t: f32, y: f32) -> UiVertex {
    let mix = |x: f32, z: f32| x + (z - x) * t;
    UiVertex {
        pos: [mix(a.pos[0], b.pos[0]), y],
        uv: std::array::from_fn(|i| mix(a.uv[i], b.uv[i])),
        color: std::array::from_fn(|i| mix(a.color[i], b.color[i])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay_state::OverlayRuntime;

    #[test]
    fn grid_reuses_blur_and_keeps_fixed_controls_outside_the_snapshot() {
        use crate::screens::ScreenTexture;
        use super::super::regroup::{Pages, Slide};

        let mut pages = Pages::default();
        let mut previous = None;
        for (frame, (offset, opacity)) in [(0., 1.), (0., 1.), (2., 1.), (2., 0.4)].into_iter().enumerate() {
            let mut canvas = Canvas::overlay(None, &OverlayRuntime::default().store.prefs);
            canvas.modern_menu = true;
            // A header outside the page gives the pass a nonzero run origin.
            canvas.batches.batch_mut(ScreenTexture::Solid).push_rect(0., 0., 80., 8., [1.; 4]);
            let start = canvas.batches.batches.len();
            canvas.batches.batch_mut(ScreenTexture::FontAscii).push_rect(0., 15., 8., 8., [1.; 4]);
            let mark = canvas.vertex_mark();
            canvas.batches.batch_mut(ScreenTexture::FontAscii)
                .push_rect(4., 107., 70., 8., [1., 1., 1., opacity]);
            canvas.batches.batch_mut(ScreenTexture::Solid).push_rect(2., 105., 4., 8., [1.; 4]);
            let pass = canvas.fade_scroll_edges(mark, [12., 120.], offset, 12., [24.; 2], None).unwrap();
            let mut original = canvas.batches.clone();
            pass.expand(&mut original);
            pages.filter_grid(Some(pass), &mut canvas.batches, start);
            assert!(!canvas.batches.batches.last().unwrap().1.is_frozen());
            for batches in [&mut original, &mut canvas.batches] {
                batches.batch_mut(ScreenTexture::Solid).push_rect(78., 108., 2., 10., [1.; 4]);
            }
            pages.paint(&mut canvas.batches, start, &mut [], Slide::default(), None);
            let current = canvas.batches.batches[start].1.frozen().unwrap();
            assert_eq!(previous == Some(current), frame == 1);
            previous = Some(current);
            assert_eq!(original.batches.len(), canvas.batches.batches.len());
            for ((ta, a), (tb, b)) in original.batches.iter().zip(&canvas.batches.batches) {
                assert_eq!(ta, tb);
                assert!(a.same_geometry(b), "frame {frame}");
            }
            // The opening animation edits only the displayed copy.
            canvas.modulate_since((0, 0), |_| 0.3);
        }
    }

    #[test]
    fn edges_follow_actual_overflow_and_leave_fixed_controls_alone() {
        let rt = OverlayRuntime::default();
        for (offset, overflow, first, last) in [
            (0., 0., 1., 1.),
            (0., 100., 1., 0.),
            (100., 100., 0., 1.),
            (50., 100., 0., 0.),
            (10., 100., 0.5, 0.),
            (0., 10., 1., 0.5),
        ] {
            let mut canvas = Canvas::overlay(None, &rt.store.prefs);
            canvas.modern_menu = true;
            canvas.push_solid(|d| d.push_rect(90., 0., 10., 120., [1.; 4]));
            let mark = canvas.vertex_mark();
            canvas.push_solid(|d| d.push_rect(0., 0., 70., 120., [1.; 4]));
            canvas.scroll_edges(mark, [0., 120.], offset, overflow, 20.);
            let list = &canvas.batches.batches[0].1;
            assert!(list.vertices[..4].iter().all(|v| v.color[3] == 1.));
            assert_eq!(list.vertices[4].color[3], first);
            let transmission = list
                .vertices
                .chunks_exact(4)
                .rev()
                .take(if overflow > offset { 25 } else { 1 })
                .fold(1., |t, q| t * (1. - q[3].color[3]));
            assert!((1. - transmission - last).abs() < 1e-5);
            if overflow == 0. {
                assert_eq!(list.quad_count(), 2);
            }
        }
    }

    #[test]
    fn short_header_fade_preserves_switches_and_bottom_blur() {
        let edges = Edges {
            top: 0.,
            bottom: 200.,
            depth: 36.,
            top_depth: 10.,
            before: 1.,
            after: 1.,
        };
        assert_eq!(edges.opacity(0.), 0.);
        assert_eq!(edges.opacity(10.), 1.);
        assert_eq!(edges.opacity(182.), 0.5);
        assert_eq!(edges.opacity(200.), 0.);
    }

    #[test]
    fn tall_groups_keep_an_opaque_center_and_continuous_texture() {
        let mut list = UiDrawList::new();
        list.push_textured_rect(0., 0., 20., 120., [0., 0., 1., 1.], [1.; 4]);
        list.push_rect(40., 44., 5., 4., [0.4; 4]);
        let mask = Edges {
            top: 0.,
            bottom: 120.,
            depth: 30.,
            top_depth: 30.,
            before: 1.,
            after: 1.,
        };
        mask.apply(&mut list, 0, &mut Vec::new());
        assert_eq!(list.vertices.len(), list.quad_count() * 4);
        assert!(
            list.indices
                .iter()
                .all(|&n| (n as usize) < list.vertices.len())
        );
        let mut middle = false;
        for q in list.vertices.chunks_exact(4).take(list.quad_count() - 1) {
            for v in q {
                assert!((v.uv[1] - v.pos[1] / 120.).abs() < 1e-5);
            }
            if q[0].pos[1] == 30. && q[2].pos[1] == 90. {
                middle = true;
                assert!(q.iter().all(|v| v.color[3] == 1.));
            }
        }
        assert!(middle);
        assert_eq!(list.vertices.last().unwrap().color, [0.4; 4]);
    }
}
