//! Item Counter settings, using the same icons and numeric IDs as the in-game HUD.
use super::icons::{IconKind, draw_icon};
use super::motion::alpha;
use super::rows::SettingsRowCtx;
use super::{BAD, HitAction, HitRegion, INK, INK_2, INK_3, StudioAction, clip_quads_y};
#[cfg(test)]
use super::{
    OverlayInput, OverlayUiState, build_overlay_full_batches, build_overlay_hud_batches,
    handle_overlay_input,
};
use crate::overlay_state::{BEDWARS_ITEMS, COUNTER_LIMIT, SKYWARS_ITEMS, counter_catalog};
use crate::overlay_state::{ModId, OverlayRuntime, OverlayTelemetry};
#[cfg(test)]
use crate::vanilla_hud::ScaledResolution;

const PAGE_SIZE: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CounterAction {
    Search,
    Clear,
    Page(usize),
    Toggle(i16),
    Remove(i16),
    BedWars,
    SkyWars,
}

type Row = (i16, &'static str);

fn matches(query: &str) -> impl Iterator<Item = Row> + '_ {
    let q = query.trim();
    let number = if q.eq_ignore_ascii_case("gapple") || q.eq_ignore_ascii_case("gapples") {
        Some(322)
    } else if q.eq_ignore_ascii_case("pearls") {
        Some(368)
    } else if q.eq_ignore_ascii_case("arrows") {
        Some(262)
    } else {
        q.parse::<i16>().ok()
    };
    counter_catalog()
        .iter()
        .copied()
        .filter(move |&(id, name)| {
            q.is_empty()
                || Some(id) == number
                || name
                    .as_bytes()
                    .windows(q.len())
                    .any(|part| part.eq_ignore_ascii_case(q.as_bytes()))
        })
}

/// One result set per menu, shared by item resolution, the header and both layouts.
#[derive(Clone, Debug, Default)]
pub(super) struct Search {
    query: String,
    filtered: Vec<Row>,
    prepared_page: Option<usize>,
    tracked: Vec<i16>,
    wanted: Vec<i16>,
    previous: std::collections::BTreeMap<i16, crate::SlotItem>,
}

impl Search {
    fn results(&mut self, query: &str) -> &[Row] {
        let q = query.trim();
        if !self.query.eq_ignore_ascii_case(q) {
            self.prepared_page = None;
            self.query.clear();
            self.query.push_str(q);
            self.filtered.clear();
            if !q.is_empty() {
                self.filtered.extend(matches(q));
            }
        }
        if q.is_empty() {
            counter_catalog()
        } else {
            &self.filtered
        }
    }

    // Copy up to ten static labels so painting can mutably borrow the hit list.
    fn page(&mut self, rt: &OverlayRuntime) -> (usize, [Option<Row>; PAGE_SIZE]) {
        let rows = self.results(&rt.counter_query);
        let page = rt
            .counter_page
            .min(rows.len().saturating_sub(1) / PAGE_SIZE);
        let visible = std::array::from_fn(|i| rows.get(page * PAGE_SIZE + i).copied());
        (rows.len(), visible)
    }

    fn populate_title(
        &mut self,
        rt: &OverlayRuntime,
        tel: &mut OverlayTelemetry,
        hover: Option<ModId>,
        icon: impl Fn(i16) -> crate::SlotItem,
    ) {
        let counter = rt.store.profile().get(ModId::ItemCounter);
        let tracked = &counter.hud.counter_items;
        if super::catalog::active(rt) || rt.hud_library.is_some() {
            tel.prepare_gallery_items(tracked,&icon);
        } else {
            tel.gallery_items.clear();
        }
        if rt.mode == crate::overlay_state::OverlayMode::HudEditor
            && (counter.enabled || rt.hud_library.is_some())
        {
            if tel.counter_ids != *tracked || tel.counter_icons.len() != tracked.len() {
                tel.counter_ids.clone_from(tracked);
                tel.counter_icons.clear();
                tel.counter_icons.extend(tracked.iter().copied().map(&icon));
            }
        } else {
            // The title has no live inventory. Do not show editor samples as counts.
            tel.counter_ids.clear();
            tel.counter_icons.clear();
        }
        let sample = hover.or_else(|| {
            rt.active_mod_settings
                .filter(|id| matches!(id, ModId::ArmorStatus | ModId::InventoryHud | ModId::Hotbar))
        });
        if let Some(id) = sample {
            let changed = id == ModId::ItemCounter
                && !tel
                    .preview_slots
                    .iter()
                    .map(|slot| slot.item_id as i16)
                    .eq(tracked.iter().copied().take(3));
            if tel.preview_for != Some(id) || changed {
                tel.prepare_item_sample(id, tracked, icon);
            }
        } else {
            tel.preview_for = None;
            tel.preview_slots.clear();
            if rt.active_mod_settings == Some(ModId::ItemCounter) {
                self.populate_page(rt, tel, icon);
            }
        }
    }

    fn populate_page(
        &mut self,
        rt: &OverlayRuntime,
        tel: &mut OverlayTelemetry,
        icon: impl Fn(i16) -> crate::SlotItem,
    ) {
        let items = &rt.store.profile().get(ModId::ItemCounter).hud.counter_items;
        if self.prepared_page != Some(rt.counter_page)
            || !self.query.eq_ignore_ascii_case(rt.counter_query.trim())
            || self.tracked != *items
        {
            let (_, visible) = self.page(rt);
            self.prepared_page = Some(rt.counter_page);
            self.tracked.clone_from(items);
            self.wanted.clone_from(items);
            self.wanted
                .extend(visible.into_iter().flatten().map(|row| row.0));
            self.wanted.sort_unstable();
            self.wanted.dedup();
        }
        // Title and gameplay have separate telemetry. Check the actual keys
        // before skipping work, including after an atlas reload clears the map.
        let icons = &mut tel.counter_catalog_icons;
        if icons.is_empty() {
            // The caller clears the active page on pack changes and menu re-entry.
            // Never revive a previous page containing obsolete atlas coordinates.
            self.previous.clear();
        }
        if icons.keys().eq(self.wanted.iter()) {
            return;
        }
        std::mem::swap(icons, &mut self.previous);
        if icons.keys().eq(self.wanted.iter()) {
            return;
        }
        icons.clear();
        for &id in &self.wanted {
            let item = self.previous.get(&id).cloned().unwrap_or_else(|| icon(id));
            icons.insert(id, item);
        }
    }
}

impl super::OverlayUiState {
    /// Resolve only the page and the tracked items. Clear the telemetry's icon
    /// table when replacing a resource pack, even if the new atlas is the same size.
    pub fn populate_counter_page(
        &mut self,
        rt: &OverlayRuntime,
        tel: &mut OverlayTelemetry,
        icon: impl Fn(i16) -> crate::SlotItem,
    ) {
        self.counter_search.populate_page(rt, tel, icon);
    }

    /// The caller keeps a separate, pack-scoped snapshot for title previews.
    pub fn populate_title_items(
        &mut self,
        rt: &OverlayRuntime,
        tel: &mut OverlayTelemetry,
        [x, y]: [f32; 2],
        icon: impl Fn(i16) -> crate::SlotItem,
    ) {
        let hover = self.item_card_at(rt, x, y);
        self.counter_search.populate_title(rt, tel, hover, icon);
    }
}

impl OverlayRuntime {
    /// One-shot variant for previews without a persistent menu.
    pub fn populate_counter_icons(
        &self,
        tel: &mut OverlayTelemetry,
        icon: impl Fn(i16) -> crate::SlotItem,
    ) {
        Search::default().populate_title(self, tel, None, icon);
    }
}

pub(super) fn submit(rt: &mut OverlayRuntime, now: f64) {
    let first = matches(&rt.counter_query).nth(rt.counter_page.saturating_mul(PAGE_SIZE));
    if !rt.counter_query.trim().is_empty()
        && let Some((id, _)) = first
        && !rt
            .store
            .profile()
            .get(ModId::ItemCounter)
            .hud
            .counter_items
            .contains(&id)
    {
        apply(rt, CounterAction::Toggle(id), now);
    }
    rt.search_focused = false;
}

pub(super) fn apply(rt: &mut OverlayRuntime, action: CounterAction, now: f64) {
    use CounterAction::*;
    if !matches!(action, Toggle(_) | Remove(_)) {
        rt.scroll_y = 0.;
        rt.invalidate();
    }
    let items = &mut rt
        .store
        .profile_mut()
        .get_mut(ModId::ItemCounter)
        .hud
        .counter_items;
    match action {
        Search | Clear => {
            if action == Clear {
                rt.counter_query.clear();
                rt.counter_page = 0;
            }
            rt.search_focused = true;
            return;
        }
        Page(page) => {
            rt.counter_page = page;
            return;
        }
        BedWars | SkyWars => {
            *items = if action == BedWars {
                BEDWARS_ITEMS
            } else {
                SKYWARS_ITEMS
            }
            .to_vec();
            rt.counter_query.clear();
            rt.counter_page = 0;
        }
        Toggle(id) | Remove(id) => {
            if let Some(i) = items.iter().position(|&item| item == id) {
                if items.len() == 1 {
                    rt.push_toast("Keep at least one item", now);
                    return;
                }
                items.remove(i);
            } else if matches!(action, Remove(_)) {
                return;
            } else if items.len() >= COUNTER_LIMIT {
                rt.push_toast("Remove an item to free a slot", now);
                return;
            } else if counter_catalog().iter().any(|entry| entry.0 == id) {
                items.push(id);
            }
        }
    }
    rt.mark_changed(now);
}

fn cell(
    ctx: &mut SettingsRowCtx<'_, '_>,
    rect: [f32; 4],
    action: CounterAction,
    active: bool,
) -> bool {
    let [x, y, w, h] = rect;
    let hit = HitRegion::new([x, y, w, h], HitAction::Counter(action));
    let hover =
        hit.contains(ctx.mouse_x, ctx.mouse_y) && (ctx.y_top..ctx.y_bottom).contains(&ctx.mouse_y);
    let s = ctx.dp;
    let ink = if ctx.canvas.light {
        super::DARK_INK
    } else {
        super::WHITE
    };
    let level = ctx.ui.motion.settings_hover(ctx.row_index, hover);
    ctx.row_index += 1;
    let edge = if active {
        ctx.accent
    } else {
        super::motion::mix(ink, ctx.accent, level)
    };
    let fill = if active {
        alpha(ctx.accent, 0.13 + 0.10 * level)
    } else {
        alpha(ink, 0.043 + 0.052 * level)
    };
    let border = alpha(
        edge,
        if active {
            0.39 + 0.43 * level
        } else {
            0.12 + 0.70 * level
        },
    );
    ctx.canvas.push_solid(|d| {
        d.push_rounded_rect(x, y, w, h, 10. * s, fill);
        d.push_rounded_border(x, y, w, h, 10. * s, false, border);
    });
    ctx.ui.hits.push(hit);
    hover
}

fn chevron(ctx: &mut SettingsRowCtx<'_, '_>, x: f32, y: f32, direction: i8, ink: [f32; 4]) {
    let s = ctx.dp;
    let dx = direction as f32 * 2.3 * s;
    let ink = ctx.canvas.foreground(ink);
    ctx.canvas.push_solid(|d| {
        for dy in [-4.5, 4.5] {
            d.push_solid_line(
                x - dx,
                y + dy * s,
                x + dx,
                y,
                (1.9 * s).max(1.25),
                0.6 * s,
                ink,
            );
        }
    });
}

fn item_label(
    ctx: &mut SettingsRowCtx<'_, '_>,
    name: &str,
    x: f32,
    cy: f32,
    width: f32,
    active: bool,
) {
    let modern = ctx.canvas.modern_menu;
    let s = ctx.dp;
    let size = 14. * s;
    let ink = if active { ctx.accent } else { INK };
    let width_needed = ctx.canvas.measure(size, true, modern, name);
    if width_needed > width
        && let Some((a, b)) = name.split_once(' ')
    {
        for (i, line) in [a, b].into_iter().enumerate() {
            let px =
                (13. * s).min(size * width / ctx.canvas.measure(size, true, modern, line).max(1.));
            ctx.canvas.text(
                x,
                cy + (i as f32 - 0.5) * 16. * s - px * 0.5,
                px,
                true,
                modern,
                line,
                ink,
                false,
            );
        }
    } else {
        let px = size * (width / width_needed.max(1.)).min(1.);
        ctx.canvas
            .text(x, cy - px * 0.5, px, true, modern, name, ink, false);
    }
}
fn icon(
    ctx: &mut SettingsRowCtx<'_, '_>,
    tel: &OverlayTelemetry,
    id: i16,
    x: f32,
    y: f32,
    size: f32,
) {
    let Some(item) = tel.counter_catalog_icons.get(&id) else {
        return;
    };
    let scale = size / 16.;
    let batches = &mut ctx.canvas.batches;
    let start = batches.batches.len().saturating_sub(1);
    let quads = batches
        .batches
        .last()
        .map_or(0, |(_, list)| list.quad_count());
    crate::screens::draw_single_item_with_glint(
        batches,
        (x / scale).round() as i32,
        (y / scale).round() as i32,
        item,
        scale,
    );
    for (i, (_, list)) in batches.batches[start..].iter_mut().enumerate() {
        clip_quads_y(
            list,
            if i == 0 { quads } else { 0 },
            ctx.y_top,
            ctx.y_bottom,
        );
    }
}

fn search_bar(
    ctx: &mut SettingsRowCtx<'_, '_>,
    rt: &OverlayRuntime,
    y: f32,
    count: usize,
    now: f64,
) -> f32 {
    use CounterAction::*;
    let (x, w, s) = (ctx.x, ctx.w, ctx.dp);
    let modern = ctx.canvas.modern_menu;
    let gap = 8. * s;
    let pages = count.div_ceil(PAGE_SIZE).max(1);
    let page = rt.counter_page.min(pages - 1);
    let bar = w - 184. * s;
    let h = 39. * s;
    cell(ctx, [x, y, bar, h], Search, rt.search_focused);
    draw_icon(
        ctx.canvas,
        IconKind::Search,
        x + 20. * s,
        y + h * 0.5,
        18. * s,
        INK_2,
    );
    let empty = rt.counter_query.is_empty();
    let mut query=rt.counter_query.as_str();
    while !query.is_empty() && ctx.canvas.measure(14. * s, false, modern, query) > bar - 84. * s {
        query = &query[query.chars().next().unwrap().len_utf8()..];
    }
    let len = ctx.canvas.text(
        x + 39. * s,
        y + 12. * s,
        14. * s,
        false,
        modern,
        query,
        if empty { INK_2 } else { INK },
        false,
    );
    if rt.search_focused && (rt.store.prefs.reduce_motion || now.fract() < 0.55) {
        let cursor = x + 38. * s + if empty { 0. } else { len + 2. * s };
        ctx.canvas
            .push_solid(|d| d.push_rect(cursor, y + 10. * s, 1.5 * s, 19. * s, ctx.accent));
    }
    if !empty {
        draw_icon(
            ctx.canvas,
            IconKind::Close,
            x + bar - 19. * s,
            y + 19. * s,
            15. * s,
            INK,
        );
        ctx.ui.hits.push(HitRegion::new([x + bar - h, y, h, h], HitAction::Counter(Clear)));
    }
    for (left, enabled, target, dir) in [
        (x + bar + gap, page > 0, page.saturating_sub(1), -1),
        (x + w - h, page + 1 < pages, page + 1, 1),
    ] {
        if enabled {
            cell(ctx, [left, y, h, h], Page(target), false);
        }
        chevron(
            ctx,
            left + h * 0.5,
            y + h * 0.5,
            dir,
            if enabled { INK } else { alpha(INK_3, 0.45) },
        );
    }
    ctx.canvas.text_centered_in(
        x + bar + gap,
        y,
        w - bar - gap,
        h,
        14. * s,
        true,
        modern,
        &format!("{} / {}", page + 1, pages),
        INK_2,
        false,
    );
    y + h + 10. * s
}

/// Keep the current selection beside the preview while the options scroll.
pub(super) fn tracked(
    ctx: &mut SettingsRowCtx<'_, '_>,
    rt: &OverlayRuntime,
    tel: &OverlayTelemetry,
    top: f32,
) {
    let (x, w, s) = (ctx.x, ctx.w, ctx.dp);
    let items = &rt.store.profile().get(ModId::ItemCounter).hud.counter_items;
    let header = 37. * s;
    let capacity = (items.len() + 1).min(COUNTER_LIMIT);
    let row = ((ctx.y_bottom - top - header) / capacity as f32).min(39. * s);
    let y = top + header;
    ctx.canvas.text(
        x + 2. * s,
        top + 10. * s,
        16. * s,
        true,
        true,
        "Tracked items",
        INK,
        false,
    );
    ctx.canvas.text_centered_in(
        x + w - 56. * s,
        top,
        56. * s,
        header,
        14. * s,
        true,
        true,
        &format!("{} / {}", items.len(), COUNTER_LIMIT),
        ctx.accent,
        false,
    );
    if row <= 0. {
        return;
    }
    let n = items.len().min(COUNTER_LIMIT);
    let add = n < COUNTER_LIMIT;
    let rows = n + usize::from(add);
    ctx.canvas.panel(
        [x, y, w, row * rows as f32],
        12. * s,
        s,
        alpha(ctx.group_color, 0.64),
        alpha(INK_2, 0.12),
    );
    let live = tel.counter_ids == *items;
    for i in 0..rows {
        let sy = y + i as f32 * row;
        let mid = sy + row * 0.5;
        if i > 0 {
            ctx.canvas.push_solid(|d| {
                d.push_rect(x + 11. * s, sy, w - 22. * s, s.max(1.), alpha(INK_2, 0.115))
            });
        }
        let Some(&id) = items.get(i) else {
            let hit = HitRegion::new([x, sy, w, row], HitAction::Counter(CounterAction::Search));
            let col = if hit.contains(ctx.mouse_x, ctx.mouse_y) {
                INK
            } else {
                ctx.accent
            };
            draw_icon(ctx.canvas, IconKind::Plus, x + 22. * s, mid, 15. * s, col);
            ctx.canvas.text(
                x + 42. * s,
                mid - 7. * s,
                14. * s,
                true,
                true,
                "Find an item",
                col,
                false,
            );
            ctx.ui.hits.push(hit);
            break;
        };
        let size = (row - 8. * s).clamp(12. * s, 23. * s);
        icon(
            ctx,
            tel,
            id,
            x + 22. * s - size * 0.5,
            mid - size * 0.5,
            size,
        );
        let name = counter_catalog()
            .iter()
            .find(|e| e.0 == id)
            .map_or("Item", |e| e.1);
        let tools = x + w - 89. * s;
        let end = tools - if live { 43. * s } else { 5. * s };
        item_label(ctx, name, x + 42. * s, mid, end - x - 42. * s, false);
        if live {
            ctx.canvas.text_centered_in(
                tools - 43. * s,
                sy,
                42. * s,
                row,
                13. * s,
                true,
                true,
                &tel.resource_counts[i].to_string(),
                INK_2,
                false,
            );
        }
        for j in 0..3 {
            let dir = if j == 0 { -1 } else { 1 };
            let enabled = match j {
                0 => i > 0,
                1 => i + 1 < n,
                _ => n > 1,
            };
            let action = if j == 2 {
                HitAction::Counter(CounterAction::Remove(id))
            } else {
                HitAction::Studio(StudioAction::Order(i, dir))
            };
            let bx = tools + j as f32 * 27. * s;
            let hit = HitRegion::new([bx, sy, 27. * s, row], action);
            let hot = enabled && hit.contains(ctx.mouse_x, ctx.mouse_y);
            let ink = if !enabled {
                alpha(INK_3, 0.32)
            } else if hot {
                if j == 2 { BAD } else { ctx.accent }
            } else {
                INK_2
            };
            if hot {
                ctx.canvas.push_solid(|d| {
                    d.push_rounded_rect(
                        bx + s,
                        mid - 12. * s,
                        25. * s,
                        24. * s,
                        7. * s,
                        alpha(ink, 0.14),
                    )
                });
            }
            if j == 2 {
                draw_icon(
                    ctx.canvas,
                    IconKind::Close,
                    bx + 13.5 * s,
                    mid,
                    14. * s,
                    ink,
                );
            } else {
                let cx = bx + 13.5 * s;
                let dy = dir as f32 * 2.2 * s;
                let ink = ctx.canvas.foreground(ink);
                ctx.canvas.push_solid(|d| {
                    for side in [-4.3, 4.3] {
                        d.push_solid_line(
                            cx + side * s,
                            mid - dy,
                            cx,
                            mid + dy,
                            1.7 * s,
                            0.6 * s,
                            ink,
                        );
                    }
                });
            }
            if enabled {
                ctx.ui.hits.push(hit);
            }
        }
    }
}

/// Search and paging always stay above the left scroll viewport.
pub(super) fn header(ctx: &mut SettingsRowCtx<'_, '_>, rt: &OverlayRuntime, now: f64) -> f32 {
    let (x, w, s, y) = (ctx.x, ctx.w, ctx.dp, ctx.y_top);
    let items = &rt.store.profile().get(ModId::ItemCounter).hud.counter_items;
    ctx.canvas.text(
        x + 2. * s,
        y + 12.5 * s,
        17. * s,
        true,
        true,
        "Item library",
        INK,
        false,
    );
    for (i, (label, preset, action)) in [
        ("Bed Wars", BEDWARS_ITEMS, CounterAction::BedWars),
        ("SkyWars", SKYWARS_ITEMS, CounterAction::SkyWars),
    ]
    .into_iter()
    .enumerate()
    {
        let left = x + w - (2 - i) as f32 * 101. * s + 7. * s;
        let active = items.as_slice() == preset;
        let rect = [left, y + 5. * s, 94. * s, 31. * s];
        cell(ctx, rect, action, active);
        ctx.canvas.text_centered_in(
            rect[0],
            rect[1],
            rect[2],
            rect[3],
            13.5 * s,
            true,
            true,
            label,
            if active { ctx.accent } else { INK },
            false,
        );
    }
    let count = ctx.ui.counter_search.results(&rt.counter_query).len();
    search_bar(ctx, rt, y + 44. * s, count, now)
}

fn library(
    ctx: &mut SettingsRowCtx<'_, '_>,
    rt: &OverlayRuntime,
    tel: &OverlayTelemetry,
    y: f32,
) -> f32 {
    let (s, x, w) = (ctx.dp, ctx.x - 16. * ctx.dp, ctx.w + 32. * ctx.dp);
    let (count, visible) = ctx.ui.counter_search.page(rt);
    let items = &rt.store.profile().get(ModId::ItemCounter).hud.counter_items;
    let gap = 8. * s;
    let step = (w + gap) / 5.;
    let width = step - gap;
    let height = 81. * s;
    if count == 0 {
        ctx.canvas.text_centered_in(
            x,
            y,
            w,
            height,
            15. * s,
            false,
            true,
            "No matching items",
            INK_2,
            false,
        );
    }
    for (i, (id, name)) in visible.into_iter().flatten().enumerate() {
        let left = x + (i % 5) as f32 * step;
        let top = y + (i / 5) as f32 * (height + gap);
        if top + height <= ctx.y_top || top >= ctx.y_bottom {
            continue;
        }
        let active = items.contains(&id);
        let hot = cell(
            ctx,
            [left, top, width, height],
            CounterAction::Toggle(id),
            active,
        );
        let cx = left + width / 2.;
        let has_icon = tel
            .counter_catalog_icons
            .get(&id)
            .is_some_and(|item| item.uv.is_some());
        if has_icon {
            icon(ctx, tel, id, cx - 15. * s, top + 10. * s, 30. * s);
        }
        let mid = top + if has_icon { 60. * s } else { height / 2. };
        let ink = if active { ctx.accent } else { INK };
        let max = width - 12. * s;
        let label = |ctx: &mut SettingsRowCtx<'_, '_>, line: &str, cy: f32| {
            let px =
                13.5 * s * (max / ctx.canvas.measure(13.5 * s, true, true, line).max(1.)).min(1.);
            ctx.canvas.text_centered_in(
                left,
                cy - 8. * s,
                width,
                16. * s,
                px,
                true,
                true,
                line,
                ink,
                false,
            );
        };
        if ctx.canvas.measure(13.5 * s, true, true, name) > max
            && let Some((a, b)) = name.split_once(' ')
        {
            label(ctx, a, mid - 7.5 * s);
            label(ctx, b, mid + 7.5 * s);
        } else {
            label(ctx, name, mid);
        }
        let right = left + width - 15. * s;
        if active {
            let accent = ctx.accent;
            let contrast = super::menu::bar_ink(accent, super::WHITE);
            let cy = top + 15. * s;
            ctx.canvas.push_solid(|d| {
                d.push_circle(right, cy, 7.5 * s, accent);
                d.push_solid_line(
                    right - 3.5 * s,
                    cy,
                    right - s,
                    cy + 2.5 * s,
                    1.7 * s,
                    0.45 * s,
                    contrast,
                );
                d.push_solid_line(
                    right - s,
                    cy + 2.5 * s,
                    right + 3.5 * s,
                    cy - 2.5 * s,
                    1.7 * s,
                    0.45 * s,
                    contrast,
                );
            });
        } else if hot {
            draw_icon(
                ctx.canvas,
                IconKind::Plus,
                right,
                top + 15. * s,
                15. * s,
                ctx.accent,
            );
        }
    }
    let bottom =
        y + if count > PAGE_SIZE / 2 {
            2. * height + gap
        } else {
            height
        } + 7. * s;
    // The tiles already own their backgrounds. Begin the shared option groups below them.
    ctx.group_y = bottom;
    ctx.section(bottom, "COUNTER")
}

pub(super) fn settings(
    ctx: &mut SettingsRowCtx<'_, '_>,
    rt: &OverlayRuntime,
    tel: &OverlayTelemetry,
    mut y: f32,
) -> f32 {
    if ctx.detail_mode {
        return library(ctx, rt, tel, y);
    }
    use CounterAction::*;
    let (x, w, s) = (ctx.x, ctx.w, ctx.dp);
    let modern = ctx.canvas.modern_menu;
    let items = &rt.store.profile().get(ModId::ItemCounter).hud.counter_items;
    let gap = 8. * s;
    let top = y;
    for (i, (name, preset, action)) in [
        ("Bed Wars", BEDWARS_ITEMS, BedWars),
        ("SkyWars", SKYWARS_ITEMS, SkyWars),
    ]
    .into_iter()
    .enumerate()
    {
        let left = x + w - (2 - i) as f32 * 112. * s + gap;
        let active = items.as_slice() == preset;
        cell(ctx, [left, y, 104. * s, 34. * s], action, active);
        ctx.canvas.text_centered_in(
            left,
            y,
            104. * s,
            34. * s,
            14. * s,
            true,
            modern,
            name,
            if active { ctx.accent } else { INK },
            false,
        );
    }
    y += 44. * s;
    let slot = (w + gap) / 4.;
    let mut hint = "Select an item below to track it".to_owned();
    if items.len() == COUNTER_LIMIT {
        hint = "Remove a tracked item to free a slot".to_owned();
    }
    for i in 0..COUNTER_LIMIT {
        let left = x + slot * (i % 4) as f32;
        let row = y + (i / 4) as f32 * 60. * s;
        let cy = row + 26. * s;
        let width = slot - gap;
        let rect = [left, row, width, 52. * s];
        let Some(&id) = items.get(i) else {
            let hot = cell(ctx, rect, Search, false);
            draw_icon(
                ctx.canvas,
                IconKind::Plus,
                left + width * 0.5,
                cy,
                18. * s,
                if hot { ctx.accent } else { INK_3 },
            );
            continue;
        };
        let name = counter_catalog()
            .iter()
            .find(|e| e.0 == id)
            .map_or("Item", |e| e.1);
        let over = cell(ctx, rect, Toggle(id), false);
        let controls = left + width - 58. * s;
        // The gaps around the two reorder controls must never remove an item.
        ctx.ui.hits.last_mut().unwrap().w = controls - left;
        let removing = over && ctx.mouse_x < controls;
        let has_icon = tel.counter_catalog_icons.contains_key(&id);
        let tx = left + if has_icon { 46. } else { 14. } * s;
        if removing {
            hint = format!("Remove {name}");
            draw_icon(
                ctx.canvas,
                IconKind::Close,
                left + 24. * s,
                cy,
                18. * s,
                BAD,
            );
        } else {
            icon(ctx, tel, id, left + 11. * s, cy - 13. * s, 26. * s);
        }
        let count = tel
            .counter_ids
            .iter()
            .position(|&v| v == id)
            .and_then(|idx| tel.resource_counts.get(idx));
        let counted;
        let label = if let Some(n) = count {
            counted = format!("{name}  ({n})");
            &counted
        } else {
            name
        };
        item_label(
            ctx,
            label,
            if removing { left + 46. * s } else { tx },
            cy,
            controls - left - 52. * s,
            false,
        );
        for (index, dir) in [-1, 1].into_iter().enumerate() {
            if (dir < 0 && i == 0) || (dir > 0 && i + 1 == items.len()) {
                continue;
            }
            let bx = controls + index as f32 * 26. * s;
            let hit = HitRegion::new(
                [bx, cy - 19. * s, 26. * s, 38. * s],
                HitAction::Studio(StudioAction::Order(i, dir)),
            );
            let hot = hit.contains(ctx.mouse_x, ctx.mouse_y);
            if hot {
                hint = format!("Move {name} {}", if dir < 0 { "earlier" } else { "later" });
                ctx.canvas.push_solid(|d| {
                    d.push_rounded_rect(
                        bx,
                        cy - 14. * s,
                        26. * s,
                        28. * s,
                        7. * s,
                        alpha(ctx.accent, 0.17),
                    )
                });
            }
            ctx.ui.hits.push(hit);
            chevron(
                ctx,
                bx + 13. * s,
                cy,
                dir,
                if hot { ctx.accent } else { INK_2 },
            );
        }
    }
    ctx.canvas.text(
        x,
        top + 8. * s,
        17. * s,
        true,
        modern,
        "Tracked items",
        INK,
        false,
    );
    let badge = x + ctx.canvas.measure(17. * s, true, modern, "Tracked items") + 12. * s;
    ctx.canvas.push_solid(|d| {
        d.push_rounded_rect(
            badge,
            top + 5. * s,
            60. * s,
            25. * s,
            8. * s,
            alpha(ctx.accent, 0.14),
        )
    });
    ctx.canvas.text_centered_in(
        badge,
        top + 5. * s,
        60. * s,
        25. * s,
        13. * s,
        true,
        modern,
        &format!("{} / {}", items.len(), COUNTER_LIMIT),
        ctx.accent,
        false,
    );
    ctx.canvas.text(
        badge + 75. * s,
        top + 10. * s,
        13. * s,
        false,
        modern,
        &hint,
        INK_2,
        false,
    );
    y += 129. * s;
    let (count, visible) = ctx.ui.counter_search.page(rt);
    y = search_bar(ctx, rt, y, count, tel.elapsed_secs);
    let col = (w + gap) / 5.;
    if count == 0 {
        ctx.canvas.text_centered_in(
            x,
            y,
            w,
            96. * s,
            15. * s,
            false,
            modern,
            "No matching items",
            INK_2,
            false,
        );
    }
    for (i, (id, name)) in visible.into_iter().flatten().enumerate() {
        let left = x + (i % 5) as f32 * col;
        let row = y + (i / 5) as f32 * 56. * s;
        let cy = row + 24. * s;
        let active = items.contains(&id);
        let hot = cell(ctx, [left, row, col - gap, 48. * s], Toggle(id), active);
        icon(ctx, tel, id, left + 10. * s, cy - 12. * s, 24. * s);
        let right = left + col - gap - 18. * s;
        let tx = left
            + if tel.counter_catalog_icons.contains_key(&id) {
                42.
            } else {
                14.
            } * s;
        item_label(ctx, name, tx, cy, right - tx - 15. * s, active);
        if active {
            let accent = ctx.accent;
            let ink = super::menu::bar_ink(accent, super::WHITE);
            ctx.canvas.push_solid(|d| {
                d.push_circle(right, cy, 8.5 * s, accent);
                d.push_solid_line(
                    right - 4. * s,
                    cy,
                    right - s,
                    cy + 3. * s,
                    1.8 * s,
                    0.55 * s,
                    ink,
                );
                d.push_solid_line(
                    right - s,
                    cy + 3. * s,
                    right + 4. * s,
                    cy - 3. * s,
                    1.8 * s,
                    0.55 * s,
                    ink,
                );
            });
        } else if hot {
            draw_icon(ctx.canvas, IconKind::Plus, right, cy, 15. * s, ctx.accent);
        }
    }
    ctx.section(y + 112. * s, "COUNTER")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay_state::OverlayStore;

    #[test]
    fn old_inventory_counter_migrates_once_and_preserves_placement() {
        let mut store = OverlayStore::default();
        let profile = store.profile_mut();
        profile.mods.remove(&ModId::ItemCounter);
        let inv = profile.get_mut(ModId::InventoryHud);
        inv.enabled = true;
        inv.mode = 1;
        inv.x = 0.3;
        inv.y = 0.6;
        inv.scale = 1.4;
        let old_json = serde_json::to_string(&store).unwrap();
        let mut rt = OverlayRuntime::new(serde_json::from_str(&old_json).unwrap());
        let counter = rt.store.profile().get(ModId::ItemCounter);
        assert!(counter.enabled);
        assert_eq!(counter.hud.counter_items, BEDWARS_ITEMS);
        assert_eq!((counter.x, counter.y, counter.scale), (0.3, 0.6, 1.4));
        assert!(!rt.store.profile().get(ModId::InventoryHud).enabled);
        apply(&mut rt, CounterAction::SkyWars, 0.);
        let json = serde_json::to_string(&rt.store).unwrap();
        let loaded = OverlayRuntime::new(serde_json::from_str(&json).unwrap());
        assert_eq!(
            loaded
                .store
                .profile()
                .get(ModId::ItemCounter)
                .hud
                .counter_items,
            SKYWARS_ITEMS
        );
    }

    #[test]
    fn clean_import_and_limit_choices() {
        let mut rt = OverlayRuntime::default();
        let cfg = rt.store.profile_mut().get_mut(ModId::ItemCounter);
        cfg.hud.counter_items = vec![35, -1, 35, 32767, 262];
        rt.store.sanitize();
        assert_eq!(
            rt.store.profile().get(ModId::ItemCounter).hud.counter_items,
            [35, 262]
        );
        for id in [368, 322, 344, 332, 265, 266, 264] {
            apply(&mut rt, CounterAction::Toggle(id), 1.);
        }
        let items = &rt.store.profile().get(ModId::ItemCounter).hud.counter_items;
        assert_eq!(items.len(), COUNTER_LIMIT);
        assert!(!items.contains(&264));
        assert!(matches("368").eq(matches("Ender Pearl")));
        assert!(matches("wool").eq([(35, "Wool")]));
    }

    #[test]
    fn search_preserves_aliases_ids_and_catalog_order() {
        let mut search = Search::default();
        for input in [
            "",
            "  ",
            "GoLd",
            "  GAPPLE ",
            "gapPles",
            "PeArLs",
            "Arrows",
            "368",
            "1",
            "-1",
            "book",
            "wool",
            "  StOnE ",
            "Я",
            "missing",
        ] {
            let query = input.trim().to_ascii_lowercase();
            let id = match query.as_str() {
                "gapple" | "gapples" => Some(322),
                "pearls" => Some(368),
                "arrows" => Some(262),
                _ => query.parse::<i16>().ok(),
            };
            let expected: Vec<_> = counter_catalog()
                .iter()
                .copied()
                .filter(|(item, name)| {
                    Some(*item) == id || name.to_ascii_lowercase().contains(&query)
                })
                .collect();
            assert_eq!(search.results(input), expected, "{input:?}");
            assert_eq!(search.results(&query), expected);
        }
    }

    fn tile(id: i16, u: f32) -> crate::SlotItem {
        let mut item = crate::SlotItem::swatch(id as u16, 1, [1.; 4], id.to_string());
        item.uv = Some([u, 0., u + 0.125, 0.125]);
        item
    }

    #[test]
    fn picker_only_resolves_new_icons_and_respects_pack_invalidation() {
        use std::{cell::Cell, collections::BTreeSet};
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        rt.active_mod_settings = Some(ModId::ItemCounter);
        let mut ui = OverlayUiState::default();
        let mut tel = OverlayTelemetry::default();
        let calls = Cell::new(0);
        let mut previous = BTreeSet::new();
        for (page, q) in [
            (0, ""),
            (0, ""),
            (1, ""),
            (2, ""),
            (0, "stone"),
            (1, "STONe"),
            (usize::MAX, "stone"),
            (0, "no such item"),
            (0, "wool"),
        ] {
            rt.counter_query = q.into();
            rt.counter_page = page;
            let filtered: Vec<_> = matches(q).collect();
            let offset = page.min(filtered.len().saturating_sub(1) / PAGE_SIZE) * PAGE_SIZE;
            let selected = &rt.store.profile().get(ModId::ItemCounter).hud.counter_items;
            let wanted: BTreeSet<_> = selected
                .iter()
                .copied()
                .chain(filtered.iter().skip(offset).take(PAGE_SIZE).map(|r| r.0))
                .collect();
            calls.set(0);
            ui.populate_counter_page(&rt, &mut tel, |id| {
                calls.set(calls.get() + 1);
                tile(id, 0.)
            });
            assert_eq!(calls.get(), wanted.difference(&previous).count());
            assert!(
                tel.counter_catalog_icons
                    .keys()
                    .copied()
                    .eq(wanted.iter().copied())
            );
            assert!(tel.counter_catalog_icons.len() <= PAGE_SIZE + COUNTER_LIMIT);
            previous = wanted;
        }
        // Keep the search and IDs identical while all UVs change.
        tel.counter_catalog_icons.clear();
        ui.populate_counter_page(&rt, &mut tel, |id| tile(id, 0.5));
        assert_eq!(tel.counter_catalog_icons.len(), previous.len());
        assert!(
            tel.counter_catalog_icons
                .values()
                .all(|slot| slot.uv.unwrap()[0] == 0.5)
        );
    }

    #[test]
    fn paging_reuses_one_previous_page_until_pack_reload() {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        rt.active_mod_settings = Some(ModId::ItemCounter);
        let mut ui = OverlayUiState::default();
        let mut tel = OverlayTelemetry::default();
        for page in [0, 1] {
            rt.counter_page = page;
            ui.populate_counter_page(&rt, &mut tel, |id| tile(id, 0.));
        }
        for page in [0, 1, 0] {
            rt.counter_page = page;
            ui.populate_counter_page(&rt, &mut tel, |_| panic!("unexpected lookup"));
            assert!(
                tel.counter_catalog_icons
                    .contains_key(&counter_catalog()[page * PAGE_SIZE].0)
            );
            assert!(ui.counter_search.previous.len() <= PAGE_SIZE + COUNTER_LIMIT);
        }
        tel.counter_catalog_icons.clear();
        for page in [0, 1, 2, 0] {
            rt.counter_page = page;
            ui.populate_counter_page(&rt, &mut tel, |id| tile(id, 0.5));
            assert!(
                tel.counter_catalog_icons
                    .values()
                    .all(|slot| slot.uv.unwrap()[0] == 0.5)
            );
        }
    }

    #[test]
    fn title_reuses_samples_without_leaking_editor_counts() {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        let mut tel = OverlayTelemetry::default();
        let mut ui = OverlayUiState::default();
        ui.hits.push(HitRegion::new([0., 0., 40., 40.], HitAction::OpenModSettings(ModId::ItemCounter)));
        let resolve = |id| tile(id, 0.);
        let unused =
            |_: i16| -> crate::SlotItem { panic!("same frame should reuse the resolved icons") };
        ui.populate_title_items(&rt, &mut tel, [10., 10.], resolve);
        assert_eq!(tel.preview_for, Some(ModId::ItemCounter));
        assert_eq!(tel.preview_slots.len(), 3);
        ui.populate_title_items(&rt, &mut tel, [12., 10.], unused);
        apply(&mut rt, CounterAction::SkyWars, 1.);
        ui.populate_title_items(&rt, &mut tel, [12., 10.], resolve);
        assert_eq!(tel.preview_slots[0].item_id, SKYWARS_ITEMS[0] as u16);
        rt.store.profile_mut().get_mut(ModId::ItemCounter).enabled = true;
        rt.enter_editor();
        ui.populate_title_items(&rt, &mut tel, [12., 10.], resolve);
        assert_eq!(tel.counter_ids, SKYWARS_ITEMS);
        ui.populate_title_items(&rt, &mut tel, [12., 10.], unused);
        rt.open_menu();
        rt.active_mod_settings = Some(ModId::ItemCounter);
        ui.populate_title_items(&rt, &mut tel, [12., 10.], resolve);
        assert!(tel.counter_ids.is_empty() && tel.counter_icons.is_empty());
        assert!(tel.preview_for.is_none() && tel.preview_slots.is_empty());
        ui.populate_title_items(&rt, &mut tel, [12., 10.], unused);
        tel = OverlayTelemetry::default();
        ui.populate_title_items(&rt, &mut tel, [12., 10.], |id| tile(id, 0.5));
        assert_eq!(tel.counter_catalog_icons[&35].uv.unwrap()[0], 0.5);
    }

    #[test]
    fn visible_page_matches_full_atlas_in_both_layouts() {
        let font = crate::modern_font::ModernFontAtlas::try_load_bundled().unwrap();
        let res = ScaledResolution::new(1920, 1080, 2, false);
        for grouped in [false, true] {
            let mut rt = OverlayRuntime::default();
            rt.open_menu();
            rt.store.prefs.native_menu = !grouped;
            rt.active_mod_settings = Some(ModId::ItemCounter);
            rt.counter_page = 1;
            rt.counter_query = "stone".into();
            let mut limited = OverlayTelemetry {
                elapsed_secs: 2.,
                ..Default::default()
            };
            let mut ui = OverlayUiState::default();
            ui.populate_counter_page(&rt, &mut limited, |id| tile(id, 0.25));
            let mut full = limited.clone();
            full.counter_catalog_icons = counter_catalog()
                .iter()
                .map(|&(id, _)| (id, tile(id, 0.25)))
                .collect();
            let mut old_ui = OverlayUiState::default();
            let expected = build_overlay_full_batches(
                &mut rt.clone(),
                &mut old_ui,
                &full,
                res,
                10.,
                10.,
                Some(&font),
            );
            let actual =
                build_overlay_full_batches(&mut rt, &mut ui, &limited, res, 10., 10., Some(&font));
            assert_eq!(format!("{:?}", old_ui.hits), format!("{:?}", ui.hits));
            assert_eq!(expected.batches.len(), actual.batches.len());
            for ((a, old), (b, new)) in expected.batches.iter().zip(&actual.batches) {
                assert_eq!(a, b);
                assert_eq!(old.vertex_bytes(), new.vertex_bytes());
                assert_eq!(old.indices, new.indices);
            }
        }
    }

    #[test]
    fn picker_clicks_paging_search_and_both_hud_layouts() {
        use CounterAction::*;
        for (w, h) in [(960, 540), (1280, 720), (2560, 1440)] {
            let mut rt = OverlayRuntime::default();
            rt.open_menu();
            rt.search_query = "counter".into();
            rt.active_mod_settings = Some(ModId::ItemCounter);
            let mut ui = OverlayUiState::default();
            let res = ScaledResolution::new(w, h, 0, false);
            let tel = OverlayTelemetry {
                elapsed_secs: 1.,
                ..Default::default()
            };
            for action in [Page(1), Page(0), SkyWars, BedWars, Toggle(35), Search] {
                build_overlay_full_batches(&mut rt, &mut ui, &tel, res, 0., 0., None);
                let hit = ui
                    .hits
                    .iter()
                    .find(|r| matches!(r.action, HitAction::Counter(a) if a == action))
                    .unwrap();
                handle_overlay_input(
                    &mut rt,
                    &ui,
                    &OverlayInput {
                        mouse_x: hit.x + hit.w * 0.5,
                        mouse_y: hit.y + hit.h * 0.5,
                        left_pressed: true,
                        ..Default::default()
                    },
                    "",
                );
                if let Page(i) = action {
                    assert_eq!(rt.counter_page, i);
                }
                if action == SkyWars {
                    assert_eq!(
                        rt.store.profile().get(ModId::ItemCounter).hud.counter_items,
                        SKYWARS_ITEMS
                    );
                }
            }
            assert!(rt.search_focused);
            handle_overlay_input(
                &mut rt,
                &ui,
                &OverlayInput {
                    typed_chars: &['p', 'e', 'a', 'r', 'l'],
                    enter_pressed: true,
                    ..Default::default()
                },
                "",
            );
            assert_eq!(rt.search_query, "counter");
            assert_eq!(
                rt.store.profile().get(ModId::ItemCounter).hud.counter_items,
                [265, 266, 264, 388, 368]
            );
            rt.close();
            rt.store.profile_mut().get_mut(ModId::InventoryHud).enabled = true;
            for mode in [0, 1] {
                let cfg = rt.store.profile_mut().get_mut(ModId::ItemCounter);
                cfg.enabled = true;
                cfg.mode = mode;
                build_overlay_hud_batches(&mut rt, &tel, res, None);
                assert!(rt.hud_rects.iter().any(|r| r.0 == ModId::InventoryHud));
                let &(_, x, y, cw, ch) = rt
                    .hud_rects
                    .iter()
                    .find(|r| r.0 == ModId::ItemCounter)
                    .unwrap();
                assert_eq!(cw > ch, mode == 0);
                assert!((1.0..30.).contains(&(w as f32 - x - cw)));
                assert!((1.0..30.).contains(&(h as f32 - y - ch)));
            }
        }
    }
}
