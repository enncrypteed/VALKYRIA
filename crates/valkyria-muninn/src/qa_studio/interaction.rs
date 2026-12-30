//! Common actions for the headless gameplay suites.
use super::{FrameInput, QA_H, QA_W, QaRig, ScaledResolution, TrackedEntity};
use valkyria_ui::extra_containers_ui::{
    BREWING_SLOT_POSITIONS, DISPENSER_SLOT_POSITIONS, brewing_origin, dispenser_origin,
};
use valkyria_ui::screens::{chest_layout, chest_slot_pos};

impl QaRig {
    pub(super) fn resolution(&self) -> ScaledResolution {
        ScaledResolution::new(QA_W, QA_H, u32::from(self.session.gui_scale_setting), false)
    }

    pub(super) fn wait_ticks(&mut self, ticks: usize) {
        self.step_ticks(ticks, FrameInput::default(), 0, "");
    }

    pub(super) fn close_screen(&mut self, settle_ticks: usize) {
        if self.session.any_screen_open() {
            let mut input = FrameInput::default();
            input.escape_pressed = true;
            self.step_one_tick(input, None);
            self.wait_ticks(settle_ticks);
        }
    }

    pub(super) fn approach_and_aim(
        &mut self,
        reach: (f64, f64),
        y_offset: f64,
        predicate: impl Fn(&TrackedEntity) -> bool,
    ) -> Option<[f64; 3]> {
        let pos = self.find_entity_pos(&predicate)?;
        let dx = pos[0] - self.session.physics.pos_x;
        let dz = pos[2] - self.session.physics.pos_z;
        let (near, far) = reach;
        if !(near * near..=far * far).contains(&(dx * dx + dz * dz)) {
            self.tp_and_look(pos[0], 4.0, pos[2] - 2.0, [pos[0], pos[1] + y_offset, pos[2]]);
        }
        // A target can move while the teleport is being processed.
        let live = self.find_entity_pos(&predicate).unwrap_or(pos);
        self.look_at([live[0], live[1] + y_offset, live[2]]);
        Some(live)
    }

    pub(super) fn load_dispenser(&mut self, item: i16) -> bool {
        let origin = dispenser_origin(self.resolution());
        self.move_item(item, 0, 9, origin, 3, |i| DISPENSER_SLOT_POSITIONS.get(i).copied())
    }

    pub(super) fn move_to_brewing_slot(&mut self, item: i16, slot: usize) -> bool {
        let origin = brewing_origin(self.resolution());
        self.move_item(item, slot, 4, origin, 4, |i| BREWING_SLOT_POSITIONS.get(i).copied())
    }

    pub(super) fn move_to_chest_slot(&mut self, item: i16, slot: usize) -> bool {
        let (left, top, _) = chest_layout(self.resolution(), 3);
        self.move_item(item, slot, 27, (left, top), 4, |i| chest_slot_pos(3, i))
    }

    /// The player inventory follows the container's own slots. Use actual
    /// clicks, then verify the item after the server has had time to reply.
    fn move_item(
        &mut self,
        item: i16,
        dst: usize,
        first_player_slot: usize,
        (left, top): (i32, i32),
        settle_ticks: usize,
        position: impl Fn(usize) -> Option<(i32, i32)>,
    ) -> bool {
        let source = self.session.open_container().and_then(|container| {
            (first_player_slot..container.slots.len()).find(|&i| {
                container.slots[i].as_ref().is_some_and(|stack| stack.item_id == item)
            })
        });
        let (Some(from), Some(to)) = (source.and_then(&position), position(dst)) else {
            return false;
        };
        for ((x, y), wait) in [(from, 2), (to, settle_ticks)] {
            self.click_gui_at((left + x + 8) as f32, (top + y + 8) as f32, false, false);
            self.wait_ticks(wait);
        }
        self.session.open_container()
            .and_then(|container| container.slots.get(dst))
            .and_then(Option::as_ref)
            .is_some_and(|stack| stack.item_id == item)
    }
}
