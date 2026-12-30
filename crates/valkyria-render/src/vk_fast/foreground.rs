//! Secondary draw reuse for frames with the sky, hand and HUD.
//! The frame arena still receives fresh pose, light and UI data every time.

use ash::vk;
use super::{VkHotFrame, VkUiDrawCmd};

type Mesh = ((vk::Buffer, u64), (vk::Buffer, u64));

/// Only state baked into the commands. Uniform values and vertex contents
/// are updated after the slot fence and need no re-record at stable offsets.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Bindings {
    pub sky: Option<Sky>,
    pub pass: vk::RenderPass,
    pub extent: vk::Extent2D,
    pub hand: Option<Mesh>,
    pub hand_indices: usize,
    pub camera_offset: Option<u32>,
    pub light_offset: u32,
    pub hand_texture: vk::DescriptorSet,
    pub lightmap: vk::DescriptorSet,
    pub translucent: bool,
    pub pre_hud: Option<Mesh>,
    pub hud: (vk::Buffer, vk::Buffer),
    pub overlay: Mesh,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Sky {
    pub camera: u32,
    pub meshes: [(Option<Mesh>, usize); 7],
    pub textures: [vk::DescriptorSet; 4],
    pub stars: (Option<u32>, vk::Buffer, vk::Buffer, u32),
    pub clouds: (Option<u32>, Option<Mesh>, u32, bool, bool),
}

#[derive(Default)]
pub(super) struct Commands {
    bindings: Option<Bindings>,
    pre_hud: Vec<VkUiDrawCmd>,
    hud: Vec<VkUiDrawCmd>,
    overlay: Vec<VkUiDrawCmd>,
}

impl Commands {
    pub(super) fn invalidate(&mut self) {
        self.bindings = None;
    }

    pub(super) fn matches(&self, bindings: &Bindings, frame: &VkHotFrame<'_>) -> bool {
        self.bindings.as_ref() == Some(bindings)
            && self.pre_hud == frame.pre_hud_cmds
            && self.hud == frame.hud_static_cmds
            && self.overlay == frame.ui_cmds
    }

    pub(super) fn remember(&mut self, bindings: Bindings, frame: &VkHotFrame<'_>) {
        self.pre_hud.clear();
        self.pre_hud.extend_from_slice(frame.pre_hud_cmds);
        self.hud.clear();
        self.hud.extend_from_slice(frame.hud_static_cmds);
        self.overlay.clear();
        self.overlay.extend_from_slice(frame.ui_cmds);
        self.bindings = Some(bindings);
    }
}

// The driver can take longer to present even when command encoding is cheaper.
// Compare adjacent blocks of real gameplay in both orders. Do not retain the
// optimization on a device with slower or inconsistent frame completions.
#[derive(Default)]
pub(super) struct Policy {
    scene: Option<(vk::Extent2D, bool, bool)>,
    block: usize,
    frames: u32,
    hits: u32,
    costs: [u64; 8],
    decision: Option<bool>,
}

impl Policy {
    const ORDER: [bool; 8] = [false, true, true, false, true, false, false, true];
    const WARMUP: u32 = 8;
    const SAMPLES: u32 = 256;

    pub(super) fn select(&mut self, extent: vk::Extent2D, sky: bool, hand: bool) -> bool {
        let scene = Some((extent, sky, hand));
        if self.scene != scene {
            *self = Self { scene, ..Default::default() };
        }
        self.decision.unwrap_or_else(|| Self::ORDER[self.block])
    }

    pub(super) fn sampling(&self) -> bool {
        self.decision.is_none()
    }

    pub(super) fn observe(&mut self, ns: u64, reused: bool) {
        self.frames += 1;
        if self.frames <= Self::WARMUP {
            return;
        }
        self.costs[self.block] += ns;
        self.hits += u32::from(reused);
        if self.frames != Self::WARMUP + Self::SAMPLES {
            return;
        }
        self.frames = 0;
        self.block += 1;
        if self.block == Self::ORDER.len() {
            let mut wins = 0;
            for i in (0..Self::ORDER.len()).step_by(2) {
                let (cached, fresh) = if Self::ORDER[i] { (i, i + 1) } else { (i + 1, i) };
                if self.costs[cached] * 100 < self.costs[fresh] * 99 {
                    wins += 1;
                }
            }
            // Require a repeatable gain and at least half the eligible draws reused.
            self.decision = Some(wins >= 3 && self.hits >= Self::SAMPLES * 2);
        }
    }

    pub(super) fn label(&self) -> &'static str {
        match (self.scene, self.decision) {
            (None, _) => "idle",
            (_, None) => "sampling",
            (_, Some(true)) => "reuse",
            (_, Some(false)) => "fresh",
        }
    }
}

#[test]
fn foreground_policy_requires_repeatable_gains_and_restarts_after_resize() {
    let size = vk::Extent2D { width: 1280, height: 720 };
    for (cost, hit, want) in [(90, true, true), (99, true, false), (125, true, false), (80, false, false)] {
        let mut policy = Policy::default();
        for (i, enabled) in Policy::ORDER.into_iter().enumerate() {
            for j in 0..Policy::WARMUP + Policy::SAMPLES {
                assert_eq!(policy.select(size, false, true), enabled);
                let elapsed = if j < Policy::WARMUP { 2000 } else if enabled { cost } else { 100 };
                policy.observe(elapsed, enabled && hit);
            }
            assert_eq!(policy.block, i + 1);
        }
        assert_eq!(policy.select(size, false, true), want);
        assert!(!policy.sampling());
        assert!(!policy.select(vk::Extent2D { width: 619, height: 446 }, false, true));
        assert!(policy.sampling());
        assert_eq!(policy.block, 0);
    }
}
