//! Inventory examples use the same atlas resolver and widget code as gameplay.
//! Sample stacks are only supplied to the isolated settings renderer.
use crate::SlotItem;
use crate::overlay_state::{ArmorPieceTelemetry, ModConfig, ModId, OverlayTelemetry};

impl OverlayTelemetry {
    /// Sample assets are isolated from the real inventory and the settings viewer.
    pub fn prepare_gallery_items(&mut self, tracked:&[i16], icon:impl Fn(i16)->SlotItem) {
        for id in [310,311,312,313,276,4,5,35,20,50,368,265,266,264,388,262,261,322,278,279,325,364,345,46,326]
            .into_iter().chain(tracked.iter().copied()) {
            self.gallery_items.entry(id).or_insert_with(||icon(id));
        }
    }

    pub fn prepare_item_sample(
        &mut self,
        id: ModId,
        tracked: &[i16],
        icon: impl Fn(i16) -> SlotItem,
    ) {
        self.preview_for = Some(id);
        let ids: &[i16] = match id {
            ModId::ItemCounter => &tracked[..tracked.len().min(3)],
            ModId::ItemPhysics | ModId::Viewmodel => &[276],
            ModId::ArmorStatus => &[310, 311, 312, 313, 276],
            ModId::InventoryHud => &[
                4, 5, 35, 20, 50, 0, 0, 0, 368, 265, 266, 264, 388, 0, 0, 262, 261, 322, 276, 278,
                279, 0, 0, 0, 325, 364, 345,
            ],
            ModId::Hotbar => &[276, 261, 278, 35, 322, 368, 46, 326, 345],
            _ => &[],
        };
        self.preview_slots.clear();
        self.preview_slots.extend(ids.iter().map(|&item| {
            if item == 0 {
                SlotItem::default()
            } else {
                icon(item)
            }
        }));
        self.preview_hotbar_live = false;
    }
}

pub(super) fn example(
    id: ModId,
    cfg: &ModConfig,
    tel: &OverlayTelemetry,
) -> Option<OverlayTelemetry> {
    let mut sample = OverlayTelemetry {
        elapsed_secs: tel.elapsed_secs,
        ..Default::default()
    };
    match id {
        ModId::ArmorStatus if tel.armor.iter().all(Option::is_none) => {
            for (i, (name, remaining, max)) in [
                ("HELM", 337, 363),
                ("CHEST", 411, 528),
                ("LEGS", 208, 495),
                ("BOOTS", 77, 429),
            ]
            .into_iter()
            .enumerate()
            {
                sample.armor[i] = Some(ArmorPieceTelemetry {
                    short_name: name,
                    remaining,
                    max_durability: max,
                    durability_frac: remaining as f32 / max as f32,
                });
                sample.armor_icons[i] =
                    tel.preview_slots.get(i).filter(|s| s.uv.is_some()).cloned();
            }
            sample.held_icon = tel
                .held_icon
                .clone()
                .or_else(|| tel.preview_slots.get(4).cloned());
        }
        ModId::InventoryHud if tel.inventory.iter().all(SlotItem::is_empty) => {
            sample.inventory.clone_from(&tel.preview_slots);
            for (i, count) in [
                (0, 64),
                (1, 32),
                (2, 16),
                (8, 4),
                (9, 20),
                (10, 8),
                (11, 3),
                (12, 2),
                (15, 48),
                (17, 5),
                (25, 12),
            ] {
                if let Some(slot) = sample.inventory.get_mut(i) {
                    slot.count = count;
                }
            }
        }
        ModId::ItemCounter
            if tel.counter_ids != cfg.hud.counter_items
                || tel
                    .resource_counts
                    .iter()
                    .take(cfg.hud.counter_items.len())
                    .all(|&count| count == 0) =>
        {
            sample.counter_ids.clone_from(&cfg.hud.counter_items);
            // Counts follow item IDs when a slot is moved or removed.
            for (count, &item) in sample.resource_counts.iter_mut().zip(&sample.counter_ids) {
                *count = match item {
                    35 => 48,
                    265 => 16,
                    266 => 5,
                    264 => 2,
                    388 | 344 => 0,
                    368 => 4,
                    262 => 32,
                    322 => 3,
                    332 => 12,
                    _ => 1 + item.unsigned_abs() % 16,
                };
            }
            sample.counter_icons = sample
                .counter_ids
                .iter()
                .map(|item| {
                    tel.counter_catalog_icons
                        .get(item)
                        .cloned()
                        .unwrap_or_default()
                })
                .collect();
        }
        _ => return None,
    }
    Some(sample)
}

impl super::OverlayUiState {
    /// Resolve only the hovered card. Never generate the whole inventory catalog for a hover.
    pub fn item_card_at(
        &self,
        rt: &crate::overlay_state::OverlayRuntime,
        x: f32,
        y: f32,
    ) -> Option<ModId> {
        if !super::catalog::active(rt)
            || rt.studio.palette.is_some()
        {
            return None;
        }
        let hit = self.hits.iter().rev().find(|r| r.contains(x, y))?;
        match hit.action {
            super::HitAction::OpenModSettings(
                id @ (ModId::ItemCounter
                | ModId::InventoryHud
                | ModId::Hotbar
                | ModId::ArmorStatus
                | ModId::ItemPhysics
                | ModId::Viewmodel),
            ) => Some(id),
            _ => None,
        }
    }
}

pub(super) fn card(
    c: &mut super::canvas::Canvas<'_>,
    tel: &OverlayTelemetry,
    id: ModId,
    x: f32,
    y: f32,
    scale: f32,
) -> bool {
    tel.preview_for == Some(id) && draw_slots(c, &tel.preview_slots, id, x, y, scale)
}

pub(super) fn draw_slots(
    c: &mut super::canvas::Canvas<'_>, slots: &[SlotItem], id: ModId,
    x: f32, y: f32, scale: f32,
) -> bool {
    if scale <= 0. { return false; }
    let (cols, rows, step, size) = match id {
        ModId::ItemCounter => (slots.len().min(3), 1, 33., 26.),
        ModId::ArmorStatus => (4, 1, 25., 23.),
        ModId::InventoryHud => (9, 3, 12., 10.5),
        ModId::Hotbar => (9, 1, 13., 12.),
        ModId::Viewmodel | ModId::ItemPhysics => (1, 1, 36., 36.),
        _ => return false,
    };
    if !slots.iter().any(|slot| slot.uv.is_some()) {
        return false;
    }
    let k = scale * size / 16.;
    for (i, item) in slots.iter().take(cols * rows).enumerate() {
        let cx = x + (i % cols) as f32 * step * scale - (cols - 1) as f32 * 0.5 * step * scale;
        let cy = y + (i / cols) as f32 * step * scale - (rows - 1) as f32 * 0.5 * step * scale;
        if matches!(id, ModId::InventoryHud | ModId::Hotbar) {
            let a = step * scale * 0.49;
            c.push_solid(|d| {
                d.push_rect(
                    cx - a,
                    cy - a,
                    2. * a,
                    2. * a,
                    super::motion::alpha(super::INK_2, 0.16),
                )
            });
        }
        if item.uv.is_some() {
            // The thumbnail is too small for enchantments, durability and stack counts.
            let (batch, mut skip) = c.vertex_mark();
            let slot = SlotItem {
                item_id: item.item_id,
                count: 1,
                uv: item.uv,
                atlas: item.atlas,
                color: item.color,
                overlay_uv: item.overlay_uv,
                overlay_color: item.overlay_color,
                ..Default::default()
            };
            crate::screens::draw_single_item_with_glint(&mut c.batches, 0, 0, &slot, k);
            for (_, d) in &mut c.batches.batches[batch..] {
                for v in &mut d.vertices[skip..] {
                    v.pos[0] += cx - 8. * k;
                    v.pos[1] += cy - 8. * k;
                }
                skip = 0;
            }
        }
    }
    true
}
