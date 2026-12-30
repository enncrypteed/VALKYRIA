//! Modal search. Keep the existing page and its filters intact until a result is opened.
use super::canvas::LabelRole;
use super::{
    HitAction, HitRegion, INK, INK_2, OverlayActionOutput, OverlayInput, OverlayUiState, WHITE,
    actions,
    canvas::Canvas,
    catalog,
    icons::{self, IconKind, draw_icon},
    menu,
    motion::{alpha, mix},
    native::Theme,
};
use crate::overlay_state::{
    KeybindSlot, ModCategory, ModId, OverlayPage, OverlayRuntime, pretty_key_name,
};

const ROWS: usize = 6;

#[derive(Clone, Debug)]
struct Entry {
    label: &'static str,
    hint: String,
    icon: IconKind,
    action: HitAction,
    setting: Option<&'static str>,
}

#[derive(Clone, Debug)]
pub(super) struct Palette {
    query: String,
    entries: Vec<Entry>,
    selected: usize,
    first: usize,
    pointer: [f32; 2],
    opened: f64,
}

fn entries(rt: &OverlayRuntime, query: &str) -> Vec<Entry> {
    let q = query.trim().to_lowercase();
    let mut list = Vec::new();
    for (name, alias, icon, action) in [
        (
            "All mods",
            "все моды",
            IconKind::Grid,
            HitAction::SelectCategory(ModCategory::All),
        ),
        (
            "Preferences",
            "настройки тема интерфейс поиск search theme",
            IconKind::Gear,
            HitAction::NavPage(OverlayPage::Preferences),
        ),
        (
            "Edit HUD",
            "редактор худ",
            IconKind::Layout,
            HitAction::EnterEditor,
        ),
        (
            "Keybinds",
            "бинды клавиши",
            IconKind::Keyboard,
            HitAction::NavPage(OverlayPage::Keybinds),
        ),
        (
            "Wardrobe",
            "cosmetics accessories outfits wings capes",
            IconKind::Shield,
            HitAction::NavPage(OverlayPage::Wardrobe),
        ),
        (
            "Profiles",
            "профили",
            IconKind::User,
            HitAction::NavPage(OverlayPage::Profiles),
        ),
        (
            "Radio",
            "music stations радио музыка",
            IconKind::Signal,
            HitAction::NavPage(OverlayPage::Radio),
        ),
        (
            "Favorites",
            "избранное",
            IconKind::Plus,
            HitAction::SelectCategory(ModCategory::Favorites),
        ),
    ] {
        if q.is_empty() || name.to_ascii_lowercase().contains(&q) || alias.contains(&q) {
            list.push(Entry {
                label: name,
                hint: "Page".into(),
                icon,
                action,
                setting: None,
            });
        }
    }
    if q.is_empty() {
        return list;
    }
    for item in super::wardrobe::GEAR.into_iter().chain(super::wardrobe::ITEMS).chain(super::wardrobe::bundled()) {
        if item.retired() { continue; }
        let name = item.details().0;
        if name.to_lowercase().contains(&q) {
            list.push(Entry { label:name, hint:"Try on".into(), icon:IconKind::Shield,
                action:HitAction::Wardrobe(super::wardrobe::Action::Try(item)), setting:None });
        }
    }
    for name in rt.store.profiles.keys() {
        if name.to_lowercase().contains(&q) {
            list.push(Entry { label:"Use profile", hint:name.chars().take(24).collect(), icon:IconKind::User,
                action:HitAction::SelectProfile(name.clone()), setting:None });
        }
    }
    for id in ModId::ALL {
        if !rt.library().includes(id) {
            continue;
        }
        let name = id.meta().name;
        let term = q
            .strip_prefix(&name.to_ascii_lowercase())
            .unwrap_or(&q)
            .trim_start_matches([' ', '/', ':', '>']);
        let start = list.len();
        if term.chars().count() >= 3 {
            for &(label, alias) in menu::setting_index(id) {
                if label.to_ascii_lowercase().contains(term) || alias.contains(term) {
                    list.push(Entry {
                        label,
                        hint: name.into(),
                        icon: icons::mod_icon(id),
                        action: HitAction::OpenModSettings(id),
                        setting: Some(label),
                    });
                }
            }
        }
        if (list.len() == start && menu::matches_query(id, &q))
            || name.to_ascii_lowercase().contains(&q)
        {
            list.push(Entry {
                label: name,
                hint: "Mod".into(),
                icon: icons::mod_icon(id),
                action: HitAction::OpenModSettings(id),
                setting: None,
            });
        }
    }
    for slot in KeybindSlot::ALL.into_iter().chain(
        rt.store
            .bindings()
            .mod_toggles
            .keys()
            .copied()
            .map(KeybindSlot::ModToggle),
    ) {
        if !rt.available_binding(slot) || rt.keybind_value(slot).is_empty() {
            continue;
        }
        let key = pretty_key_name(rt.keybind_value(slot));
        let label = slot.label();
        if key.to_lowercase().contains(&q) || label.to_ascii_lowercase().contains(&q) {
            list.push(Entry {
                label,
                hint: format!("Keybind  ·  {key}"),
                icon: IconKind::Keyboard,
                action: match slot {
                    KeybindSlot::ModToggle(id) => HitAction::OpenModSettings(id),
                    _ => HitAction::NavPage(OverlayPage::Keybinds),
                },
                setting: None,
            });
        }
    }
    list.sort_by_key(|r| {
        let title = r.label.to_lowercase();
        (
            title != q,
            !title.starts_with(&q),
            !title.contains(&q),
            r.setting.is_none(),
        )
    });
    list
}

pub(super) fn open(rt: &mut OverlayRuntime, i: &OverlayInput<'_>) {
    rt.option_focus = false;
    rt.search_focused = false;
    rt.dragging_slider = None;
    rt.dragging_glass = false;
    rt.studio.palette = Some(Palette {
        query: String::new(),
        entries: entries(rt, ""),
        selected: 0,
        first: 0,
        pointer: [i.mouse_x, i.mouse_y],
        opened: i.now_secs,
    });
    rt.invalidate();
}

fn visible_setting(rt: &OverlayRuntime, id: ModId, label: &'static str) -> &'static str {
    let cfg = rt.store.profile().get(id);
    match (id, label) {
        (ModId::TimeChanger,"Hour"|"Minute") if cfg.mode!=4 => "Sky",
        (ModId::WeatherChanger,"Intensity") if cfg.mode==0 => "Sky",
        (ModId::ItemPhysics, "Yaw") if !cfg.items.item_fixed_yaw => "Fixed orientation",
        (ModId::ItemPhysics, "Bounce height") if !cfg.items.bounce => "Bounce on impact",
        (ModId::ItemPhysics, "Landing time") if !cfg.items.bounce && !cfg.items.settle => {
            "Smooth landing"
        }
        (ModId::BlockHighlight, "Bottom color") if !cfg.effects.outline_gradient => {
            "Vertical gradient"
        }
        (ModId::BlockHighlight, "Fill color") if !cfg.effects.custom_fill => "Separate fill color",
        (ModId::BlockHighlight, "RGB speed") if !cfg.style.chroma => "Outline color",
        _ => label,
    }
}

pub(super) fn input(
    rt: &mut OverlayRuntime,
    ui: &OverlayUiState,
    i: &OverlayInput<'_>,
    host: &str,
    out: &mut OverlayActionOutput,
) {
    let Some(mut p) = rt.studio.palette.take() else {
        return;
    };
    if i.escape_pressed || (i.ctrl_down && i.last_pressed_key == Some("KeyK")) {
        rt.invalidate();
        return;
    }
    let mut changed = false;
    let previous = p.selected;
    if i.ctrl_down && i.last_pressed_key == Some("KeyA") {
        changed = !p.query.is_empty();
        p.query.clear();
    }
    if i.backspace_pressed {
        changed |= p.query.pop().is_some();
    }
    for ch in i
        .typed_chars
        .iter()
        .copied()
        .chain(i.paste_text.unwrap_or("").chars())
    {
        if !ch.is_control() && p.query.chars().count() < 60 {
            changed = true;
            p.query.push(ch);
        }
    }
    let pointer = [i.mouse_x, i.mouse_y];
    let hit = ui
        .hits
        .iter()
        .rev()
        .find(|r| r.contains(pointer[0], pointer[1]));
    if changed {
        p.entries = entries(rt, &p.query);
        p.selected = 0;
        p.first = 0;
    } else if let Some(HitAction::QuickResult(index)) = hit.map(|r| &r.action) {
        if (p.pointer != pointer || i.left_pressed) && *index < p.entries.len() {
            p.selected = *index;
        }
    }
    p.pointer = pointer;
    if i.left_pressed
        && !matches!(
            hit.map(|r| &r.action),
            Some(HitAction::ModalConsume | HitAction::QuickResult(_))
        )
    {
        rt.invalidate();
        return;
    }
    let step = match i.last_pressed_key {
        Some("ArrowDown") => 1,
        Some("ArrowUp") => -1,
        _ => -i.scroll_delta.signum(),
    };
    p.selected = p
        .selected
        .saturating_add_signed(step as isize)
        .min(p.entries.len().saturating_sub(1));
    p.first = p
        .first
        .min(p.selected)
        .max((p.selected + 1).saturating_sub(ROWS));
    if (i.enter_pressed
        || (i.left_pressed && matches!(hit.map(|r| &r.action), Some(HitAction::QuickResult(_)))))
        && let Some(entry) = p.entries.get(p.selected)
    {
        if let HitAction::OpenModSettings(id) = entry.action {
            if rt.page != OverlayPage::Mods || rt.active_mod_settings.is_some() {
                rt.scroll_y = 0.;
            }
            rt.page = OverlayPage::Mods;
            rt.native_selected = id;
        } else if matches!(entry.action, HitAction::SelectCategory(_)) {
            rt.search_query.clear();
        }
        if matches!(entry.action,HitAction::Wardrobe(super::wardrobe::Action::Try(_))) {
            actions::apply(HitAction::NavPage(OverlayPage::Wardrobe),rt,i,host,out);
            super::wardrobe::apply(rt,super::wardrobe::Action::Filter(0),i);
        }
        actions::apply(entry.action.clone(), rt, i, host, out);
        if let (HitAction::OpenModSettings(id), Some(label)) = (&entry.action, entry.setting) {
            rt.option_search = visible_setting(rt, *id, label).to_owned();
        }
        rt.invalidate();
        return;
    }
    if changed || previous != p.selected || i.left_pressed {
        rt.invalidate();
    }
    rt.studio.palette = Some(p);
}

pub(super) fn draw(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    rt: &OverlayRuntime,
    [width, height]: [f32; 2],
    dp: f32,
    now: f64,
) {
    let Some(p) = &rt.studio.palette else { return };
    let s = dp.min(width / 610.).min(height / 440.);
    let w = 564. * s;
    let x = (width - w) * 0.5;
    // Anchor the input so the field stays still as results shrink.
    let rows = if p.entries.is_empty() {
        3
    } else {
        p.entries.len().min(ROWS)
    };
    let footer = 76. + rows as f32 * 46.;
    let h = (footer + 46.) * s;
    let y = (height - 398. * s) * 0.39;
    let theme = Theme::new(rt);
    let accent = catalog::accent(rt);
    let frame = [x, y, w, h];
    let mark = c.vertex_mark();
    c.push_solid(|d| d.push_rect(0., 0., width, height, [0.012, 0.012, 0.028, 0.52]));
    c.shadow(frame, 18. * s, 24. * s, 0.33);
    c.panel(frame, 18. * s, s, theme.base, alpha(accent, 0.32));
    ui.hits.push(HitRegion::new([x, y, w, h], HitAction::ModalConsume));
    let mid = y + 32. * s;
    draw_icon(c, IconKind::Search, x + 30. * s, mid, 22. * s, accent);
    let tx = x + 53. * s;
    let mut text = p.query.as_str();
    while !text.is_empty() && c.measure(17. * s, false, true, text) > w - 116. * s {
        text = &text[text.chars().next().unwrap().len_utf8()..];
    }
    c.text(
        tx,
        mid - 8.5 * s,
        17. * s,
        false,
        true,
        text,
        INK,
        false,
    );
    if rt.store.prefs.reduce_motion || now.fract() < 0.6 {
        let caret = tx + c.measure(17. * s, false, true, text);
        c.push_solid(|d| d.push_rect(caret - 1. * s, mid - 10. * s, s.max(1.), 20. * s, accent));
    }
    draw_icon(c, IconKind::Close, x + w - 28. * s, mid, 18. * s, INK_2);
    ui.hits.push(HitRegion::new([x + w - 48. * s, y + 11. * s, 40. * s, 42. * s], HitAction::QuickSearch));
    for line in [62., footer] {
        c.push_solid(|d| {
            d.push_rect(
                x + 15. * s,
                y + line * s,
                w - 30. * s,
                s.max(1.),
                alpha(INK_2, 0.15),
            )
        });
    }
    for (row, entry) in p.entries.iter().skip(p.first).take(ROWS).enumerate() {
        let index = row + p.first;
        let top = y + (70. + row as f32 * 46.) * s;
        let on = index == p.selected;
        if on {
            c.panel(
                [x + 10. * s, top, w - 20. * s, 43. * s],
                10. * s,
                s,
                mix(theme.base, accent, 0.16),
                alpha(accent, 0.18),
            );
        }
        let ink = if on { accent } else { INK_2 };
        draw_icon(c, entry.icon, x + 33. * s, top + 21.5 * s, 19. * s, ink);
        let match_ink = super::widgets::search_ink(accent, c.light);
        let hint_w = c.measure(13. * s, false, true, &entry.hint);
        let right = x+w-25.*s-hint_w;
        let px = 15.*s;
        let px = px * ((right-tx-16.*s)/c.measure(px,true,true,entry.label).max(1.)).clamp(0.65,1.);
        let term = if entry.setting.is_some() {
            menu::option_term(&p.query,&entry.hint)
        } else { p.query.trim() };
        c.matched_label(tx,top+21.5*s-px*0.5,px,LabelRole::Label,entry.label,
            if on { WHITE } else { alpha(INK,0.90) },term,match_ink,LabelRole::Section);
        c.label(right,top+15.*s,13.*s,LabelRole::Description,&entry.hint,
            if on {match_ink} else {alpha(INK_2,0.90)});
        ui.hits.push(HitRegion::new([x + 10. * s, top, w - 20. * s, 43. * s], HitAction::QuickResult(index)));
    }
    if p.entries.is_empty() {
        c.text_centered_in(
            x,
            y + 97. * s,
            w,
            50. * s,
            18. * s,
            true,
            true,
            "No results",
            INK,
            false,
        );
        c.text_centered_in(
            x,
            y + 139. * s,
            w,
            35. * s,
            14. * s,
            false,
            true,
            "Try a mod name or a shorter search",
            INK_2,
            false,
        );
    }
    let count = if p.entries.is_empty() {
        "0 results".to_owned()
    } else {
        format!("{} / {}", p.selected + 1, p.entries.len())
    };
    c.label(x + 22.*s, y + (footer+17.)*s,13.*s,LabelRole::Value,&count,accent);
    let help = "Arrows   Select       Enter   Open       Esc   Close";
    let size = c.measure(13. * s, false, true, help);
    c.text(
        x + w - 22. * s - size,
        y + (footer + 17.) * s,
        13. * s,
        false,
        true,
        help,
        INK_2,
        false,
    );
    if !rt.store.prefs.reduce_motion {
        let fade = ((now - p.opened) * 9.).clamp(0.2, 1.) as f32;
        c.modulate_since(mark, |_| fade);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        modern_font::ModernFontAtlas,
        overlay_state::{OverlayRuntime, OverlayTelemetry, SidebarLayout},
        overlay_ui::{PrefField, build_overlay_full_batches, handle_overlay_input},
        vanilla_hud::ScaledResolution,
    };

    #[test]
    fn search_toggle_and_palette_work_across_layouts() {
        let font = ModernFontAtlas::try_load_bundled().unwrap();
        for layout in [
            SidebarLayout::Auto,
            SidebarLayout::Wide,
            SidebarLayout::Compact,
            SidebarLayout::Icons,
        ] {
            for native in [true, false] {
                for (w, h) in [(854, 480), (1440, 840), (2560, 1385)] {
                    let mut rt = OverlayRuntime::default();
                    rt.open_menu();
                    rt.store.prefs.native_menu = native;
                    rt.store.prefs.sidebar_layout = layout;
                    rt.page = OverlayPage::Preferences;
                    let mut ui = OverlayUiState::default();
                    let draw = |rt: &mut OverlayRuntime, ui: &mut OverlayUiState, t| {
                        build_overlay_full_batches(
                            rt,
                            ui,
                            &OverlayTelemetry {
                                elapsed_secs: t,
                                ..Default::default()
                            },
                            ScaledResolution::new(w, h, 0, false),
                            -1.,
                            -1.,
                            Some(&font),
                        );
                    };
                    let click =
                        |rt: &mut OverlayRuntime, ui: &OverlayUiState, region: &HitRegion, t| {
                            handle_overlay_input(
                                rt,
                                ui,
                                &OverlayInput {
                                    mouse_x: region.x + region.w * 0.8,
                                    mouse_y: region.y + region.h / 2.,
                                    left_pressed: true,
                                    now_secs: t,
                                    ..Default::default()
                                },
                                "",
                            );
                        };
                    draw(&mut rt, &mut ui, 1.);
                    assert!(
                        !ui.hits
                            .iter()
                            .any(|r| matches!(r.action, HitAction::QuickSearch))
                    );
                    let toggle = ui
                        .hits
                        .iter()
                        .find(|r| {
                            matches!(r.action, HitAction::TogglePref(PrefField::SidebarSearch))
                        })
                        .unwrap();
                    click(&mut rt, &ui, toggle, 1.1);
                    assert!(rt.store.prefs.sidebar_search);
                    let saved: crate::overlay_state::OverlayStore =
                        serde_json::from_slice(&serde_json::to_vec(&rt.store).unwrap()).unwrap();
                    assert!(saved.prefs.sidebar_search);
                    draw(&mut rt, &mut ui, 1.2);
                    let row = ui
                        .hits
                        .iter()
                        .find(|r| matches!(r.action, HitAction::QuickSearch))
                        .unwrap();
                    assert!(row.x >= 0. && row.y >= 0. && row.x + row.w <= w as f32);
                    for r in &ui.hits {
                        if matches!(
                            r.action,
                            HitAction::SelectCategory(_)
                                | HitAction::NavPage(_)
                                | HitAction::EnterEditor
                        ) {
                            assert!(
                                r.y >= row.y + row.h - 0.1
                                    || r.y + r.h <= row.y + 0.1
                                    || r.x >= row.x + row.w
                            );
                        }
                    }
                    click(&mut rt, &ui, row, 1.3);
                    assert!(rt.studio.palette.is_some());
                    draw(&mut rt, &mut ui, 1.5);
                    assert!(ui.hits.iter().all(|r| matches!(
                        r.action,
                        HitAction::QuickResult(_)
                            | HitAction::QuickSearch
                            | HitAction::ModalConsume
                    )));
                    handle_overlay_input(
                        &mut rt,
                        &ui,
                        &OverlayInput {
                            escape_pressed: true,
                            ..Default::default()
                        },
                        "",
                    );
                    assert_eq!(rt.page, OverlayPage::Preferences);
                    assert!(rt.studio.palette.is_none());
                    handle_overlay_input(
                        &mut rt,
                        &ui,
                        &OverlayInput {
                            ctrl_down: true,
                            last_pressed_key: Some("KeyK"),
                            now_secs: 2.,
                            ..Default::default()
                        },
                        "",
                    );
                    handle_overlay_input(
                        &mut rt,
                        &ui,
                        &OverlayInput {
                            paste_text: Some("градиент"),
                            ..Default::default()
                        },
                        "",
                    );
                    draw(&mut rt, &mut ui, 2.2);
                    let first = ui
                        .hits
                        .iter()
                        .find(|r| matches!(r.action, HitAction::QuickResult(0)))
                        .unwrap();
                    click(&mut rt, &ui, first, 2.3);
                    assert_eq!(rt.page, OverlayPage::Mods);
                    assert_eq!(rt.active_mod_settings, Some(ModId::BlockHighlight));
                    assert_eq!(rt.option_search, "Vertical gradient");
                    draw(&mut rt, &mut ui, 2.5);
                }
            }
        }
    }

    #[test]
    fn search_lists_multiple_options_and_only_available_keybinds() {
        let rt = OverlayRuntime::default();
        let hits = entries(&rt, "block highlight outline");
        assert!(hits.iter().any(|e| e.setting == Some("Outline opacity")));
        assert!(hits.iter().any(|e| e.setting == Some("Outline width")));
        assert!(
            entries(&rt, "zoom")
                .iter()
                .any(|e| e.hint.starts_with("Keybind"))
        );
        assert!(
            entries(&rt, "поиск")
                .iter()
                .any(|e| e.label == "Preferences")
        );
    }

    #[test]
    fn keyboard_and_misses_do_not_leak_into_page_filters() {
        let mut rt = OverlayRuntime::default();
        rt.store.prefs.sidebar_search = true;
        rt.open_menu();
        rt.search_query = "fps".to_owned();
        let ui = OverlayUiState::default();
        let send = |rt: &mut OverlayRuntime, i: OverlayInput<'_>| {
            handle_overlay_input(rt, &ui, &i, "");
        };
        let shortcut = || OverlayInput {
            ctrl_down: true,
            last_pressed_key: Some("KeyK"),
            ..Default::default()
        };
        send(&mut rt, shortcut());
        send(
            &mut rt,
            OverlayInput {
                typed_chars: &['🙂', '空'],
                enter_pressed: true,
                ..Default::default()
            },
        );
        assert!(rt.studio.palette.as_ref().unwrap().entries.is_empty());
        send(&mut rt, shortcut());
        assert!(rt.studio.palette.is_none());
        assert_eq!(rt.search_query, "fps");
        send(&mut rt, shortcut());
        send(
            &mut rt,
            OverlayInput {
                last_pressed_key: Some("ArrowDown"),
                ..Default::default()
            },
        );
        send(
            &mut rt,
            OverlayInput {
                enter_pressed: true,
                ..Default::default()
            },
        );
        assert_eq!(rt.page, OverlayPage::Preferences);
        send(&mut rt, shortcut());
        rt.close();
        assert!(rt.studio.palette.is_none());
    }
}
