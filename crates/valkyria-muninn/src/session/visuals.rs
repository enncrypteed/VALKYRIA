//! Client-side visual options. Never change attack, item use or movement state.
use valkyria_nbt::ItemStack;
use valkyria_physics::projectiles_and_items::{
    ItemUseAction, is_drinkable_potion, is_food_item, is_sword,
};
use valkyria_render::{FrameExtras, LineVertex, glint_and_fb_capture::GlintStyle};
use valkyria_ui::overlay_state::{ModConfig, ModId, OverlayProfile, config::SelectionStyle};

#[derive(Default)]
pub(super) struct Visuals {
    pub damage: Option<[f32; 4]>,
    pub glint: Option<GlintStyle>,
    highlight: Option<Highlight>,
    pub classic: Classic,
}

#[derive(Default)]
pub(super) struct Classic {
    pub block: bool,
    pub eat: bool,
    pub auto_eat: bool,
    pub bow: bool,
    pub rod: bool,
    miss: bool,
    local: Option<LocalSwing>,
    pub other_items: bool,
    pub hit_particles: bool,
    use_swing: UseSwing,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum UseSwing {
    #[default]
    Off,
    Blocks,
    Anywhere,
}

/// A first-person-only swing. Never changes the player's networked arm or
/// its cooldown. Keep both samples so a restart finishes the previous arc.
struct LocalSwing {
    slot: u8,
    item: i16,
    action: ItemUseAction,
    ticks: u8,
    previous: f32,
    current: f32,
}

impl Classic {
    /// Only changes to the count or tool wear keep the hand raised. A new
    /// slot, a different food variant or a replacement bottle must still swap.
    pub(super) fn same_grip(&self, old: &ItemStack, new: &ItemStack) -> bool {
        if old.item_id != new.item_id || old.nbt != new.nbt {
            return false;
        }
        match old.item_id {
            261 => self.bow,
            346 => self.rod,
            id if is_sword(id) => self.block,
            id => self.eat && old.damage == new.damage
                && (is_food_item(id) || id == 335 || is_drinkable_potion(id, old.damage)),
        }
    }

    pub(super) fn clear_motion(&mut self) {
        self.local = None;
    }

    fn allows(&self, action: ItemUseAction) -> bool {
        match action {
            ItemUseAction::Block => self.block,
            ItemUseAction::Eat | ItemUseAction::Drink => self.eat,
            ItemUseAction::Bow => self.bow,
            ItemUseAction::None => self.miss,
        }
    }
}

impl super::GameSession {
    /// Minecraft 1.7.10 checks the held attack key after consuming queued
    /// clicks during item use. Only the optional Anywhere mode accepts a tap.
    /// Keep both fragments and the local swing separate from actual mining.
    pub(super) fn classic_use_attack(
        &mut self,
        world: &valkyria_world::ClientWorld,
        target: Option<(valkyria_core::BlockPos, valkyria_core::Face)>,
        held: bool,
        tapped: bool,
    ) -> bool {
        let classic = &self.visuals.classic;
        let anywhere = classic.use_swing == UseSwing::Anywhere;
        if classic.use_swing == UseSwing::Off || !(held || (anywhere && tapped))
            || self.left_click_counter != 0 || self.usable_items.remaining_ticks() <= 0
            || self.sleeping || self.gamemode == 3 || self.any_screen_open()
            || !classic.allows(self.usable_items.active_action())
        {
            return false;
        }
        let Some((pos, face)) = target else { return anywhere };
        let state = world.get_block(pos.x, pos.y, pos.z);
        if valkyria_world::blocks::block_id(state) == 0
            || !self.can_destroy_block_in_gamemode(world, pos) || !self.world_border_contains_block(pos)
        {
            return anywhere;
        }
        if classic.hit_particles {
            let (uv, tint) = self.block_particle_uv_and_tint_at(
                Some(world), Some((pos.x, pos.y, pos.z)), state, face,
            );
            self.particles.spawn_block_hit(
                [pos.x as f32, pos.y as f32, pos.z as f32], face.normal().map(|n| n as f32),
                uv, tint,
            );
        }
        true
    }

    pub(super) fn tick_classic_swing(&mut self, attacking: bool, missed: bool, duration: u8) {
        let action = self.usable_items.active_action();
        let classic = &self.visuals.classic;
        let requested = if action == ItemUseAction::None {
            missed && classic.miss
        } else {
            attacking
        };
        if !requested && classic.local.is_none() {
            return;
        }

        let slot = self.inventory.selected_hotbar;
        let item = self.inventory.held_item().map_or(-1, |s| s.item_id);
        let mut local = self.visuals.classic.local.take().filter(|s| {
            s.slot == slot && s.item == item && s.current < 1.0
        });
        if self.any_screen_open() || self.sleeping || self.gamemode == 3 {
            return;
        }

        // The real arm resets to zero on this tick. Complete the visible arc
        // over the same interval, then use the real samples again.
        if self.swing_ticks < 0 {
            if let Some(mut s) = local.filter(|s| s.current > 0.0) {
                s.previous = s.current;
                s.current = 1.0;
                self.visuals.classic.local = Some(s);
            }
            return;
        }

        let ready = local.as_ref().map_or(
            !self.swing_in_progress || self.swing_ticks >= i16::from(duration / 2),
            |s| s.ticks >= duration / 2,
        );
        if requested && ready {
            let previous = local.as_ref().map_or(self.swing_progress, |s| s.current);
            local = Some(LocalSwing {
                slot, item, action, ticks: 0, previous,
                current: if duration == 1 { 1.0 } else { 0.0 },
            });
        } else if let Some(s) = &mut local {
            s.ticks += 1;
            s.previous = s.current;
            s.current = (f32::from(s.ticks) / f32::from(duration)).min(1.0);
        }
        self.visuals.classic.local = local;
    }

    pub(super) fn automatic_eating_swing(&self, id: i16, damage: i16) -> bool {
        self.visuals.classic.auto_eat
            && !self.swing_in_progress && self.local_swing().is_none()
            && matches!(self.usable_items.active_action(), ItemUseAction::Eat | ItemUseAction::Drink)
            && self.usable_items.active_item().is_some_and(|stack| {
                stack.slot == self.inventory.selected_hotbar && stack.item_id == id && stack.damage == damage
            })
    }

    fn local_swing(&self) -> Option<&LocalSwing> {
        self.visuals.classic.local.as_ref().filter(|s| {
            s.slot == self.inventory.selected_hotbar
                && s.item == self.first_person_rendered_item().map_or(-1, |i| i.item_id)
        })
    }

    pub(super) fn first_person_swing(&self, partial: f32) -> f32 {
        if let Some(s) = self.local_swing() {
            let mut delta = s.current - s.previous;
            if delta < 0.0 {
                delta += 1.0;
            }
            return s.previous + delta * partial.clamp(0.0, 1.0);
        }
        self.interpolated_arm_swing(partial)
    }
}

impl Visuals {
    pub fn sync(&mut self, profile: &OverlayProfile, elapsed: f64, reduce_motion: bool) {
        let active = |id| {
            let cfg = profile.get(id);
            cfg.enabled.then_some(cfg)
        };
        self.damage = active(ModId::DamageTint).map(|cfg| cfg.effect_rgba(elapsed));
        self.glint = active(ModId::GlintCustomizer).map(|cfg| GlintStyle {
            rgba: cfg.effect_rgba(elapsed),
            speed: cfg.effects.glint_speed.min(200) as f32 * 0.01,
        });
        self.highlight = active(ModId::BlockHighlight).map(|cfg| Highlight::new(cfg, elapsed));
        if let Some(cfg) = active(ModId::OldAnimations) {
            self.classic.miss = !reduce_motion && cfg.val(valkyria_ui::details::Field::MissSwing) != 0;
            self.classic.block = cfg.animations.classic_block;
            self.classic.bow = cfg.animations.classic_bow;
            self.classic.eat = cfg.animations.classic_eat;
            self.classic.rod = cfg.animations.classic_rod;
            use valkyria_ui::details::Field;
            self.classic.auto_eat = self.classic.eat && !reduce_motion && cfg.val(Field::ClassicEatSwing) == 2;
            self.classic.other_items = cfg.val(Field::ClassicHeldItems) != 0;
            self.classic.hit_particles = cfg.val(Field::ClassicHitParticles) != 0;
            self.classic.use_swing = match cfg.val(Field::ClassicUseSwing) {
                1 => UseSwing::Blocks,
                2 => UseSwing::Anywhere,
                _ => UseSwing::Off,
            };
            if self.classic.local.as_ref().is_some_and(|s| {
                !self.classic.allows(s.action)
                    || (s.action != ItemUseAction::None && self.classic.use_swing == UseSwing::Off)
            }) {
                self.classic.local = None;
            }
        } else {
            self.classic = Classic::default();
        }
    }

    pub fn draw_selection(&self, frame_extras: &mut FrameExtras, normal: Option<[i32; 3]>) {
        let (Some(highlight), Some(pos)) = (&self.highlight, frame_extras.selected_block) else {
            return;
        };
        let [x, y, z] = [pos.x as f32, pos.y as f32, pos.z as f32];
        let bounds =
            frame_extras
                .selected_block_bounds
                .take()
                .unwrap_or([x, y, z, x + 1., y + 1., z + 1.]);
        frame_extras.selected_block = None;
        highlight.draw(bounds, normal, frame_extras);
    }
}

struct Highlight(SelectionStyle);

impl Highlight {
    fn new(cfg: &ModConfig, elapsed: f64) -> Self {
        Self(SelectionStyle::new(cfg, elapsed))
    }

    fn draw(&self, bounds: [f32; 6], normal: Option<[i32; 3]>, frame: &mut FrameExtras) {
        let lo = [bounds[0] - 0.002, bounds[1] - 0.002, bounds[2] - 0.002];
        let hi = [bounds[3] + 0.002, bounds[4] + 0.002, bounds[5] + 0.002];
        for axis in 0..3 {
            let u = (axis + 1) % 3;
            let v = (axis + 2) % 3;
            for (sign, plane) in [(-1, lo[axis]), (1, hi[axis])] {
                let targeted = normal.is_none_or(|n| n[axis] == sign);
                self.0.face(
                    hi[u] - lo[u],
                    hi[v] - lo[v],
                    targeted,
                    |[x, y, w, h], edge| {
                        let base = frame.sky_world_verts.len() as u32;
                        for (a, b) in [(x, y), (x + w, y), (x + w, y + h), (x, y + h)] {
                            let mut pos = lo;
                            pos[axis] = plane;
                            pos[u] += a;
                            pos[v] += b;
                            let height = (pos[1] - lo[1]) / (hi[1] - lo[1]).max(0.0001);
                            let color = self.0.color(edge, height);
                            frame.sky_world_verts.push(LineVertex { pos, color });
                        }
                        frame.sky_world_indices.extend([
                            base,
                            base + 1,
                            base + 2,
                            base,
                            base + 2,
                            base + 3,
                        ]);
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aimed_face_keeps_fill_separate_from_corner_gradient() {
        let mut cfg = ModConfig::default_for(ModId::BlockHighlight);
        let e = &mut cfg.effects;
        e.outline_gap = 70;
        e.outline_gradient = true;
        e.color = [255, 0, 0];
        e.outline_end = [0, 0, 255];
        e.custom_fill = true;
        e.fill_color = [0, 255, 0];
        e.fill_target = true;
        e.outline_target = true;
        for axis in 0..3 {
            for sign in [-1, 1] {
                let mut n = [0; 3];
                n[axis] = sign;
                let mut frame = FrameExtras::default();
                Highlight::new(&cfg, 0.).draw([0.,0.,0.,1.,1.,1.], Some(n), &mut frame);
                let verts = &frame.sky_world_verts;
                assert_eq!(verts.len(), 13 * 4);
                let plane = if sign < 0 { -0.002 } else { 1.002 };
                assert!(verts.iter().all(|v| (v.pos[axis] - plane).abs() < 0.00001));
                assert_eq!(verts[0].color[1], 1.);
                if axis != 1 {
                    assert!(verts.iter().any(|v| v.color[0] > 0.999));
                    assert!(verts.iter().any(|v| v.color[2] > 0.999));
                }
            }
        }
    }

    #[test]
    fn thin_face_and_fill_only_highlight() {
        let mut cfg = ModConfig::default_for(ModId::BlockHighlight);
        cfg.effects.outline_width = 8;
        let mut frame = FrameExtras::default();
        let bounds = [1., 2., 3., 2., 2.0625, 4.];
        Highlight::new(&cfg, 0.).draw(bounds, None, &mut frame);
        assert!(
            frame
                .sky_world_verts
                .iter()
                .all(|v| v.pos[1] >= 1.997 && v.pos[1] <= 2.065)
        );
        assert!(
            frame
                .sky_world_indices
                .iter()
                .all(|&i| (i as usize) < frame.sky_world_verts.len())
        );
        frame.clear_for_reuse();
        cfg.effects.strength = 0;
        Highlight::new(&cfg, 0.).draw(bounds, None, &mut frame);
        assert_eq!(frame.sky_world_indices.len(), 36);
    }
}
