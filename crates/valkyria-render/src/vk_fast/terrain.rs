//! The indirect count buffer has one entry per slab draw. Culling and
//! recording must walk those entries in exactly the same order.
use super::VkHotFrame;
use crate::{DrawIndexedIndirectArgs, hiz::MAX_HIZ_COMPACT_RANGES};

type SlabDraws<'a> = &'a [(usize, u64, u32)];

#[derive(Clone, Copy)]
pub(super) enum Layer {
    Solid,
    Cutout,
}

pub(super) const OPAQUE: [Layer; 2] = [Layer::Solid, Layer::Cutout];

impl Layer {
    /// Greedy near, greedy far and standard geometry, in draw order.
    pub(super) fn slabs<'a>(self, frame: &VkHotFrame<'a>) -> [SlabDraws<'a>; 3] {
        match self {
            Self::Solid => [
                frame.greedy_solid_slab_draws,
                frame.greedy_solid_far_slab_draws,
                frame.solid_slab_draws,
            ],
            Self::Cutout => [
                frame.greedy_cutout_slab_draws,
                frame.greedy_cutout_far_slab_draws,
                frame.cutout_slab_draws,
            ],
        }
    }
}

pub(super) fn compact_groups<'a>(
    frame: &VkHotFrame<'a>,
    shader_active: bool,
) -> impl Iterator<Item = SlabDraws<'a>> {
    // The shader pack path submits only the two standard geometry batches.
    OPAQUE.into_iter().flat_map(move |layer| {
        layer
            .slabs(frame)
            .into_iter()
            .skip(if shader_active { 2 } else { 0 })
    })
}

#[derive(Default)]
pub(super) struct CompactPlan {
    pub(super) ranges: [[u32; 4]; MAX_HIZ_COMPACT_RANGES],
    pub(super) len: u32,
    pub(super) commands: u32,
}

impl CompactPlan {
    pub(super) fn build<'a>(groups: impl Iterator<Item = SlabDraws<'a>>, limit: u32) -> Self {
        let mut plan = Self::default();
        for &(_, offset, count) in groups.flatten() {
            // If one batch exceeds a device limit the whole frame uses in-place culling.
            if plan.len as usize == MAX_HIZ_COMPACT_RANGES || count > limit {
                return Self::default();
            }
            let start = (offset / size_of::<DrawIndexedIndirectArgs>() as u64) as u32;
            plan.ranges[plan.len as usize] = [start, count, 0, 0];
            plan.len += 1;
            plan.commands = plan.commands.max(start + count);
        }
        plan
    }
}

#[test]
fn compact_ranges_preserve_offsets_and_fall_back_as_a_unit() {
    let stride = size_of::<DrawIndexedIndirectArgs>() as u64;
    let near = [(3, stride * 5, 2)];
    let regular = [(7, 0, 3), (2, stride * 3, 1)];
    let groups = [&near[..], &[], &regular[..]];
    let plan = CompactPlan::build(groups.into_iter(), 3);
    assert_eq!(plan.commands, 7);
    assert_eq!(plan.len, 3);
    assert_eq!(
        &plan.ranges[..3],
        &[[5, 2, 0, 0], [0, 3, 0, 0], [3, 1, 0, 0]]
    );
    assert_eq!(CompactPlan::build(groups.into_iter(), 2).len, 0);
    let at_limit = [&near[..]; MAX_HIZ_COMPACT_RANGES];
    assert_eq!(
        CompactPlan::build(at_limit.into_iter(), 2).len as usize,
        at_limit.len()
    );
    let over = at_limit.into_iter().chain([&regular[..]]);
    assert_eq!(CompactPlan::build(over, 3).commands, 0);
}
