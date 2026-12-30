//! The four item screens keep independent versions, but compare the same
//! viewport, pointer, slot and cursor inputs before reusing a draw list.
use super::*;
use valkyria_nbt::ItemStack;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Inventory,
    Creative {
        tab: CreativeTab,
        scroll: u32,
        focused: bool,
        blink: bool,
    },
    Chest {
        rows: u8,
    },
    Crafting,
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::session) struct ContainerKey {
    page: Page,
    viewport: [u32; 3],
    mouse: [u32; 2],
    unicode: bool,
    advanced: bool,
    tooltip_scroll: u64,
}

#[derive(Default)]
pub(in crate::session) struct CachedContainerScreen {
    pub(in crate::session) key: Option<ContainerKey>,
    obfuscated_tick: Option<u32>,
    text: String,
    version: u64,
    slots: Vec<Option<ItemStack>>,
    cursor: Option<ItemStack>,
    potions: Vec<(u8, u8, i32)>,
    batches: Option<Arc<ScreenDrawBatches>>,
    post_doll: Option<ScreenDrawBatches>,
}

impl Page {
    fn animated_text(self, text: &str) -> bool {
        text.contains("§k") || (self != Self::Inventory && text.contains("§K"))
    }

    fn animated_item(self, item: &SlotItem) -> bool {
        self.animated_text(&item.display_name)
            || item.lore.iter().any(|line| self.animated_text(line))
            || (matches!(self, Self::Inventory | Self::Chest { .. })
                && item
                    .count_override
                    .as_deref()
                    .is_some_and(|text| self.animated_text(text)))
    }
}

impl GameSession {
    pub(super) fn screen_icons(&self, slots: &[Option<ItemStack>]) -> Vec<SlotItem> {
        slots
            .iter()
            .map(|slot| {
                slot.as_ref()
                    .map(|stack| self.inventory_icon(stack, self.advanced_tooltips))
                    .unwrap_or_default()
            })
            .collect()
    }

    pub(super) fn cached_container(
        &self,
        resolution: ScaledResolution,
        mouse_x: f32,
        mouse_y: f32,
    ) -> Option<((u64, Arc<ScreenDrawBatches>), Option<ScreenDrawBatches>)> {
        let player_slots = self.inventory.slots.as_slice();
        let (page, store, slots, text, version_tag) = match &self.screen {
            SessionScreen::Inventory => (
                Page::Inventory,
                &self.caches.inventory_screen,
                player_slots,
                "",
                1u64,
            ),
            SessionScreen::Creative => {
                let creative = &self.creative_state;
                let focused = creative.search_focused && creative.active_tab == CreativeTab::Search;
                let blink = focused
                    && (!self.elapsed_secs.is_finite()
                        || ((self.elapsed_secs.abs() / 0.3) as u64).is_multiple_of(2));
                let page = Page::Creative {
                    tab: creative.active_tab,
                    scroll: creative.scroll_ratio.to_bits(),
                    focused,
                    blink,
                };
                (
                    page,
                    &self.caches.creative_screen,
                    player_slots,
                    creative.search_query.as_str(),
                    4,
                )
            }
            SessionScreen::Window(window) => {
                let slots = window.container.slots.as_slice();
                match window.kind {
                    WindowKind::Chest => (
                        Page::Chest {
                            rows: window.chest_rows(),
                        },
                        &self.caches.chest_screen,
                        slots,
                        window.container.title.as_str(),
                        2,
                    ),
                    WindowKind::Crafting => (Page::Crafting, &self.caches.crafting_screen, slots, "", 6),
                    _ => return None,
                }
            }
            _ => return None,
        };
        let key = ContainerKey {
            page,
            viewport: [
                resolution.display_width,
                resolution.display_height,
                resolution.scale_factor,
            ],
            mouse: [mouse_x.to_bits(), mouse_y.to_bits()],
            unicode: valkyria_ui::quad::force_unicode_font(),
            advanced: self.advanced_tooltips,
            tooltip_scroll: self.extras.tooltip_scroll_rev,
        };
        let tick = valkyria_ui::quad::obfuscation_tick();
        let potions = || {
            self.potions.iter().map(|effect| {
                let duration = if effect.is_duration_max {
                    32767
                } else {
                    effect.duration_ticks
                };
                (effect.id, effect.amplifier, duration)
            })
        };
        let show_potions = matches!(page, Page::Inventory | Page::Creative { .. });
        {
            let cache = store.borrow();
            if cache.key == Some(key)
                && cache.obfuscated_tick.is_none_or(|t| t == tick)
                && cache.text == text
                && cache.slots.as_slice() == slots
                && cache.cursor == self.inventory.cursor
                && (!show_potions || potions().eq(cache.potions.iter().copied()))
                && let Some(batches) = &cache.batches
            {
                return Some(((cache.version, Arc::clone(batches)), cache.post_doll.clone()));
            }
        }

        let cursor = self
            .inventory
            .cursor
            .as_ref()
            .map(|item| self.inventory_icon(item, false));
        let cursor = cursor.as_ref();
        let mut animated = cursor.is_some_and(|item| page.animated_item(item));
        let items = if matches!(page, Page::Creative { .. }) {
            Vec::new()
        } else {
            let items = self.screen_icons(slots);
            animated |= page.animated_text(text) || items.iter().any(|item| page.animated_item(item));
            items
        };
        let (screen, post_doll) = match page {
            Page::Creative { tab, .. } => {
                let split = tab == CreativeTab::SurvivalInventory;
                let creative = &self.creative_state;
                animated |= creative.hotbar.iter().any(|item| page.animated_item(item))
                    || (split
                        && creative
                            .survival_slots
                            .iter()
                            .any(|item| page.animated_item(item)));
                build_creative_screen_with_effects(
                    resolution,
                    creative,
                    cursor,
                    mouse_x,
                    mouse_y,
                    self.elapsed_secs,
                    &self.active_potion_cards(),
                    split,
                )
            }
            Page::Inventory => build_inventory_screen_full(
                resolution,
                &items,
                cursor,
                mouse_x,
                mouse_y,
                true,
                &self.active_potion_cards(),
                Some(self.empty_armor_slot_uvs()),
            ),
            Page::Chest { rows } => (
                build_chest_screen_ex(resolution, text, rows, &items, cursor, mouse_x, mouse_y, true),
                None,
            ),
            Page::Crafting => (
                build_crafting_screen(resolution, &items, cursor, mouse_x, mouse_y),
                None,
            ),
        };

        let batches = Arc::new(screen);
        let mut cache = store.borrow_mut();
        cache.key = Some(key);
        cache.obfuscated_tick = animated.then_some(tick);
        cache.text.clear();
        cache.text.push_str(text);
        cache.slots.clear();
        cache.slots.extend_from_slice(slots);
        cache.cursor = self.inventory.cursor.clone();
        if show_potions {
            cache.potions.clear();
            cache.potions.extend(potions());
        }
        let next = (cache.version & 0x00FF_FFFF_FFFF_FFFF).wrapping_add(1).max(1);
        cache.version = (version_tag << 56) | next;
        cache.batches = Some(Arc::clone(&batches));
        cache.post_doll = post_doll.clone();
        Some(((cache.version, batches), post_doll))
    }
}
