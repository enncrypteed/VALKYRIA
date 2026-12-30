//! Pick-block actions and text editing shared by chat and the sleep screen.
use crate::session::{GameSession, SessionScreen, camera_to_mc_yaw_pitch};
use valkyria_entities::EntityKind;
use valkyria_nbt::ItemStack;
use valkyria_protocol::ClientPacket;
use valkyria_render::FrameInput;
use valkyria_ui::ScaledResolution;
use valkyria_world::ClientWorld;

/// Exact vanilla `GuiTextField.getNthWordFromCursor(-1)` (`GuiTextField.java:163-191`):
/// skips spaces immediately before `cursor`, then skips the preceding word.
pub(crate) fn chat_input_word_jump_left(text: &str, cursor: usize) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut pos = cursor.min(chars.len());
    while pos > 0 && chars[pos - 1] == ' ' {
        pos -= 1;
    }
    while pos > 0 && chars[pos - 1] != ' ' {
        pos -= 1;
    }
    pos
}

/// Exact vanilla `GuiTextField.getNthWordFromCursor(1)` (`GuiTextField.java:163-191`):
/// advances past the current word and any immediately following spaces.
pub(crate) fn chat_input_word_jump_right(text: &str, cursor: usize) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut pos = cursor.min(len);
    while pos < len && chars[pos] != ' ' {
        pos += 1;
    }
    while pos < len && chars[pos] == ' ' {
        pos += 1;
    }
    pos
}


impl GameSession {
    /// Vanilla 1.8.9 middle-click pick-entity (`Minecraft.middleClickMouse`, `Minecraft.java:1889-1954`).
    pub(crate) fn handle_middle_click_pick_entity(&mut self, entity_id: i32) {
        // Exact `Minecraft.java:1889`: entity pick-block only works in Creative mode (`isCreativeMode`).
        if self.gamemode != 1 {
            return;
        }
        let Some(ent) = self.entities.get(entity_id) else {
            return;
        };
        let picked: Option<(i16, i16)> = match ent.kind {
            EntityKind::Mob(mob_id) => {
                // Exact vanilla 1.8.9 `EntityList.entityEggs` mob entity IDs (excludes Giant 53, Dragon 63, Wither 64, Snowman 97, IronGolem 99)
                if matches!(
                    mob_id,
                    50..=52 | 54..=62 | 65..=68 | 90..=96 | 98 | 100 | 101 | 120
                ) {
                    Some((383, mob_id as i16))
                } else {
                    None
                }
            }
            EntityKind::Painting { .. } => Some((321, 0)), // Items.painting
            EntityKind::Object(1) => Some((333, 0)),       // Items.boat
            EntityKind::Object(10) => {
                // Exact `Minecraft.java:1908-1927` minecart subtype dispatch via S0E `object_data`
                let item_id = match ent.object_data {
                    1 => 342, // Items.chest_minecart
                    2 => 343, // Items.furnace_minecart
                    3 => 407, // Items.tnt_minecart
                    5 => 408, // Items.hopper_minecart
                    6 => 422, // Items.command_block_minecart
                    _ => 328, // Items.minecart
                };
                Some((item_id, 0))
            }
            EntityKind::Object(71) => {
                // Exact `Minecraft.java:1897-1906`: pick the displayed item if present, else Items.item_frame (389).
                if let Some(displayed) = self
                    .extended_entities
                    .item_frame_item(entity_id)
                    .filter(|s| s.item_id > 0)
                {
                    Some((displayed.item_id, displayed.damage))
                } else {
                    Some((389, 0))
                }
            }
            EntityKind::Object(77) => Some((420, 0)), // Items.lead
            EntityKind::Object(78) => Some((416, 0)), // Items.armor_stand
            _ => None,
        };
        let Some((item_id, damage)) = picked else {
            return;
        };
        // Check hotbar first (`InventoryPlayer.setCurrentItem`)
        for slot in 0..9usize {
            if let Some(Some(st)) = self.inventory.slots.get(36 + slot)
                && st.item_id == item_id
                && st.damage == damage
            {
                self.select_hotbar(slot as u8);
                return;
            }
        }
        // Swap an existing matching stack from main inventory (`9..36`) into the target hotbar
        // slot before synthesizing a fresh stack (`InventoryPlayer.java:85-109`).
        let target_slot = (0..9usize)
            .find(|&s| self.inventory.slots.get(36 + s).is_none_or(Option::is_none))
            .unwrap_or(self.inventory.selected_hotbar.min(8) as usize);
        let hb_idx = 36 + target_slot;
        if let Some(src_idx) = (9..36usize).find(|&i| {
            self.inventory.slots[i]
                .as_ref()
                .is_some_and(|st| st.item_id == item_id && st.damage == damage)
        }) {
            self.inventory.slots.swap(src_idx, hb_idx);
            let _ = self.client.send(ClientPacket::CreativeInventoryAction {
                slot: src_idx as i16,
                item: self.inventory.slots[src_idx].clone(),
            });
            let _ = self.client.send(ClientPacket::CreativeInventoryAction {
                slot: hb_idx as i16,
                item: self.inventory.slots[hb_idx].clone(),
            });
        } else {
            let stack = ItemStack {
                item_id,
                count: 1,
                damage,
                nbt: None,
            };
            if let Some(dst) = self.inventory.slots.get_mut(hb_idx) {
                *dst = Some(stack.clone());
            }
            let _ = self.client.send(ClientPacket::CreativeInventoryAction {
                slot: hb_idx as i16,
                item: Some(stack),
            });
        }
        self.select_hotbar(target_slot as u8);
    }

    /// When `close_on_enter` is `false` (sleeping), Enter sends the message while keeping the
    /// sleep screen open (`GuiSleepMP.java:20-28`).
    pub(super) fn handle_chat_input_keys(
        &mut self,
        world: &ClientWorld,
        resolution: ScaledResolution,
        input: &FrameInput,
        typed_chars_filtered: &[char],
        close_on_enter: bool,
    ) {
        let now=(self.elapsed_secs*1000.) as u64;
        let pointer=self.chat_input.pointer(resolution,[input.mouse_x_px,input.mouse_y_px],
            input.left_click_pressed,input.left_mouse_down && !input.focus_lost,input.shift_down,now);
        let undo=input.ctrl_down && input.was_key_pressed("KeyZ");
        let redo=input.ctrl_down && input.was_key_pressed("KeyY");
        let editing=pointer || undo || redo || input.select_all_pressed || input.cut_pressed ||
            input.paste_text.is_some() || !typed_chars_filtered.is_empty() || input.backspace_pressed ||
            input.delete_pressed || input.arrow_left_pressed || input.arrow_right_pressed ||
            input.home_pressed || input.end_pressed || input.up_pressed || input.down_pressed || input.tab_pressed;
        if editing {
            self.extras.selection=Default::default();
            if !input.tab_pressed {self.tab_complete.on_non_tab_key();}
        } else if input.left_click_pressed || input.right_click_pressed {
            self.chat_input.clear_selection();
        }
        if input.select_all_pressed { self.chat_input.select_all(); }
        if undo || redo {
            self.chat_input.undo_edit(redo || input.shift_down);
        } else if input.cut_pressed && !self.chat_input.text.is_empty() {
            if self.chat_input.selection().is_none() {self.chat_input.select_all();}
            self.pending_set_clipboard=self.chat_input.selected_text().map(str::to_owned);
            self.chat_input.delete_forward();
        } else if let Some(paste)=input.paste_text.as_deref() {
            self.chat_input.paste(paste);
        } else if !input.ctrl_down && !typed_chars_filtered.is_empty() {
            self.chat_input.insert_chars(typed_chars_filtered.iter().copied(),Some(now));
        }
        // Vanilla `GuiChat.handleMouseInput` / `keyTyped` (PageUp / PageDown / mouse wheel scroll)
        let chat_h_px =
            valkyria_ui::vanilla_hud::calculate_chatbox_height(self.tuning.chat.map_or(self.chat_height_focused,|c|c.open));
        let max_chat_lines = (chat_h_px / (9+self.tuning.chat_gap as i32)).max(1) as usize;
        let scroll_before=self.chat.scroll_pos();
        let position=self.extras.chat_tools.position(self.elapsed_secs,scroll_before);
        if input.scroll_delta != 0 {
            let step = if input.shift_down {
                input.scroll_delta as isize
            } else {
                (input.scroll_delta as isize) * 7
            };
            self.chat.scroll(step, max_chat_lines);
        }
        if input.was_key_pressed("PageUp") {
            self.chat
                .scroll((max_chat_lines.saturating_sub(1)).max(1) as isize, max_chat_lines);
        }
        if input.was_key_pressed("PageDown") {
            self.chat
                .scroll(-((max_chat_lines.saturating_sub(1)).max(1) as isize), max_chat_lines);
        }
        let after=self.chat.scroll_pos();
        if input.left_click_pressed || input.right_click_pressed || input.left_mouse_down || input.f2_pressed {
            self.extras.chat_tools.scroll(self.elapsed_secs,after as f32,after);
        } else if after!=scroll_before {
            self.extras.chat_tools.scroll(self.elapsed_secs,position,after);
        }
        if !pointer {
            self.select_chat(resolution,input,max_chat_lines,!typed_chars_filtered.is_empty());
        } else if input.copy_pressed {
            self.pending_set_clipboard=self.chat_input.selected_text().map(str::to_owned);
        }
        let draft=&mut self.chat_input;
        if input.backspace_pressed {
            if input.ctrl_down {draft.delete_to(chat_input_word_jump_left(&draft.text,draft.cursor));}
            else {draft.backspace();}
        }
        if input.delete_pressed {
            if input.ctrl_down {draft.delete_to(chat_input_word_jump_right(&draft.text,draft.cursor));}
            else {draft.delete_forward();}
        }
        if input.arrow_left_pressed || input.arrow_right_pressed {
            let right=input.arrow_right_pressed;
            let target=input.ctrl_down.then(|| if right {chat_input_word_jump_right(&draft.text,draft.cursor)}
                else {chat_input_word_jump_left(&draft.text,draft.cursor)});
            draft.navigate(right,input.shift_down,target);
        }
        if input.home_pressed {draft.place_cursor(0,input.shift_down);}
        if input.end_pressed {draft.place_cursor(draft.text.chars().count(),input.shift_down);}
        if input.tab_pressed {
            let (yaw_d, pitch_d) = camera_to_mc_yaw_pitch(input.yaw_rad, input.pitch_rad);
            let eye = [self.physics.pos_x, self.physics.pos_y + 1.62, self.physics.pos_z];
            let (bhit, _) = self.raycast_target(world, eye, yaw_d, pitch_d);
            self.handle_chat_tab_complete(bhit.as_ref());
        }
        if input.up_pressed {
            self.tab_complete.on_non_tab_key();
            self.chat_input.history_up();
        }
        if input.down_pressed {
            self.tab_complete.on_non_tab_key();
            self.chat_input.history_down();
        }
        self.chat_input.scroll_to_cursor(resolution);
        if input.enter_pressed {
            self.tab_complete.reset();
            self.extras.selection = Default::default();
            self.chat.reset_scroll();
            if let Some(msg) = self.chat_input.submit() {
                let _ = self.client.send(ClientPacket::ChatMessage(msg));
            }
            if close_on_enter {
                self.set_screen(SessionScreen::None);
            }
        }
    }
}
