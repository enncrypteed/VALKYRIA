//! Pre-HUD tints, inventory effects and cached health, hotbar and chat display.

mod chat;
mod debug;
mod overlays;
mod spectator;
pub(super) use spectator::SpectatorMenu;

use crate::session::SessionScreen;
use crate::item_icons::{stack_has_glint, to_hotbar_slot};
use crate::session::GameSession;
use crate::session::render_items::leather_dye_rgb;
use valkyria_core::BlockPos;
use valkyria_entities::EntityKind;
use valkyria_ui::screens::ActiveEffectCard;
use valkyria_ui::tab_and_overlays::{
    ExtendedScreenTintOverlay, build_extended_screen_tints_ex, sleep_overlay_alpha, update_vignette_brightness,
};
use valkyria_ui::{
    ChatMessage as UiChatMsg, HotbarSlot, ScaledResolution, ScoreboardData, ScreenDrawBatches,
    VanillaHudState,
};
use valkyria_world::{ClientWorld, blocks};
use std::sync::Arc;

impl GameSession {
    fn show_crosshair(
        &self,
        world: Option<&ClientWorld>,
        show_debug: bool,
        reduced_debug: bool,
        pointed_entity: Option<i32>,
        hit_block: Option<BlockPos>,
    ) -> bool {
        let full_debug = show_debug && !self.server_reduced_debug && !reduced_debug;
        if self.any_screen_open() || self.overlay_hide_vanilla_crosshair || full_debug {
            return false;
        }
        // Spectators need an entity or a block with an inventory under the cursor.
        if self.gamemode != 3 || pointed_entity.is_some() {
            return true;
        }
        world.zip(hit_block).is_some_and(|(world, pos)| {
            matches!(
                blocks::block_id(world.get_block(pos.x, pos.y, pos.z)),
                54 | 146 | 61 | 62 | 23 | 158 | 154 | 117 | 138
            )
        })
    }

    /// Builds pre-HUD fullscreen overlays (vignette, pumpkin blur, nether portal swirl, sleep darken)
    /// so they draw strictly *under* the hotbar, hearts, and crosshair.
    ///
    /// Note: Fire and underwater overlays are rendered in Pass 5 as authentic 3D first-person quads,
    /// and damage feedback uses camera roll (`hurt_camera_matrix`) + heart blink — NO fake 2D bars!
    #[cfg(test)]
    pub fn build_pre_hud_batches(
        &self,
        world: &ClientWorld,
        resolution: ScaledResolution,
        eye_pos: [f64; 3],
        partial_ticks: f32,
    ) -> Option<ScreenDrawBatches> {
        let eye_brightness = if self.fancy_clouds {
            self.player_eye_light_brightness(world, eye_pos)
        } else {
            1.0
        };
        self.build_pre_hud_batches_with_eye_brightness(resolution, eye_brightness, partial_ticks)
    }

    pub(super) fn build_pre_hud_batches_with_eye_brightness(
        &self,
        resolution: ScaledResolution,
        eye_brightness: f32,
        partial_ticks: f32,
    ) -> Option<ScreenDrawBatches> {
        let wearing_pumpkin = self.camera_fx.third_person_mode == 0
            && self
                .inventory
                .slots
                .get(5)
                .and_then(|s| s.as_ref())
                .is_some_and(|s| s.item_id == 86);
        let sleep_alpha = sleep_overlay_alpha(i32::from(self.sleep_ticks));
        // Exact vanilla `GuiIngame.java:109-114`: hide Nether portal overlay while Nausea (`Potion.confusion`, ID 9) is active!
        let portal_alpha = if self.potions.has_effect(9) {
            0.0
        } else {
            (self.prev_time_in_portal + (self.time_in_portal - self.prev_time_in_portal) * partial_ticks)
                .clamp(0.0, 1.0)
        };
        // Vanilla `GuiIngame.java:162` (`Minecraft.isFancyGraphicsEnabled()`):
        // vignette (darkness + world-border red warning) renders only on Fancy graphics at full opacity!
        let (vignette_alpha, border_warning) = if self.fancy_clouds {
            let next_vignette = update_vignette_brightness(self.prev_vignette_brightness, eye_brightness);
            let smoothed_vignette =
                self.prev_vignette_brightness + (next_vignette - self.prev_vignette_brightness) * partial_ticks;
            let bw = self.compute_world_border_warning();
            // ui.wgsl rejects every textured fragment with final alpha
            // <= 0.004. The mask is unorm, and each corner has the same
            // tint. Below one alpha step, even an all-white custom mask
            // cannot contribute. Retain the live fade state for re-entry.
            const INVISIBLE: f32 = 1.0 / 255.0;
            if bw > 0.0 {
                // A warning always replaces darkness, even a fading one.
                (0.0, if bw <= INVISIBLE { 0.0 } else { bw })
            } else if smoothed_vignette <= INVISIBLE {
                (0.0, 0.0)
            } else {
                (smoothed_vignette.clamp(0.0, 1.0), 0.0)
            }
        } else {
            (0.0, 0.0)
        };
        if !wearing_pumpkin
            && sleep_alpha <= 0.0
            && portal_alpha <= 0.0
            && vignette_alpha <= 0.0
            && border_warning <= 0.0
        {
            return None;
        }
        let tint = ExtendedScreenTintOverlay {
            on_fire: false,
            underwater: false,
            hurt_alpha: 0.0,
            portal_alpha,
            pumpkin_blur: wearing_pumpkin,
            vignette_alpha,
            sleep_alpha,
        };
        let portal_uv = if portal_alpha > 0.0 {
            let portal_tile = self.block_atlas.get("portal");
            Some([portal_tile.u0, portal_tile.v0, portal_tile.u1, portal_tile.v1])
        } else {
            None
        };
        let tints = build_extended_screen_tints_ex(resolution, &tint, portal_uv, border_warning);
        if tints.batches.is_empty() { None } else { Some(tints) }
    }

    /// Version-cached wrapper around [`Self::build_vanilla_hud_state_ex`] returning
    /// `(hud_version, Arc<VanillaHudState>)` with zero String/Vec allocations on steady frames.
    pub fn build_vanilla_hud_state_cached(
        &self,
        resolution: ScaledResolution,
        world: Option<&ClientWorld>,
        partial_ticks: f32,
        show_debug: bool,
        reduced_debug: bool,
        pointed_entity: Option<i32>,
        hit_block: Option<BlockPos>,
    ) -> (u64, Arc<VanillaHudState>) {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mix_u64 = |h: &mut u64, v: u64| {
            *h ^= v;
            *h = h.wrapping_mul(0x0000_0100_0000_01b3);
        };
        let mix_bytes = |h: &mut u64, bytes: &[u8]| {
            for &b in bytes {
                *h ^= u64::from(b);
                *h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
            mix_u64(h, 0xff);
        };

        let show_survival = self.gamemode == 0 || self.gamemode == 2;
        let chat_open = matches!(self.screen, SessionScreen::ChatInput) || self.sleeping || self.extras.chat_tools.peek;
        let show_crosshair = self.show_crosshair(world, show_debug, reduced_debug, pointed_entity, hit_block);

        mix_u64(&mut h, u64::from(self.health.to_bits()));
        mix_u64(&mut h, u64::from(self.max_health.to_bits()));
        mix_u64(&mut h, self.food as u64);
        mix_u64(&mut h, self.inventory.armor_points() as u64);
        mix_u64(&mut h, u64::from(self.xp_bar.to_bits()));
        mix_u64(&mut h, self.xp_level as u64);
        mix_u64(&mut h, self.inventory.selected_hotbar as u64);
        if let Some(v) = self.tuning.sidebar {
            mix_u64(&mut h, u64::from_le_bytes([v.x,v.y,v.size,v.gap,v.alpha,v.title_alpha,v.title as u8,v.auto as u8 | ((v.compact as u8)<<1)]));
            if let Some([x,y])=v.pos {mix_u64(&mut h,x.to_bits() as u64);mix_u64(&mut h,y.to_bits() as u64);}

        }
        mix_u64(
            &mut h,
            u64::from(self.tuning.chat_gap) * 256 + u64::from(self.tuning.chat_bg.unwrap_or(255)),
        );
        if let Some(style) = self.tuning.hotbar {
            let [r, g, b] = style.edge;
            mix_u64(
                &mut h,
                u64::from_le_bytes([r, g, b, style.size, style.gap, style.border, 0, 0]),
            );
            mix_u64(&mut h, u32::from_le_bytes(style.background) as u64);
            let [r, g, b] = style.accent;
            mix_u64(
                &mut h,
                (u32::from_le_bytes([r, g, b, 1]) as u64) << 16 | style.selector as u64,
            );
        }
        mix_u64(
            &mut h,
            u64::from(show_crosshair)
                | (u64::from(show_survival) << 1)
                | (u64::from(self.gamemode == 3) << 2)
                | (u64::from(self.eye_in_water) << 3)
                | (u64::from(self.potions.has_effect(19)) << 4)
                | (u64::from(self.potions.has_effect(20)) << 5)
                | (u64::from(self.is_hardcore) << 6)
                | (u64::from(self.potions.has_effect(17)) << 7)
                | (u64::from(self.heart_blinking) << 8)
                | (u64::from(self.potions.has_effect(10)) << 9)
                | (u64::from(self.riding.is_riding()) << 10)
                | (u64::from(chat_open) << 11)
                | (u64::from(self.chat_colors) << 12),
        );
        mix_u64(&mut h, self.air_ticks as u64);
        mix_u64(&mut h, u64::from(self.absorption_hearts.to_bits()));
        mix_u64(&mut h, self.last_player_health_int as u64);
        mix_u64(&mut h, u64::from(self.food_saturation.to_bits()));

        // Hotbar 9 slots (visual fields: id, count, damage, glint, dye, skull/banner NBT, quantized pop)
        for (i, slot_opt) in self.inventory.hotbar_slots().iter().enumerate() {
            if let Some(st) = slot_opt {
                mix_u64(
                    &mut h,
                    (st.item_id as u16 as u64) | ((st.count as u64) << 16) | ((st.damage as u16 as u64) << 32),
                );
                mix_u64(&mut h, u64::from(stack_has_glint(st)));
                if let Some(rgb) = leather_dye_rgb(st) {
                    mix_u64(&mut h, u64::from(rgb));
                }
                if let Some(ref nbt) = st.nbt {
                    mix_u64(&mut h, nbt.entries().len() as u64);
                    // Sample tag keys for fast change detection on custom skulls/banners/potions
                    for (k, _) in nbt.entries() {
                        mix_bytes(&mut h, k.as_bytes());
                    }
                }
                let pop_t = self.hotbar_pop_ticks[i];
                if pop_t > 0 {
                    // Quantize pop animation to 4 steps per tick (80 Hz) so 0.25s pop stays
                    // butter-smooth without triggering 1,600 HUD rebuilds/sec!
                    let pop_q = ((f32::from(pop_t) - partial_ticks).max(0.0) * 4.0).round() as u64;
                    mix_u64(&mut h, pop_q.wrapping_add(1));
                }
            } else {
                mix_u64(&mut h, 0);
            }
        }

        // Boss bar (EnderDragon 63 / Wither 64) — O(1) skip when no boss exists!
        if self.entities.boss_count() > 0 {
            for (_, ent) in self.entities.iter() {
                if let EntityKind::Mob(mob_id @ (63 | 64)) = ent.kind {
                    let hp = self
                        .extended_entities
                        .health(ent.id)
                        .unwrap_or(if mob_id == 63 { 200.0 } else { 300.0 });
                    mix_u64(&mut h, (ent.id as u64) ^ (u64::from(mob_id) << 32));
                    mix_u64(&mut h, u64::from(hp.to_bits()));
                    if let Some(ref cn) = ent.custom_name {
                        mix_bytes(&mut h, cn.as_bytes());
                    }
                    break;
                }
            }
        }

        // Riding horse/pig bars
        let mut has_mount_health = false;
        if let Some(mount_id) = self.riding.mounted_vehicle_id()
            && let Some(ent) = self.entities.get(mount_id)
        {
            match ent.kind {
                EntityKind::Mob(100) => {
                    has_mount_health = true;
                    mix_u64(&mut h, 100);
                    mix_u64(&mut h, u64::from(self.riding.horse_jump_bar_progress().to_bits()));
                    let hp = self.extended_entities.health(ent.id).unwrap_or(20.0);
                    let max_hp = self.entity_max_health.get(&ent.id).copied().unwrap_or(20.0);
                    mix_u64(&mut h, u64::from(hp.to_bits()));
                    mix_u64(&mut h, u64::from(max_hp.to_bits()));
                }
                EntityKind::Mob(90) => {
                    has_mount_health = true;
                    mix_u64(&mut h, 90);
                    let hp = self.extended_entities.health(ent.id).unwrap_or(10.0);
                    let max_hp = self.entity_max_health.get(&ent.id).copied().unwrap_or(10.0);
                    mix_u64(&mut h, u64::from(hp.to_bits()));
                    mix_u64(&mut h, u64::from(max_hp.to_bits()));
                }
                _ => {}
            }
        }

        // Only hash `tick_count` (`update_counter`) when survival hearts/food are actually animated!
        let health_int = if self.health.is_finite() {
            self.health.clamp(0.0, self.max_health.max(1.0)).ceil() as i32
        } else {
            0
        };
        let needs_uc = show_survival
            && (health_int <= 4
                || self.potions.has_effect(10)
                || (!self.riding.is_riding()
                    && !has_mount_health
                    && self.food_saturation.is_finite()
                    && self.food_saturation <= 0.0));
        if needs_uc {
            mix_u64(&mut h, self.tick_count);
        }

        // O(1) Scoreboard version + viewer name
        mix_u64(&mut h, self.scoreboard.version());
        mix_u64(
            &mut h,
            u64::from(self.overlay_hide_scoreboard_numbers) | (u64::from(self.overlay_hide_scoreboard) << 1),
        );
        mix_bytes(&mut h, self.username.as_bytes());

        // O(1) Chat visual cache key + chat settings
        mix_u64(&mut h,self.tuning.editing as u64);
        if let Some([x,y])=self.tuning.chat.and_then(|c|c.position){mix_u64(&mut h,x.to_bits() as u64);mix_u64(&mut h,y.to_bits() as u64);}
        mix_u64(&mut h, u64::from(self.chat_visibility));
        mix_u64(&mut h, u64::from(self.chat_opacity.to_bits()));
        mix_u64(&mut h, u64::from(self.tuning.chat.map_or(self.chat_scale,|c|c.scale).to_bits()));
        mix_u64(&mut h, u64::from(self.tuning.chat.map_or(self.chat_width,|c|c.width).to_bits()));
        mix_u64(&mut h, u64::from(self.tuning.chat.map_or(self.chat_height_focused,|c|c.open).to_bits()));
        mix_u64(&mut h, u64::from(self.tuning.chat.map_or(self.chat_height_unfocused,|c|c.closed).to_bits()));
        let max_chat_lines = if chat_open {
            0
        } else {
            let chat_h_px = valkyria_ui::vanilla_hud::calculate_chatbox_height(self.tuning.chat.map_or(self.chat_height_unfocused,|c|c.closed));
            (chat_h_px / (9 + self.tuning.chat_gap as i32)).max(1) as usize
        };
        let (chat_ver, chat_vis_or_scroll, chat_fade_tick) =
            self.chat.visual_cache_key(self.tick_count, chat_open, max_chat_lines);
        mix_u64(&mut h, chat_ver);
        let tools=&self.extras.chat_tools;
        mix_u64(&mut h,tools.heads as u64);
        if chat_open {
            mix_u64(&mut h,tools.position(self.elapsed_secs,self.chat.scroll_pos()).to_bits() as u64);
            mix_u64(&mut h,tools.matched.map_or(0,|i|i as u64+1));
        } else {
            let (amount,lines)=tools.arrival(self.elapsed_secs,self.chat.version());
            mix_u64(&mut h,amount.to_bits() as u64);
            mix_u64(&mut h,lines as u64);
        }
        mix_u64(&mut h, u64::from(self.pause_layout.private_mode()));
        if chat_open {
            mix_u64(&mut h, self.extras.selection.key());
        }
        mix_u64(&mut h, chat_vis_or_scroll as u64);
        mix_u64(&mut h, chat_fade_tick);

        if h == 0 {
            h = 1;
        }

        let animate=!self.extras.reduce_motion && !self.tuning.editing;
        mix_u64(&mut h,u64::from(animate));
        let mut cache = self.caches.hud_state.borrow_mut();
        if cache.key_hash == h && let Some(previous) = cache.state.as_ref() {
            if let Some((motion, changed)) = previous.next_hud_motion(self.elapsed_secs, resolution) {
                Arc::make_mut(cache.state.as_mut().unwrap()).motion = motion;
                if changed {
                    cache.version = cache.version.wrapping_add(1).max(1);
                }
            }
            return (cache.version, Arc::clone(cache.state.as_ref().unwrap()));
        }

        let mut hud = self.build_vanilla_hud_state_ex(
            world,
            partial_ticks,
            show_debug,
            reduced_debug,
            pointed_entity,
            hit_block,
        );
        if animate && let Some(last)=cache.state.as_deref() {
            hud.motion=valkyria_ui::vanilla_hud::HudMotion::between(last,&hud,self.elapsed_secs);
        }
        let arc = Arc::new(hud);
        cache.key_hash = h;
        cache.version = cache.version.wrapping_add(1).max(1);
        cache.state = Some(Arc::clone(&arc));
        (cache.version, arc)
    }

    pub fn build_vanilla_hud_state_ex(
        &self,
        world: Option<&ClientWorld>,
        partial_ticks: f32,
        show_debug: bool,
        reduced_debug: bool,
        pointed_entity: Option<i32>,
        hit_block: Option<BlockPos>,
    ) -> VanillaHudState {
        let mut hotbar = [HotbarSlot::default(); 9];
        for (i, slot_opt) in self.inventory.hotbar_slots().iter().enumerate() {
            if let Some(stack) = slot_opt {
                let mut hs = to_hotbar_slot(stack, &self.block_atlas, &self.item_atlas, Some(&self.block_icon_atlas));
                if let Some(uv) = self.head_uv(stack) {
                    hs.atlas_kind = 2;
                    hs.uv = Some(uv);
                }
                if self.hotbar_pop_ticks[i] > 0 {
                    hs.pop_anim = (f32::from(self.hotbar_pop_ticks[i]) - partial_ticks).max(0.0);
                }
                hotbar[i] = hs;
            }
        }

        let mut boss_name: Option<String> = None;
        let mut boss_health_frac = 1.0f32;
        if self.entities.boss_count() > 0 {
            for (_, ent) in self.entities.iter() {
                if let EntityKind::Mob(mob_id @ (63 | 64)) = ent.kind {
                    let max_hp = if mob_id == 63 { 200.0 } else { 300.0 };
                    let hp = self.extended_entities.health(ent.id).unwrap_or(max_hp);
                    boss_name = Some(ent.custom_name.clone().unwrap_or_else(|| {
                        if mob_id == 63 {
                            "Ender Dragon".to_owned()
                        } else {
                            "Wither".to_owned()
                        }
                    }));
                    boss_health_frac = (hp / max_hp).clamp(0.0, 1.0);
                    break;
                }
            }
        }
        // Exact vanilla 1.8.9 `GuiIngame.java:200`: while riding a Horse (`EntityKind::Mob(100)`),
        // the Horse Jump Bar ALWAYS replaces the XP bar (showing 0.0 when not charging instead of flashing!).
        let riding_horse = self
            .riding
            .mounted_vehicle_id()
            .and_then(|mount_id| self.entities.get(mount_id))
            .is_some_and(|ent| matches!(ent.kind, EntityKind::Mob(100)));
        let horse_jump_bar = if self.riding.is_riding() && riding_horse {
            Some(self.riding.horse_jump_bar_progress())
        } else {
            None
        };

        let (mount_health, mount_max_health) = self
            .riding
            .mounted_vehicle_id()
            .and_then(|mount_id| self.entities.get(mount_id))
            .and_then(|ent| match ent.kind {
                EntityKind::Mob(100) => {
                    let hp = self.extended_entities.health(ent.id).unwrap_or(20.0);
                    let max_hp = self
                        .entity_max_health
                        .get(&ent.id)
                        .copied()
                        .unwrap_or_else(|| 20.0_f32.max(hp));
                    Some((Some(hp), max_hp.max(hp)))
                }
                EntityKind::Mob(90) => {
                    let hp = self.extended_entities.health(ent.id).unwrap_or(10.0);
                    let max_hp = self.entity_max_health.get(&ent.id).copied().unwrap_or(10.0);
                    Some((Some(hp), max_hp.max(hp)))
                }
                _ => None,
            })
            .unwrap_or((None, 20.0));
        let chat_open = matches!(self.screen, SessionScreen::ChatInput) || self.sleeping || self.extras.chat_tools.peek;

        let show_crosshair = self.show_crosshair(world, show_debug, reduced_debug, pointed_entity, hit_block);

        let mut hud = VanillaHudState {
            health: self.health,
            max_health: self.max_health,
            food_level: self.food.clamp(0, 20) as u32,
            armor: self.inventory.armor_points() as u32,
            xp_progress: self.xp_bar,
            xp_level: self.xp_level.max(0) as u32,
            selected_slot: self.inventory.selected_hotbar,
            custom_hotbar: self.tuning.hotbar,
            sidebar_style: self.tuning.sidebar,
            chat_bg: self.tuning.chat_bg,
            chat_layout: self.tuning.chat,
            chat_gap: self.tuning.chat_gap,
            hotbar,
            show_crosshair,
            show_survival_bars: self.gamemode == 0 || self.gamemode == 2,
            is_spectator: self.gamemode == 3,
            underwater: self.eye_in_water,
            air_ticks: self.air_ticks,
            air: self.air_ticks,
            is_poisoned: self.potions.has_effect(19),
            is_withered: self.potions.has_effect(20),
            is_hardcore: self.is_hardcore,
            is_hunger_effect: self.potions.has_effect(17),
            // Exact GuiIngame.java:506: read authoritative DataWatcher index 17 (`absorption_hearts`) directly,
            // so absorption hearts visibly deplete when taking damage while Absorption potion effect is still active.
            absorption: self.absorption_hearts,
            boss_name,
            boss_health_frac,
            horse_jump_bar,
            update_counter: self.tick_count as i32,
            heart_blinking: self.heart_blinking,
            last_player_health: self.last_player_health_int,
            is_regenerating: self.potions.has_effect(10),
            food_saturation: self.food_saturation,
            mount_health,
            mount_max_health,
            riding_vehicle: self.riding.is_riding(),
            chat_open,
            chat_opacity: self.chat_opacity,
            chat_scroll_pos: if chat_open { self.chat.scroll_pos() } else { 0 },
            chat_total_lines: self.chat.len(),
            chat_is_scrolled: self.chat.has_unread_while_scrolled(),
            chat_highlights: if chat_open {
                self.extras.selection.highlights(&self.chat, self.chat_colors)
            } else {
                Vec::new()
            },
            chat_visibility: if self.tuning.editing {2}else{self.chat_visibility},
            chat_colors: self.chat_colors,
            chat_scale: self.tuning.chat.map_or(self.chat_scale,|c|c.scale),
            chat_width: self.tuning.chat.map_or(self.chat_width,|c|c.width),
            chat_height_focused: self.tuning.chat.map_or(self.chat_height_focused,|c|c.open),
            chat_height_unfocused: self.tuning.chat.map_or(self.chat_height_unfocused,|c|c.closed),
            ..VanillaHudState::default()
        };

        if !self.tuning.editing && !self.overlay_hide_scoreboard
            && let Some((title, lines)) = self.scoreboard.render_sidebar_raw_for_player(&self.username)
        {
            hud.scoreboard = ScoreboardData { title, lines };
            if let Some(style)=self.tuning.sidebar {valkyria_ui::game_hud::prepare_scores(&mut hud.scoreboard,style);}
            else if self.overlay_hide_scoreboard_numbers {
                for line in &mut hud.scoreboard.lines {if let Some(i)=line.rfind('\t'){line.truncate(i);}}
            }
        }

        let tools=&self.extras.chat_tools;
        hud.group_chat_heads=tools.heads!=2;
        if chat_open {
            let position=tools.position(self.elapsed_secs,self.chat.scroll_pos());
            hud.chat_scroll_pos=position.floor() as usize;
            hud.chat_scroll_fraction=position.fract();
            hud.chat_match=tools.matched;
        } else {
            (hud.chat_enter,hud.chat_added)=tools.arrival(self.elapsed_secs,self.chat.version());
        }
        // When `chat_open`, pass the FULL oldest-first history so `draw_vanilla_chat` slices by
        // `chat_scroll_pos` ONCE (never double-slicing!) and positions the vanilla scrollbar accurately.
        if chat_open {
            hud.chat_lines = self
                .chat
                .messages()
                .iter()
                .rev()
                .map(|m| {
                    if tools.heads!=0 {hud.chat_heads.push(m.player_head);}
                    hud.chat_wings.push(m.client_wing && !self.pause_layout.private_mode());
                    UiChatMsg { text:m.formatted_text().to_owned(),age_secs:0. }
                })
                .collect();
        } else {
            let chat_h_px = valkyria_ui::vanilla_hud::calculate_chatbox_height(self.tuning.chat.map_or(self.chat_height_unfocused,|c|c.closed));
            let max_chat_lines = (chat_h_px / (9 + self.tuning.chat_gap as i32)).max(1) as usize;
            hud.chat_lines = self
                .chat
                .visible_messages(self.tick_count, false, max_chat_lines)
                .into_iter()
                .rev()
                .map(|m| {
                    if tools.heads!=0 {hud.chat_heads.push(m.message.player_head);}
                    hud.chat_wings.push(m.message.client_wing && !self.pause_layout.private_mode());
                    UiChatMsg {
                        text:m.message.formatted_text().to_owned(),
                        age_secs:(self.tick_count.saturating_sub(m.message.received_tick)) as f32/20.,
                    }
                })
                .collect();
        }

        hud
    }

    pub(super) fn active_potion_cards(&self) -> Vec<ActiveEffectCard> {
        self.potions
            .iter()
            .map(|e| ActiveEffectCard {
                effect_id: e.id,
                name: match e.id {
                    1 => "Speed",
                    2 => "Slowness",
                    3 => "Haste",
                    4 => "Mining Fatigue",
                    5 => "Strength",
                    6 => "Instant Health",
                    7 => "Instant Damage",
                    8 => "Jump Boost",
                    9 => "Nausea",
                    10 => "Regeneration",
                    11 => "Resistance",
                    12 => "Fire Resistance",
                    13 => "Water Breathing",
                    14 => "Invisibility",
                    15 => "Blindness",
                    16 => "Night Vision",
                    17 => "Hunger",
                    18 => "Weakness",
                    19 => "Poison",
                    20 => "Wither",
                    21 => "Health Boost",
                    22 => "Absorption",
                    23 => "Saturation",
                    _ => "Effect",
                }
                .to_owned(),
                amplifier: e.amplifier,
                duration_ticks: if e.is_duration_max { 32767 } else { e.duration_ticks },
                icon_index: None,
            })
            .collect()
    }
}
