//! Cache each screen by its visible inputs. The renderer reuses versioned
//! batches until those inputs change. Player and horse previews render separately.

use crate::session::{SessionScreen, WindowKind};
mod containers;
pub(super) use containers::CachedContainerScreen;
use valkyria_entities::TrackedEntity;
use valkyria_models::{MobTextureKey, PlayerAnimState};
use valkyria_models::armor_layers::ArmorWearerKind;
use valkyria_models::extra_mobs::{HorseVisualFlags, build_horse_mesh_with_flags};
use super::render_mobs::{MobLayers, horse_coat};
use valkyria_models::held_item_3d::ThirdPersonHolder;
use valkyria_models::tile_entities::build_enchanting_book_mesh;
use valkyria_render::{
    EntityBatchTexture, ExtraEntityTexture, Gui3dBookRender, LitEntityBatch, PaperDollRender,
};
use valkyria_ui::{
    PauseMenuState, ScaledResolution, ScreenDrawBatches,
    ScreenRenderState, SlotItem, build_active_screen, inventory_origin,
    mouse_to_gui,
};
use valkyria_ui::achievements_and_stats::{
    build_achievements_screen, build_stats_screen,
};
use valkyria_ui::book_and_tooltips::build_book_screen;
use valkyria_ui::containers_ui::{
    CreativeTab, build_crafting_screen, build_creative_screen_with_effects,
    build_furnace_screen, creative_origin,
};
use valkyria_ui::extra_containers_ui::{
    HorseInventoryState, build_anvil_screen,
    build_beacon_screen, build_brewing_screen, build_command_block_screen, build_dispenser_screen,
    build_enchanting_screen, build_hopper_screen, build_horse_inventory_screen,
    build_merchant_screen, enchanting_origin, horse_origin,
};
use valkyria_ui::extra_menus::{build_confirm_link_screen, build_win_game_screen_with_privacy};
use valkyria_ui::menus::build_sleep_screen_with_chat_state;
use valkyria_ui::nametags_and_signs::build_sign_editor_screen;
use valkyria_ui::resource_pack_and_lang_screens::build_yes_no_screen;
use valkyria_ui::screens::{
    build_chest_screen_ex, build_inventory_screen_full,
};
use valkyria_world::wave6_mechanics::is_name_tag_upside_down;
use super::GameSession;

use super::caches::*;
use super::render_entities::*;

#[test]
fn inventory_open_fades_only_textures_and_restores_cached_frame() {
    use valkyria_ui::ScreenTexture;
    let (mut game, _tx, _rx, _connection) = super::wave3_parity_tests::make_test_session();
    let res = ScaledResolution::new(1280, 720, 2, false);
    for kind in [SessionScreen::Inventory, SessionScreen::Creative] {
        game.set_screen(SessionScreen::None);
        game.set_screen(kind);
        let (_, cached, _) = game.build_screen_batches_cached_with_post_doll(res, 0., 0.);
        let original = cached.as_ref().unwrap();
        let start = game.elapsed_secs;
        for (dt, alpha) in [(0., 0.84), (0.05, 0.96), (0.11, 1.)] {
            game.elapsed_secs = start + dt;
            let mut frame = cached.clone();
            game.animate_inventory_open(&mut frame, None);
            let (version, screen) = frame.unwrap();
            assert_eq!(version == 0, dt < 0.1);
            let mut seen = false;
            for ((tex, a), (_, b)) in original.1.batches.iter().zip(&screen.batches) {
                for (v,w) in a.vertices.iter().zip(&b.vertices) {
                    assert_eq!(v.pos, w.pos);
                    if matches!(tex, ScreenTexture::GuiInventory | ScreenTexture::CreativeItems
                        | ScreenTexture::CreativeInventory | ScreenTexture::CreativeSearch) {
                        seen = true;
                        assert!((w.color[3] - alpha * v.color[3]).abs() < 0.001);
                    }
                }
            }
            assert!(seen);
        }
        game.set_screen(SessionScreen::None);
        game.set_screen(SessionScreen::Inventory);
        game.extras.reduce_motion = true;
        let mut frame = cached.clone();
        game.animate_inventory_open(&mut frame, None);
        assert_eq!(frame.unwrap().0, original.0);
        game.extras.reduce_motion = false;
    }
}

fn preview_scissor_px([x, y, width, height]: [i32; 4], gui_scale: f32) -> [u32; 4] {
    [x.max(0), y.max(0), width.max(1), height.max(1)]
        .map(|value| (value as f32 * gui_scale).round() as u32)
}

impl GameSession {
    /// Fade only the Minecraft backdrop and pack textures. Keep the doll, items,
    /// pointer, slot highlights and hover text at their final positions and opacity.
    pub(super) fn animate_inventory_open(
        &mut self,
        cached: &mut Option<(u64, std::sync::Arc<ScreenDrawBatches>)>,
        immediate: Option<&mut ScreenDrawBatches>,
    ) {
        use valkyria_ui::ScreenTexture::*;
        let Some(start) = self.extras.inventory_opened_at else { return };
        let t = ((self.elapsed_secs - start) / 0.1).clamp(0., 1.) as f32;
        if t >= 1. || self.extras.reduce_motion || self.has_modal_screen()
            || !matches!(self.screen, SessionScreen::Inventory | SessionScreen::Creative | SessionScreen::Window(_))
            || (cached.is_none() && immediate.is_none())
        {
            self.extras.inventory_opened_at = None;
            return;
        }
        let screen = if let Some((version, screen)) = cached {
            *version = 0;
            std::sync::Arc::make_mut(screen)
        } else if let Some(screen) = immediate {
            screen
        } else { return };
        let remaining = (1. - t).powi(2);
        for (index, (texture, batch)) in screen.batches.iter_mut().enumerate() {
            let fade = match texture {
                Solid if index == 0 => 0.42,
                GuiGeneric54 | CraftingTable | Furnace | GuiInventory | CreativeItems | CreativeInventory | CreativeSearch | CreativeTabs => 0.16,
                _ => continue,
            };
            for vertex in &mut batch.vertices {
                vertex.color[3] *= 1. - fade * remaining;
            }
        }
    }

    pub(super) fn build_pause_screen_cached(
        &self,
        resolution: ScaledResolution,
        mouse_x_px: f32,
        mouse_y_px: f32,
    ) -> (u64, std::sync::Arc<ScreenDrawBatches>) {
        let key = (
            self.pause_layout,
            resolution.display_width,
            resolution.display_height,
            resolution.scale_factor,
            valkyria_ui::quad::force_unicode_font(),
            mouse_x_px.to_bits(),
            mouse_y_px.to_bits(),
            self.is_singleplayer,
            self.lan_open,
            valkyria_ui::options_view::modern_text_active(),
            self.pause_style,
        );
        {
            let cache = self.caches.pause_screen.borrow();
            if cache.key == Some(key)
                && let Some(ref arc) = cache.batches
            {
                return (cache.version, std::sync::Arc::clone(arc));
            }
        }
        let state = PauseMenuState {
            is_singleplayer: self.is_singleplayer,
            is_lan_open: self.lan_open,
        };
        let batches = valkyria_ui::screens::build_session_pause_screen(
            resolution, &state, mouse_x_px, mouse_y_px, self.pause_style, self.pause_layout,
        );
        let arc = std::sync::Arc::new(batches);
        let mut cache = self.caches.pause_screen.borrow_mut();
        cache.key = Some(key);
        let next_seq = (cache.version & 0x00FF_FFFF_FFFF_FFFF).wrapping_add(1).max(1);
        cache.version = (0x03u64 << 56) | next_seq;
        cache.batches = Some(std::sync::Arc::clone(&arc));
        (cache.version, arc)
    }

    pub(super) fn build_chat_screen_cached(
        &self,
        resolution: ScaledResolution,
        mouse_x_px: f32,
        mouse_y_px: f32,
    ) -> (u64, std::sync::Arc<ScreenDrawBatches>) {
        let blink_on = if self.elapsed_secs.is_finite() {
            ((self.elapsed_secs.abs() / 0.3) as u64).is_multiple_of(2)
        } else {
            true
        };
        let max_lines = (((self.tuning.chat.map_or(self.chat_height_focused,|c|c.open).clamp(0.0, 1.0) * 160.0 + 20.0) / (9.0 + self.tuning.chat_gap as f32))
            .floor() as usize)
            .max(1);
        let chat_vis_key = self.chat.visual_cache_key(self.tick_count, true, max_lines);
        let key = (
            resolution.display_width,
            resolution.display_height,
            resolution.scale_factor,
            valkyria_ui::quad::force_unicode_font(),
            mouse_x_px.to_bits(),
            mouse_y_px.to_bits(),
            self.chat_input.cursor,
            blink_on,
            self.extras.chat_tools.position(self.elapsed_secs,self.chat.scroll_pos())==self.chat.scroll_pos() as f32,
            chat_vis_key,
        );
        {
            let cache = self.caches.chat_screen.borrow();
            if cache.key == Some(key)
                && cache.selection == self.chat_input.selection()
                && cache.first == self.chat_input.view_start()
                && cache.text == self.chat_input.text
                && let Some(ref arc) = cache.batches
            {
                return (cache.version, std::sync::Arc::clone(arc));
            }
        }
        let render_state = ScreenRenderState {
            mouse_x_px,
            mouse_y_px,
            time_secs: self.elapsed_secs,
            slots: &[],
            cursor_item: None,
            chat: Some(&self.chat_input),
            pause: PauseMenuState {
                is_singleplayer: self.is_singleplayer,
                is_lan_open: self.lan_open,
            },
        };
        let mut batches = build_active_screen(resolution, &valkyria_ui::ActiveScreen::ChatInput, &render_state);
        if self.extras.chat_tools.position(self.elapsed_secs,self.chat.scroll_pos())==self.chat.scroll_pos() as f32 {
            self.push_chat_hover_tooltip(&mut batches, resolution, mouse_x_px, mouse_y_px);
        }
        let arc = std::sync::Arc::new(batches);
        let mut cache = self.caches.chat_screen.borrow_mut();
        cache.key = Some(key);
        cache.text.clear();
        cache.text.push_str(&self.chat_input.text);
        cache.selection=self.chat_input.selection();
        cache.first=self.chat_input.view_start();
        let next_seq = (cache.version & 0x00FF_FFFF_FFFF_FFFF).wrapping_add(1).max(1);
        cache.version = (0x05u64 << 56) | next_seq;
        cache.batches = Some(std::sync::Arc::clone(&arc));
        (cache.version, arc)
    }

    pub(crate) fn build_screen_batches_cached_with_post_doll(
        &self,
        resolution: ScaledResolution,
        mouse_x_px: f32,
        mouse_y_px: f32,
    ) -> (
        Option<ScreenDrawBatches>,
        Option<(u64, std::sync::Arc<ScreenDrawBatches>)>,
        Option<ScreenDrawBatches>,
    ) {
        if !self.has_modal_screen() {
            if self.container_drag.is_none()
                && let Some((cached, post_doll)) = self.cached_container(resolution, mouse_x_px, mouse_y_px)
            {
                return (None, Some(cached), post_doll);
            }
            match &self.screen {
                SessionScreen::PauseMenu => {
                    let cached = self.build_pause_screen_cached(resolution, mouse_x_px, mouse_y_px);
                    return (None, Some(cached), None);
                }
                SessionScreen::ChatInput => {
                    let cached = self.build_chat_screen_cached(resolution, mouse_x_px, mouse_y_px);
                    return (None, Some(cached), None);
                }
                _ => {}
            }
        }
        let (screen_batches, post_doll_batches) = self.build_screen_batches_with_post_doll(resolution, mouse_x_px, mouse_y_px);
        (screen_batches, None, post_doll_batches)
    }

    pub fn build_screen_batches_with_post_doll(
        &self,
        resolution: ScaledResolution,
        mouse_x_px: f32,
        mouse_y_px: f32,
    ) -> (Option<ScreenDrawBatches>, Option<ScreenDrawBatches>) {
        if self.dead_screen {
            let player_score = self
                .extended_entities
                .state(self.self_entity_id)
                .and_then(|st| st.player())
                .map(|p| p.score)
                .filter(|&s| s > 0)
                .unwrap_or(self.xp_level * 7);
            return (
                Some(valkyria_ui::menus::build_death_screen_hardcore(
                    resolution,
                    player_score,
                    self.death_screen_ticks,
                    self.is_hardcore,
                    self.is_singleplayer,
                    mouse_x_px,
                    mouse_y_px,
                )),
                None,
            );
        }
        if let Some((_, dialog)) = &self.pending_resource_pack_prompt {
            return (
                Some(build_yes_no_screen(resolution, dialog, mouse_x_px, mouse_y_px)),
                None,
            );
        }
        if let Some(link) = &self.confirm_link_screen {
            return (
                Some(build_confirm_link_screen(resolution, link, mouse_x_px, mouse_y_px)),
                None,
            );
        }
        if let Some(credits) = &self.win_game_screen {
            return (Some(build_win_game_screen_with_privacy(resolution, credits, self.pause_layout.private_mode())), None);
        }
        if let Some((_, cb)) = &self.command_block_screen {
            return (
                Some(build_command_block_screen(
                    resolution,
                    cb,
                    mouse_x_px,
                    mouse_y_px,
                    self.elapsed_secs,
                )),
                None,
            );
        }
        if self.sleeping {
            let mut batches = build_sleep_screen_with_chat_state(
                resolution,
                mouse_x_px,
                mouse_y_px,
                &self.chat_input,
                self.elapsed_secs,
            );
            self.push_chat_hover_tooltip(&mut batches, resolution, mouse_x_px, mouse_y_px);
            return (Some(batches), None);
        }
        if let Some(book) = &self.book_screen {
            return (
                Some(build_book_screen(resolution, book, mouse_x_px, mouse_y_px)),
                None,
            );
        }
        if let Some(sign) = &self.sign_editor {
            return (
                Some(build_sign_editor_screen(resolution, sign, mouse_x_px, mouse_y_px)),
                None,
            );
        }
        if let Some(ach) = &self.achievements_screen {
            return (
                Some(build_achievements_screen(
                    resolution,
                    ach,
                    &self.stats_store,
                    &self.creative_state.icon_overrides,
                    mouse_x_px,
                    mouse_y_px,
                    self.elapsed_secs,
                )),
                None,
            );
        }
        if let Some(st) = &self.stats_screen {
            return (
                Some(build_stats_screen(
                    resolution,
                    st,
                    &self.stats_store,
                    &self.creative_state.icon_overrides,
                    mouse_x_px,
                    mouse_y_px,
                    self.elapsed_secs,
                )),
                None,
            );
        }
        let drag_remnant = self.drag_splitting_remnant();
        let cursor_slot = self.inventory.cursor.as_ref().map(|st| {
            let mut item = self.inventory_icon(st, false);
            if let Some(rem) = drag_remnant {
                // Exact vanilla GuiContainer.java:116-120: keep icon visible (count=1) and
                // render yellow "§e0" directly through `push_item_count` when remnant == 0.
                if rem == 0 {
                    item.count = 1;
                    item.count_override = Some("§e0".to_string());
                } else {
                    item.count = rem;
                }
            }
            item
        });
        if self.screen.is_creative() {
            let potion_cards = self.active_potion_cards();
            let split_post_doll =
                self.creative_state.active_tab == CreativeTab::SurvivalInventory;
            let mut preview;
            let creative = if split_post_doll && self.drag_slots().len() > 1 {
                preview = self.creative_state.clone();
                for &slot in self.drag_slots() {
                    let Some(item) = self.drag_split_preview_for_slot(slot) else { continue };
                    let index = slot as usize;
                    if (5..=35).contains(&index) && index < preview.survival_slots.len() {
                        preview.survival_slots[index] = item;
                    } else if (36..=44).contains(&index) {
                        preview.hotbar[index - 36] = item;
                    }
                }
                &preview
            } else {
                &self.creative_state
            };
            let (batches, post_doll) = build_creative_screen_with_effects(
                resolution,
                creative,
                cursor_slot.as_ref(),
                mouse_x_px,
                mouse_y_px,
                self.elapsed_secs,
                &potion_cards,
                split_post_doll,
            );
            return (Some(batches), post_doll);
        }
        if let SessionScreen::Window(window) = &self.screen {
            let title = window.container.title.as_str();
            let mut slots = self.screen_icons(&window.container.slots);
            self.apply_drag_split_slot_previews(&mut slots);
            let batches = match window.kind {
                WindowKind::Chest => build_chest_screen_ex(
                    resolution, title, window.chest_rows(), &slots, cursor_slot.as_ref(), mouse_x_px, mouse_y_px, true,
                ),
                WindowKind::Crafting => build_crafting_screen(
                    resolution, &slots, cursor_slot.as_ref(), mouse_x_px, mouse_y_px,
                ),
                WindowKind::Furnace => build_furnace_screen(
                    resolution, &self.furnace_state, &slots, cursor_slot.as_ref(), mouse_x_px, mouse_y_px,
                ),
                WindowKind::Anvil => build_anvil_screen(
                    resolution,
                    &self.anvil_state,
                    &slots,
                    cursor_slot.as_ref(),
                    mouse_x_px,
                    mouse_y_px,
                    self.elapsed_secs,
                ),
                WindowKind::EnchantingTable => build_enchanting_screen(
                    resolution,
                    &self.enchanting_state,
                    &slots,
                    cursor_slot.as_ref(),
                    mouse_x_px,
                    mouse_y_px,
                ),
                WindowKind::BrewingStand => build_brewing_screen(
                    resolution,
                    &self.brewing_state,
                    &slots,
                    cursor_slot.as_ref(),
                    mouse_x_px,
                    mouse_y_px,
                ),
                WindowKind::Dispenser => build_dispenser_screen(
                    resolution,
                    title,
                    &slots,
                    cursor_slot.as_ref(),
                    mouse_x_px,
                    mouse_y_px,
                ),
                WindowKind::Hopper => build_hopper_screen(
                    resolution,
                    title,
                    &slots,
                    cursor_slot.as_ref(),
                    mouse_x_px,
                    mouse_y_px,
                ),
                WindowKind::Beacon => build_beacon_screen(
                    resolution,
                    &self.beacon_state,
                    &slots,
                    cursor_slot.as_ref(),
                    mouse_x_px,
                    mouse_y_px,
                ),
                WindowKind::Merchant => build_merchant_screen(
                    resolution,
                    &self.merchant_state,
                    &slots,
                    cursor_slot.as_ref(),
                    mouse_x_px,
                    mouse_y_px,
                ),
                WindowKind::Horse => build_horse_inventory_screen(
                    resolution,
                    &self.horse_state,
                    &slots,
                    cursor_slot.as_ref(),
                    mouse_x_px,
                    mouse_y_px,
                ),
            };
            return (Some(batches), None);
        }
        if matches!(self.screen, SessionScreen::Inventory) {
            if self.container_drag.is_none() {
                let ((_, arc), post_doll) = self
                    .cached_container(resolution, mouse_x_px, mouse_y_px)
                    .expect("player inventory is cacheable");
                return (Some((*arc).clone()), post_doll);
            }
            let mut slots = self.screen_icons(&self.inventory.slots);
            self.apply_drag_split_slot_previews(&mut slots);
            let (inventory, post_doll) = build_inventory_screen_full(
                resolution,
                &slots,
                cursor_slot.as_ref(),
                mouse_x_px,
                mouse_y_px,
                true,
                &self.active_potion_cards(),
                Some(self.empty_armor_slot_uvs()),
            );
            return (Some(inventory), post_doll);
        }

        let pause = PauseMenuState {
            is_singleplayer: self.is_singleplayer,
            is_lan_open: self.lan_open,
        };
        let batches = match self.screen {
            SessionScreen::ChatInput => {
                let render_state = ScreenRenderState {
                    mouse_x_px,
                    mouse_y_px,
                    time_secs: self.elapsed_secs,
                    slots: &[],
                    cursor_item: cursor_slot.as_ref(),
                    chat: Some(&self.chat_input),
                    pause,
                };
                let mut batches = build_active_screen(resolution, &valkyria_ui::ActiveScreen::ChatInput, &render_state);
                self.push_chat_hover_tooltip(&mut batches, resolution, mouse_x_px, mouse_y_px);
                batches
            }
            SessionScreen::PauseMenu => valkyria_ui::screens::build_session_pause_screen(
                resolution, &pause, mouse_x_px, mouse_y_px, self.pause_style, self.pause_layout,
            ),
            _ => return (None, None),
        };
        (Some(batches), None)
    }

    /// Build the cursor-tracking player preview for `GuiInventory.drawEntityOnScreen`.
    /// Invisibility hides the body separately from armor and held items.
    pub fn build_paper_doll(
        &self,
        resolution: ScaledResolution,
        mouse_x_px: f32,
        mouse_y_px: f32,
    ) -> Option<std::sync::Arc<(PaperDollRender, Option<EntityBatchTexture>, Vec<LitEntityBatch>)>> {
        self.build_player_preview(resolution, mouse_x_px, mouse_y_px, None)
    }

    pub(super) fn build_player_preview(
        &self,
        resolution: ScaledResolution,
        mouse_x_px: f32,
        mouse_y_px: f32,
        hud: Option<[f32; 4]>,
    ) -> Option<std::sync::Arc<(PaperDollRender, Option<EntityBatchTexture>, Vec<LitEntityBatch>)>> {
        if resolution.scale_factor == 0
            || self.dead_screen
            || self.sleeping
            || self.book_screen.is_some()
            || self.sign_editor.is_some()
            || self.command_block_screen.is_some()
            || self.achievements_screen.is_some()
            || self.stats_screen.is_some()
        {
            return None;
        }
        // Vanilla `GuiScreenHorseInventory.java:47`: 3D live Horse preview inside the black
        // recess (`box_gui = [gui_left + 26, gui_top + 18, 52, 52]`, feet at `(gui_left + 51, gui_top + 60)`, scale `17`).
        if let SessionScreen::Window(window) = &self.screen
            && window.kind == WindowKind::Horse
        {
            let horse_eid = window.horse_entity_id.or_else(|| self.riding.mounted_vehicle_id());
            let ent_opt = horse_eid.and_then(|eid| self.entities.get(eid));
            let ext_opt = horse_eid.and_then(|eid| self.extended_entities.state(eid));
            let is_ridden = horse_eid.is_some_and(|eid| {
                self.riding.mounted_vehicle_id() == Some(eid)
                    || self.extended_entities.riding().rider_of(eid).is_some()
            });
            let slot_saddled = window.container.slots.first()
                .and_then(Option::as_ref)
                .is_some_and(|st| st.item_id == 329 && st.count > 0);
            let slot_armor_id = window.container.slots.get(1)
                .and_then(Option::as_ref)
                .filter(|st| st.count > 0)
                .map(|st| match st.item_id {
                    417 => 1,
                    418 => 2,
                    419 => 3,
                    _ => 0,
                })
                .unwrap_or(0);
            return build_horse_paper_doll(
                resolution,
                mouse_x_px,
                mouse_y_px,
                self.tick_count as f32,
                &self.horse_state,
                ent_opt,
                ext_opt,
                is_ridden,
                slot_saddled,
                slot_armor_id,
            )
            .map(std::sync::Arc::new);
        }
        let gui_scale = resolution.scale_factor as f32;
        let (feet_gui_x, feet_gui_y, model_scale_gui, eye_offset_gui, preview_bounds_gui) =
            if let Some([x_px, y_px, width_px, height_px]) = hud {
                (
                    (x_px + width_px * 0.5) / gui_scale,
                    (y_px + height_px * 0.95) / gui_scale,
                    (height_px * 0.43).min(width_px * 0.69) / gui_scale,
                    0.,
                    [
                        (x_px / gui_scale) as i32,
                        (y_px / gui_scale) as i32,
                        (width_px / gui_scale).ceil() as i32,
                        (height_px / gui_scale).ceil() as i32,
                    ],
                )
            } else if self.screen.is_creative() && self.creative_state.active_tab == CreativeTab::SurvivalInventory
            {
                let (gui_left, gui_top) = creative_origin(resolution);
                // Exact GuiContainerCreative.java:521 (guiLeft+43, guiTop+45, scale 20, recess 33×43)
                (
                    (gui_left + 43) as f32,
                    (gui_top + 45) as f32,
                    20.0f32,
                    30.0f32,
                    [gui_left + 26, gui_top + 6, 33, 43],
                )
            } else if matches!(self.screen, SessionScreen::Inventory) {
                let (gui_left, gui_top) = inventory_origin(resolution);
                // Exact GuiInventory.java:63 (guiLeft+51, guiTop+75, scale 30)
                (
                    (gui_left + 51) as f32,
                    (gui_top + 75) as f32,
                    30.0f32,
                    50.0f32,
                    [gui_left + 26, gui_top + 8, 52, 70],
                )
            } else {
                return None;
            };

        let (mouse_gui_x, mouse_gui_y) = mouse_to_gui(resolution, mouse_x_px, mouse_y_px)
            .map(|(x, y)| (x as f32, y as f32))
            .unwrap_or((feet_gui_x, feet_gui_y - eye_offset_gui));
        let dx = if hud.is_some() { -16. } else { feet_gui_x - mouse_gui_x };
        let dy = if hud.is_some() { 2. } else { feet_gui_y - eye_offset_gui - mouse_gui_y };
        // GuiInventory.java:81–83 uses the arctangent in radians.
        let atan_x = (dx / 40.0).atan();
        let atan_y = (dy / 40.0).atan();

        let held_opt = self.inventory.held_item().filter(|st| st.item_id > 0);
        let is_invis = self.is_self_invisible();
        let fishing_active = held_opt.is_some_and(|h| {
            h.item_id == 346 && self.has_active_fishing_bobber(self.self_entity_id)
        });
        let pd_flags: u16 = u16::from(self.self_skin_parts)
            | (u16::from(self.screen.is_creative()) << 8)
            | (u16::from(is_invis) << 10)
            | (u16::from(self.self_slim_arms) << 11)
            | (u16::from(self.self_has_custom_skin) << 12)
            | (u16::from(fishing_active) << 13);
        let pd_key = (
            resolution.display_width,
            resolution.display_height,
            resolution.scale_factor,
            mouse_x_px.to_bits(),
            mouse_y_px.to_bits(),
            self.tick_count,
            pd_flags,
            hud.map(|r| r.map(f32::to_bits)),
        );
        {
            let cache = self.caches.paper_doll.borrow();
            if cache.key == Some(pd_key)
                && cache.held.as_ref() == held_opt
                && (0..4).all(|i| {
                    cache.armor[i].as_ref()
                        == self.inventory.slots.get(5 + i).and_then(Option::as_ref)
                })
            {
                return cache.result.clone();
            }
        }
        let anim = PlayerAnimState {
            limb_swing: 0.0,
            limb_swing_amount: 0.0,
            age_in_ticks: self.tick_count as f32,
            body_yaw_deg: atan_x * 20.0,
            head_yaw_deg: atan_x * 40.0,
            head_pitch_deg: -atan_y * 20.0,
            swing_progress: 0.0,
            is_sneaking: false,
            held_item_right: if held_opt.is_some() { 1 } else { 0 },
            aimed_bow: false,
            hurt_flash: false,
        };

        let mut verts = Vec::new();
        let mut indices = Vec::new();
        if !self.is_self_invisible() {
            verts.reserve(256);
            indices.reserve(384);
            let mut p_anim = valkyria_models::mobs::player::PlayerAnimState::from(anim);
            p_anim.slim_arms = self.self_slim_arms;
            p_anim.hidden_skin_parts = (!self.self_skin_parts) & 0x7F;
            valkyria_models::mobs::player::build_player_mesh(
                [0.0, 0.0, 0.0],
                &p_anim,
                &mut verts,
                &mut indices,
            );
            if let Some(pixels) = self.extras.local_mask.as_ref() {
                valkyria_models::cosmetics::extrude_mask(&mut verts,&mut indices,144,pixels,self.extras.skin_depth);
            }
        }

        let paper_doll_skin = Some(if self.self_has_custom_skin {
            EntityBatchTexture::Extra(ExtraEntityTexture::CustomPlayerSkin)
        } else if self.self_slim_arms {
            EntityBatchTexture::Extra(ExtraEntityTexture::Alex)
        } else {
            EntityBatchTexture::Mob(MobTextureKey::Steve)
        });

        let mut lit_batches: Vec<LitEntityBatch> = Vec::new();
        for spec in self.local_armor() {
            let mut no_pool = None;
            Self::push_armor_piece_batch(
                [0.0, 0.0, 0.0],
                &anim,
                &spec,
                ArmorWearerKind::Player,
                false,
                0.0,
                15,
                15,
                [0.0; 4],
                true,
                &mut no_pool,
                &mut lit_batches,
            );
        }
        if let Some(Some(helm)) = self.inventory.slots.get(5) {
            self.append_worn_head_item(
                [0.0, 0.0, 0.0],
                &anim,
                helm,
                15,
                15,
                [0.0; 4],
                &mut lit_batches,
            );
        }
        if let Some(held_st) = held_opt {
            let variant = if held_st.item_id == 346
                && self.has_active_fishing_bobber(self.self_entity_id)
            {
                ThirdPersonItemVariant::FishingRodCast
            } else {
                ThirdPersonItemVariant::Default
            };
            self.append_third_person_held_item_lit(
                ThirdPersonHolder::Player,
                [0.0, 0.0, 0.0],
                &anim,
                held_st,
                variant,
                self.self_slim_arms,
                false,
                false,
                15,
                15,
                None,
                None,
                None,
                None,
                None,
                &mut lit_batches,
            );
        }

        let result = Some(std::sync::Arc::new((
            PaperDollRender {
                feet_x_px: feet_gui_x * gui_scale,
                feet_y_px: feet_gui_y * gui_scale,
                scale_px: model_scale_gui * gui_scale,
                scissor_px: preview_scissor_px(preview_bounds_gui, gui_scale),
                verts,
                indices,
                armor_batches: Vec::new(),
                body_pitch_deg: -atan_y * 20.0,
            },
            paper_doll_skin,
            lit_batches,
        )));
        let mut cache = self.caches.paper_doll.borrow_mut();
        cache.key = Some(pd_key);
        for i in 0..4 {
            cache.armor[i] = self.inventory.slots.get(5 + i).cloned().flatten();
        }
        cache.held = held_opt.cloned();
        cache.result = result.clone();
        result
    }

    /// Builds the live 3D Enchanting Table `ModelBook` render payload for Pass 6b2
    /// (`GuiEnchantment.java:81-137`) when the Enchanting Table GUI is open.
    pub fn build_gui_enchanting_book(
        &self,
        resolution: ScaledResolution,
        partial_ticks: f32,
    ) -> Option<Gui3dBookRender> {
        if resolution.scale_factor == 0
            || self.dead_screen
        {
            return None;
        }
        let gui_scale = resolution.scale_factor as f32;
        let (gui_left, gui_top) = enchanting_origin(resolution);
        let (open, flip) = self.screen.window()?.book_pose(partial_ticks)?;
        let time_ticks = flip * 100.0;
        let mut verts = Vec::new();
        let mut indices = Vec::new();
        build_enchanting_book_mesh([0.0, 0.0, 0.0], time_ticks, open, 0.0, &mut verts, &mut indices);
        if verts.is_empty() || indices.is_empty() {
            return None;
        }
        // Recover raw local `ModelBook` geometry and apply exact `GuiEnchantment.java:102-108` orientation
        let bob_y = 0.1 + (time_ticks * 0.1).sin() * 0.01;
        let m_gui = glam::Mat4::from_rotation_z(std::f32::consts::PI)
            * glam::Mat4::from_rotation_x(20.0_f32.to_radians())
            * glam::Mat4::from_translation(glam::Vec3::new(
                (1.0 - open) * 0.2,
                (1.0 - open) * 0.1,
                (1.0 - open) * 0.25,
            ))
            * glam::Mat4::from_rotation_y((-(1.0 - open) * 90.0 - 90.0).to_radians())
            * glam::Mat4::from_rotation_x(std::f32::consts::PI);
        let delta = m_gui
            * glam::Mat4::from_rotation_z(-80.0_f32.to_radians())
            * glam::Mat4::from_translation(glam::Vec3::new(-0.5, -(0.75 + bob_y), -0.5));
        for v in &mut verts {
            let p = delta.transform_point3(glam::Vec3::from(v.pos));
            let n = delta
                .transform_vector3(glam::Vec3::from(v.normal))
                .normalize_or_zero();
            v.pos = p.to_array();
            v.normal = n.to_array();
        }
        Some(Gui3dBookRender {
            center_x_px: (gui_left + 33) as f32 * gui_scale,
            center_y_px: (gui_top + 31) as f32 * gui_scale,
            scale: gui_scale,
            scissor_px: [
                (gui_left.max(0) as f32 * gui_scale) as u32,
                (gui_top.max(0) as f32 * gui_scale) as u32,
                (176.0 * gui_scale) as u32,
                (166.0 * gui_scale) as u32,
            ],
            verts,
            indices,
        })
    }
}

/// Horse previews use `paper_doll_lit_batches` for the coat, markings and gear.
/// Leave the player vertex and armor buffers empty for this pass.
#[allow(clippy::too_many_arguments)]
pub fn build_horse_paper_doll(
    resolution: ScaledResolution,
    mouse_x_px: f32,
    mouse_y_px: f32,
    age_in_ticks: f32,
    horse_state: &HorseInventoryState,
    ent_opt: Option<&TrackedEntity>,
    ext_opt: Option<&valkyria_entities::living_state::EntityExtendedState>,
    is_ridden: bool,
    fallback_saddled: bool,
    fallback_armor_id: u8,
) -> Option<(PaperDollRender, Option<EntityBatchTexture>, Vec<LitEntityBatch>)> {
    if resolution.scale_factor == 0 || ent_opt.is_some_and(|e| e.invisible) {
        return None;
    }
    let gui_scale = resolution.scale_factor as f32;
    let (gui_left, gui_top) = horse_origin(resolution);
    // Exact `GuiScreenHorseInventory.java:47`:
    // `GuiInventory.drawEntityOnScreen(gui_left + 51, gui_top + 60, 17, gui_left + 51 - mouseX, gui_top + 75 - 50 - mouseY, horseEntity)`
    let feet_gui_x = (gui_left + 51) as f32;
    let feet_gui_y = (gui_top + 60) as f32;
    let model_scale_gui = 17.0f32;
    let eye_offset_gui = 35.0f32; // (gui_top + 60) - 35 = gui_top + 25 = gui_top + 75 - 50
    let preview_bounds_gui = [gui_left + 26, gui_top + 18, 52, 52];

    let (mouse_gui_x, mouse_gui_y) = mouse_to_gui(resolution, mouse_x_px, mouse_y_px)
        .map(|(x, y)| (x as f32, y as f32))
        .unwrap_or((feet_gui_x, feet_gui_y - eye_offset_gui));
    let dx = feet_gui_x - mouse_gui_x;
    let dy = feet_gui_y - eye_offset_gui - mouse_gui_y;
    // GuiInventory.java:80–83 uses the arctangent in radians.
    let atan_x = (dx / 40.0).atan();
    let atan_y = (dy / 40.0).atan();

    let anim = PlayerAnimState {
        limb_swing: 0.0,
        limb_swing_amount: 0.0,
        age_in_ticks,
        body_yaw_deg: atan_x * 20.0,
        head_yaw_deg: atan_x * 40.0,
        head_pitch_deg: -atan_y * 20.0,
        swing_progress: 0.0,
        is_sneaking: false,
        held_item_right: 0,
        aimed_bow: false,
        hurt_flash: false,
    };

    let hm = ext_opt.and_then(|e| e.horse());
    let horse_type = hm
        .map(|h| h.horse_type_id())
        .unwrap_or_else(|| if horse_state.can_wear_armor { 0 } else { 1 });
    let saddled = hm.map(|h| h.is_saddled()).unwrap_or(fallback_saddled);
    let chested = hm
        .map(|h| h.has_chest())
        .unwrap_or(horse_state.has_chest);
    let armor_id = hm.map(|h| h.armor_id()).unwrap_or(fallback_armor_id);
    let flags = HorseVisualFlags {
        saddled,
        chested,
        is_donkey_or_mule: hm
            .map(|h| h.is_donkey_or_mule())
            .unwrap_or(matches!(horse_type, 1 | 2)),
        is_ridden,
        is_baby: ent_opt.is_some_and(|e| e.is_baby),
        horse_type,
        rearing: ext_opt.map(|e| e.horse_rearing_amount(1.0)).unwrap_or(0.0),
        mouth_open: ext_opt.map(|e| e.horse_mouth_openness(1.0)).unwrap_or(0.0),
        eating: ext_opt.map(|e| e.horse_eating_amount(1.0)).unwrap_or(0.0),
        tail_swishing: ext_opt.is_some_and(|e| e.horse_tail_swishing()),
        death_time: 0.0,
    };

    let is_upside_down = ent_opt
        .and_then(|e| e.custom_name.as_deref())
        .or_else(|| ext_opt.and_then(|e| e.custom_name.as_deref()))
        .map(strip_name_formatting)
        .as_deref()
        .is_some_and(is_name_tag_upside_down);
    let ent_height = ent_opt.map(|e| e.height).unwrap_or(1.6);

    let mut lit_batches: Vec<LitEntityBatch> = Vec::with_capacity(3);

    // 1. Horse base coat (plus saddle/bridle/stirrups/reins & donkey/mule side chests)
    let mut mv = Vec::new();
    let mut mi = Vec::new();
    build_horse_mesh_with_flags([0.0, 0.0, 0.0], &anim, &flags, &mut mv, &mut mi);
    if is_upside_down {
        apply_upside_down_transform(&mut mv, [0.0, 0.0, 0.0], ent_height, anim.body_yaw_deg);
    }
    let htex = horse_coat(horse_type, hm.map_or(3, |horse| horse.coat_color()));
    if !mv.is_empty() && !mi.is_empty() {
        lit_batches.push(LitEntityBatch::opaque(
            EntityBatchTexture::Extra(htex),
            mv,
            mi,
            15,
            15,
        ));
    }

    let layers = MobLayers {
        position: [0.; 3],
        flip_height: is_upside_down.then_some(ent_height),
        yaw: anim.body_yaw_deg,
        light: [15; 2],
        preview: true,
    };
    layers.horse_equipment(
        &mut lit_batches, &anim, &flags, hm.map_or(0, |horse| horse.markings()), armor_id, [0.; 4],
    );

    if lit_batches.is_empty() {
        return None;
    }

    Some((
        PaperDollRender {
            feet_x_px: feet_gui_x * gui_scale,
            feet_y_px: feet_gui_y * gui_scale,
            scale_px: model_scale_gui * gui_scale,
            scissor_px: preview_scissor_px(preview_bounds_gui, gui_scale),
            verts: Vec::new(),
            indices: Vec::new(),
            armor_batches: Vec::new(),
            body_pitch_deg: -atan_y * 20.0,
        },
        None,
        lit_batches,
    ))
}
