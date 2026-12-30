//! Assemble live HUD telemetry and compose the cached and interactive overlay layers.
use super::hud_cache::{compute_overlay_hud_cache_key, local_wall_clock_hms, potion_overlay_meta, resource_counts};
use super::merge_cached_batches;
use crate::app_controller::SessionInputState;
use crate::session::{GameSession, SessionScreen};
use valkyria_nbt::ItemStack;
use valkyria_render::{FrameExtras, FrameInput};
use valkyria_ui::ScaledResolution;
use valkyria_ui::overlay_state::{ArmorPieceTelemetry, ModId, PotionTelemetry};
use valkyria_ui::overlay_ui::build_overlay_full_batches;
use valkyria_world::ClientWorld;
use std::sync::Arc;

pub(super) struct OverlayView {
    pub resolution: ScaledResolution,
    pub fps: f32,
    pub delta_secs: f32,
    pub yaw_deg: f32,
    pub screen_open: bool,
    pub effective_reduced_debug: bool,
    pub mouse_down: [bool; 2],
}

impl GameSession {
    pub(super) fn compose_overlay(
        &mut self,
        world: &ClientWorld,
        state: &mut SessionInputState,
        input: &FrameInput,
        view: OverlayView,
        frame: &mut FrameExtras,
    ) {
        let OverlayView {
            resolution, fps, delta_secs, yaw_deg, screen_open, effective_reduced_debug,
            mouse_down: [eff_lmb_down, eff_rmb_down],
        } = view;
        if state.cached_wall_clock_secs == 0.0
            || (self.elapsed_secs - state.cached_wall_clock_secs).abs() >= 0.25
        {
            state.cached_wall_clock_hms = local_wall_clock_hms();
            state.cached_wall_clock_secs = self.elapsed_secs.max(1e-6);
        }
        let (local_hour, local_min, local_sec) = state.cached_wall_clock_hms;
        let profile = state.overlay.store.profile();
        let armor = profile.get(ModId::ArmorStatus);
        let armor_names = ["HELM", "CHEST", "LEGS", "BOOTS"];
        let mut armor_tel: [Option<ArmorPieceTelemetry>; 4] = [None, None, None, None];
        for i in 0..4 {
            if (armor.enabled || self.overlay_open)
                && let Some(st) = &self.inventory.slots[5 + i]
                && let Some(max_u) =
                    valkyria_nbt::combat_and_enchants::item_max_durability(st.item_id)
                && max_u > 0
            {
                let max_d = max_u as i32;
                let rem = (max_d - i32::from(st.damage)).clamp(0, max_d);
                armor_tel[i] = Some(ArmorPieceTelemetry {
                    short_name: armor_names[i],
                    durability_frac: (rem as f32 / max_d as f32).clamp(0.0, 1.0),
                    remaining: rem,
                    max_durability: max_d,
                });
            }
        }
        let f3_axis_active =
            !screen_open && self.f3_debug_open && !effective_reduced_debug;
        let tel = &mut state.overlay_tel_scratch;
        let board=profile.get(ModId::ScoreboardTweaks);
        let revision=state.overlay.state_version;
        let linked=match tel.sidebar_link {
            Some((v,linked)) if v==revision=>linked,
            _=>{
                let linked=ModId::ALL.iter().any(|id|profile.mods.get(id).is_some_and(|c|c.enabled &&
                    c.pin.and_then(|p|p.parent)==Some(ModId::ScoreboardTweaks)));
                tel.sidebar_link=Some((revision,linked));
                linked
            }
        };
        let needs_sidebar=board.enabled && !board.scoreboard.hidden && (self.overlay_open || linked);
        if needs_sidebar {
            let style=valkyria_ui::game_hud::sidebar(board);
            let key=(self.scoreboard.version(),resolution.display_width,resolution.display_height,
                resolution.scale_factor as u32,style);
            if tel.sidebar_key!=Some(key){
                tel.sidebar_key=Some(key);
                tel.sidebar=self.scoreboard.render_sidebar_raw_for_player(&self.username)
                    .map(|(title,lines)|{
                        let mut sb=valkyria_ui::vanilla_hud::ScoreboardData{title,lines};
                        valkyria_ui::game_hud::prepare_scores(&mut sb,style);
                        sb
                    }).filter(|sb|!sb.lines.is_empty());
                tel.sidebar_rect=tel.sidebar.as_ref().and_then(|sb|
                    valkyria_ui::vanilla_hud::sidebar_bounds(resolution,sb,style));
            }
        } else if tel.sidebar_key.take().is_some() {
            tel.sidebar=None;
            tel.sidebar_rect=None;
        }
        use valkyria_ui::details::Field as Detail;
        for (i,id) in [ModId::Fps,ModId::Ping].into_iter().enumerate() {
            let ms=profile.get(id).val(Detail::Refresh);
            if ms==0 || tel.sample_secs[i].is_none_or(|t| self.elapsed_secs<t || (self.elapsed_secs-t)*1000.>=ms as f64) {
                if i==0 {tel.fps=fps;} else {tel.ping_ms=self.local_ping_ms();}
                tel.sample_secs[i]=Some(self.elapsed_secs);
            }
        }
        tel.extra_keys=[false;6];
        let keystrokes = profile.get(ModId::Keystrokes);
        if !screen_open && keystrokes.enabled {
            for (held,key) in tel.extra_keys.iter_mut().zip(&keystrokes.keystrokes.keys) {
                *held=input.is_key_held(key);
            }
        }
        tel.held_id=self.tuning.held_id;
        if (armor.enabled || self.overlay_open) && (armor.val(Detail::Icons)!=0 || armor.val(Detail::Held)!=0) {
            if tel.equipment_tick!=Some(self.tick_count as u64) || tel.held_icon.as_ref().map_or(0, |i|i.item_id as i16)!=tel.held_id {
                tel.armor_icons=std::array::from_fn(|i|self.inventory.slots[5+i].as_ref().map(|st|self.inventory_icon(st,false)));
                tel.held_icon=self.inventory.slots[36+self.inventory.selected_hotbar.min(8) as usize].as_ref().map(|st| self.inventory_icon(st,false));
                tel.equipment_tick=Some(self.tick_count as u64);
            }
        } else { tel.equipment_tick=None; }
        tel.pos_x = self.physics.pos_x;
        tel.pos_y = self.physics.pos_y;
        tel.pos_z = self.physics.pos_z;
        tel.yaw_deg = yaw_deg;
        let data = &mut tel.readings;
        data.connected = true;
        data.gamma = self.gamma_setting.clamp(0., 1.);
        data.singleplayer = self.is_singleplayer;
        data.chat_open = matches!(self.screen, SessionScreen::ChatInput);
        data.debug_open = self.f3_debug_open;
        let custom = profile.get(ModId::CustomText);
        let uses = |token: &str| custom.enabled && custom.template.contains(token);
        data.time = self.time_of_day;
        data.dimension = self.dimension;
        data.health = self.health;
        data.max_health = self.max_health;
        data.absorption = self.absorption_hearts;
        data.food = self.food;
        data.saturation = self.food_saturation;
        let speed = profile.get(ModId::Speed);
        if speed.enabled || self.overlay_open || uses("{speed}") {
            data.motion(
                self.tick_count as u64,
                [
                    self.physics.pos_x - self.physics.prev_pos_x,
                    self.physics.pos_y - self.physics.prev_pos_y,
                    self.physics.pos_z - self.physics.prev_pos_z,
                ],
                speed.val(Detail::SpeedSmooth),
            );
        }
        let frames = profile.get(ModId::FrameTime);
        if frames.enabled || self.overlay_open || uses("{frame}") {
            data.frame(self.elapsed_secs, delta_secs, frames.val(Detail::FrameWindow));
        }
        let coords = profile.get(ModId::Coordinates);
        data.biome = if !effective_reduced_debug
            && (self.overlay_open
                || uses("{biome}")
                || profile.get(ModId::Biome).enabled
                || (coords.enabled && coords.val(Detail::CoordBiome) != 0))
        {
            use valkyria_mesher::smooth_light::SmoothLightSource;
            Some(world.get_biome_id(tel.pos_x.floor() as i32, tel.pos_z.floor() as i32))
        } else {
            None
        };
        if tel.server_host != self.connected_server_host {
            tel.server_host.clear();
            tel.server_host.push_str(&self.connected_server_host);
        }
        if tel.username != self.username {
            tel.username.clear();
            tel.username.push_str(&self.username);
        }
        tel.key_w = !screen_open && input.forward;
        tel.key_a = !screen_open && input.left;
        tel.key_s = !screen_open && input.back;
        tel.key_d = !screen_open && input.right;
        tel.key_space = !screen_open && input.jump;
        tel.key_lmb = !screen_open && eff_lmb_down;
        tel.key_rmb = !screen_open && eff_rmb_down;
        tel.sprinting_vanilla = self.physics.sprinting && !state.overlay.sprint_toggled;
        tel.armor = armor_tel;
        let profile = state.overlay.store.profile();
        let inventory = profile.get(ModId::InventoryHud).enabled || (self.overlay_open && state.overlay.active_mod_settings==Some(ModId::InventoryHud));
        let counter = profile.get(ModId::ItemCounter);
        let selecting = self.overlay_open && state.overlay.active_mod_settings == Some(ModId::ItemCounter);
        // The samples resolve through the live item and block atlases. Rebuild only
        // on a page change, a pack reload or a new tick for a real hotbar.
        let item_page = state.overlay.active_mod_settings.filter(|id|
            matches!(id, ModId::ArmorStatus | ModId::InventoryHud | ModId::Hotbar));
        if self.overlay_open && let Some(id) = item_page.or_else(|| state.overlay_ui.item_card_at(
            &state.overlay, input.mouse_x_px, input.mouse_y_px,
        )) {
            let stamp = (id, if id == ModId::Hotbar { self.tick_count as u64 } else { 0 });
            if self.extras.sample_tick != Some(stamp) {
                tel.preview_for = Some(id);
                let slots = self.inventory.slots.get(36..45).unwrap_or_default();
                if id == ModId::Hotbar && slots.iter().any(Option::is_some) {
                    tel.preview_slots.clear();
                    tel.preview_slots.extend(slots.iter().map(|slot| {
                        slot.as_ref().map(|stack| self.inventory_icon(stack, false)).unwrap_or_default()
                    }));
                    tel.preview_hotbar_live = true;
                } else if self.extras.sample_tick.is_none_or(|(last, _)| last != id) || tel.preview_hotbar_live {
                    tel.prepare_item_sample(id, &counter.hud.counter_items, |item| self.inventory_icon(&ItemStack::new(item, 1, 0), false));
                }
                self.extras.sample_tick = Some(stamp);
            }
        } else {
            self.extras.sample_tick = None;
            tel.preview_for = None;
        }
        let invalidated = self.extras.inventory_tick.is_none();
        // Turning off inventory widgets clears inventory_tick every frame.
        // Sample icons only depend on the atlas and the tracked item list.
        if !self.overlay_open || self.extras.gallery_items_for.is_none() {
            tel.gallery_items.clear();
            self.extras.gallery_items_for = None;
        }
        if self.overlay_open && (state.overlay.mode==valkyria_ui::overlay_state::OverlayMode::Menu
            && state.overlay.active_mod_settings.is_none() || state.overlay.hud_library.is_some())
            && (self.extras.gallery_items_for.as_deref() != Some(counter.hud.counter_items.as_slice())
                || tel.gallery_items.is_empty())
        {
            tel.gallery_items.clear();
            tel.prepare_gallery_items(&counter.hud.counter_items, |id| {
                self.inventory_icon(&ItemStack::new(id, 1, 0), false)
            });
            self.extras.gallery_items_for = Some(counter.hud.counter_items.as_slice().into());
        }
        let icon = |id| self.inventory_icon(&ItemStack::new(id, 1, 0), false);
        // Atlas reloads invalidate UVs even when the selected IDs stay the same.
        if (invalidated || !selecting) && !tel.counter_catalog_icons.is_empty() {
            tel.counter_catalog_icons.clear();
        }
        if selecting {
            state.overlay_ui.populate_counter_page(&state.overlay, tel, icon);
        }
        let tracking = counter.enabled || selecting;
        if invalidated && !tracking {
            // Inventory HUD may consume the invalidation while the counter is disabled.
            tel.counter_ids.clear();
            tel.counter_icons.clear();
        }
        let changed = tracking && tel.counter_ids != counter.hud.counter_items;
        if !inventory && !tracking {
            self.extras.inventory_tick = None;
        } else if self.extras.inventory_tick != Some(self.tick_count) || changed {
            if tracking {
                if invalidated || changed {
                    tel.counter_ids.clone_from(&counter.hud.counter_items);
                    tel.counter_icons = tel.counter_ids.iter().map(|id| {
                        tel.counter_catalog_icons.get(id).cloned().unwrap_or_else(|| icon(*id))
                    }).collect();
                }
                let counts = resource_counts(&self.inventory.slots, &tel.counter_ids);
                if invalidated || changed || counts != tel.resource_counts {
                    tel.resource_counts = counts;
                    tel.inventory_revision = tel.inventory_revision.wrapping_add(1);
                }
            }
            if inventory {
                let slots = self.inventory.slots.iter().skip(9).take(27);
                let mut changed = tel.inventory.len() != slots.len();
                tel.inventory.resize_with(slots.len(), Default::default);
                for (dst, slot) in tel.inventory.iter_mut().zip(slots) {
                    let icon = slot.as_ref().map(|st| self.inventory_icon(st, false)).unwrap_or_default();
                    if *dst != icon {
                        *dst = icon;
                        changed = true;
                    }
                }
                if changed {
                    tel.inventory_revision = tel.inventory_revision.wrapping_add(1);
                }
            }
            self.extras.inventory_tick = Some(self.tick_count);
        }
        // Reuse strings across frames. Potion timers change at tick rate
        // and names only change when an effect is added, removed or moved.
        let mut effect_count = 0;
        if self.overlay_open || profile.get(ModId::PotionEffects).enabled {
            for effect in self.potions.iter() {
                if effect_count == tel.potions.len() {
                    tel.potions.push(PotionTelemetry::default());
                }
                let row = &mut tel.potions[effect_count];
                if row.id != effect.id as u8 || row.name.is_empty() {
                    let (name, rgb) = potion_overlay_meta(effect.id);
                    row.id = effect.id as u8;
                    row.name.clear();
                    row.name.push_str(name);
                    row.color_rgb = rgb;
                }
                row.amplifier = effect.amplifier;
                row.duration_ticks = effect.duration_ticks;
                effect_count += 1;
            }
        }
        tel.potions.truncate(effect_count);
        tel.last_reach_blocks = self.overlay_last_reach_blocks;
        tel.last_reach_age_secs = (self.elapsed_secs - self.overlay_last_reach_secs) as f32;
        tel.combo_count = if self.elapsed_secs - self.overlay_last_reach_secs <= 3.5 {
            self.overlay_combo_count
        } else {
            0
        };
        tel.elapsed_secs = self.elapsed_secs;
        tel.local_hour = local_hour;
        tel.local_min = local_min;
        tel.local_sec = local_sec;
        tel.f3_debug_crosshair_active = f3_axis_active;

        let motion_key = if state.overlay.store.profile().get(ModId::Keystrokes).enabled {
            state.overlay.update_key_motion(tel)
        } else { 0 };
        let mf_ref = state.modern_font.as_deref();
        if self.overlay_open {
            if state.overlay.store.prefs.native_menu && state.overlay.mode==valkyria_ui::overlay_state::OverlayMode::Menu {
                tel.key_w=input.forward;
                tel.key_a=input.left;
                tel.key_s=input.back;
                tel.key_d=input.right;
                tel.key_space=input.jump;
                tel.key_lmb=input.left_mouse_down;
                tel.key_rmb=input.right_mouse_down;
                tel.zoom_held=state.shortcuts.zooming;
            }
            if let Some(req)=valkyria_ui::overlay_ui::avatar_request(&mut state.overlay,self.elapsed_secs) {
                let cape=self.local_skin_uuid().and_then(|id|self.skin_cache.get(id))
                    .and_then(|entry|entry.cape_rgba.as_ref()).map(|(pixels,_,_)|pixels.as_slice());
                if let Some(upload)=state.avatar_preview.frame(req,self.extras.local_pixels.as_deref(),self.self_slim_arms,cape,&mut tel.avatar){
                    self.pending_keyed_ui_icon_uploads.push(upload);
                }
            }
            state.world_preview.prepare(&mut state.overlay,tel,&self.block_atlas,&self.item_atlas);
            tel.profile_skin = self.profile_icon();
            tel.chat_options=Some([self.chat_scale,self.chat_width,self.chat_height_focused,self.chat_height_unfocused]);
            // Only use the retained screen layer when it has the same draw
            // order as the overlay. Inventory dolls and popups stay on top.
            if frame.screen_batches.is_none() && frame.screen_batches_cached.is_none()
                && frame.post_doll_batches.is_none() && !self.screen.is_open() && !self.has_modal_screen()
                && let Some(cached) = valkyria_ui::overlay_ui::build_retained_catalog(
                    &mut state.overlay, &mut state.overlay_ui, tel, resolution,
                    [input.mouse_x_px, input.mouse_y_px], mf_ref,
                )
            {
                frame.screen_batches_cached = Some(cached);
            } else {
                let combined = build_overlay_full_batches(
                    &mut state.overlay, &mut state.overlay_ui, tel, resolution,
                    input.mouse_x_px, input.mouse_y_px, mf_ref,
                );
                if let Some(existing_post) = frame.post_doll_batches.as_mut() {
                    for (tex, list) in combined.batches {
                        existing_post.push(tex, list);
                    }
                } else {
                    frame.post_doll_batches = Some(combined);
                }
            }
        } else {
            let (l_cps, r_cps) = state.overlay.prune_clicks(self.elapsed_secs);
            let hud_key = compute_overlay_hud_cache_key(&state.overlay, tel, resolution, l_cps, r_cps)
                ^ motion_key
                ^ tel.inventory_revision.rotate_left(21);
            if state.overlay_hud_cache_key != hud_key || state.overlay_hud_cached.is_none() {
                let built =
                    state.gameplay_hud.build(&mut state.overlay, tel, resolution, state.modern_font.as_ref());
                state.overlay_hud_cache_key = hud_key;
                state.overlay_hud_cache_ver =
                    state.overlay_hud_cache_ver.wrapping_add(1).max(1);
                state.overlay_hud_cached = Some(Arc::new(built));
            }
            if let Some(ref hud_arc) = state.overlay_hud_cached {
                let hud_ver = state.overlay_hud_cache_ver;
                if let Some((base_ver, base_arc)) = frame.overlay_cached.take() {
                    let m_key = (base_ver, hud_ver);
                    if state.overlay_merged_key != Some(m_key)
                        || state.overlay_merged_batches.is_none()
                    {
                        let mut merged = (*base_arc).clone();
                        merge_cached_batches(&mut merged, hud_arc);
                        state.overlay_merged_key = Some(m_key);
                        state.overlay_merged_ver =
                            state.overlay_merged_ver.wrapping_add(1).max(1);
                        state.overlay_merged_batches = Some(Arc::new(merged));
                    }
                    if let Some(ref m_arc) = state.overlay_merged_batches {
                        frame.overlay_cached = Some((
                            (state.overlay_merged_ver & 0x1FFF_FFFF_FFFF_FFFF)
                                | (0b101u64 << 61),
                            Arc::clone(m_arc),
                        ));
                    }
                } else {
                    frame.overlay_cached = Some((
                        (hud_ver & 0x1FFF_FFFF_FFFF_FFFF) | (0b100u64 << 61),
                        Arc::clone(hud_arc),
                    ));
                }
            }
        }
    }
}
