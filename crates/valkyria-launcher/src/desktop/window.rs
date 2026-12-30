use super::*;
use egui::viewport::ResizeDirection;

// Let DWM own the outside edge so snap, DPI and maximize use the native shape.
#[cfg(windows)]
pub(super) fn configure(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attr: u32, data: *const u32, len: u32) -> i32;
        fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const [i32; 4]) -> i32;
    }
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: u32 = 2;
    if let Ok(handle) = cc.window_handle()
        && let RawWindowHandle::Win32(win) = handle.as_raw()
    {
        // SAFETY: the creation context owns the live HWND and both calls copy
        // their input synchronously. Older Windows versions ignore unsupported styles.
        unsafe {
            let hwnd = win.hwnd.get();
            DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND, 4);
            DwmExtendFrameIntoClientArea(hwnd, &[1; 4]);
        }
    }
}

fn edge(r: Rect, pos: Pos2) -> Option<(ResizeDirection, CursorIcon)> {
    use ResizeDirection::*;
    if !r.contains(pos) {
        return None;
    }
    let dx = (pos.x - r.left()).min(r.right() - pos.x);
    let dy = (pos.y - r.top()).min(r.bottom() - pos.y);
    let left = pos.x < r.center().x;
    let top = pos.y < r.center().y;
    if dx.min(dy) > 5. {
        return None;
    }
    Some(if dx.max(dy) <= 13. {
        match (left, top) {
            (true, true) => (NorthWest, CursorIcon::ResizeNwSe),
            (false, true) => (NorthEast, CursorIcon::ResizeNeSw),
            (true, false) => (SouthWest, CursorIcon::ResizeNeSw),
            (false, false) => (SouthEast, CursorIcon::ResizeNwSe),
        }
    } else if dx < dy {
        (if left { West } else { East }, CursorIcon::ResizeHorizontal)
    } else {
        (if top { North } else { South }, CursorIcon::ResizeVertical)
    })
}

pub(super) fn resize(ctx: &Context, bounds: Rect) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    if let Some((direction, cursor)) = ctx.pointer_hover_pos().and_then(|pos| edge(bounds, pos)) {
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}

pub(super) fn caption_drag(ui: &Ui, rect: Rect, key: &str, maximized: bool) {
    if rect.width() < 2. {
        return;
    }
    let r = ui.interact(rect, ui.id().with(key), Sense { drag: true, ..pointer_click() });
    if r.double_clicked() {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    } else if r.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

const HEADER_MID: f32 = 35.;
const BRAND_LEFT: f32 = 22.;
const BAR_HEIGHT: f32 = 44.;
const BAR_PADDING: f32 = 4.;
const BAR_INSET: f32 = HEADER_MID - BAR_HEIGHT * 0.5;
const CAPTION_WIDTH: f32 = 40.;
const ACCOUNT_RIGHT_INSET: f32 = BAR_INSET + 3. * CAPTION_WIDTH;
const ACCOUNT_COMPACT: f32 = 62.;
const ACCOUNT_PADDING: f32 = 83.;
const NAV_GAP: f32 = 18.;
const NAV_COMPACT: f32 = 380.;

fn brand_width(w: f32) -> f32 {
    let available = w - ACCOUNT_RIGHT_INSET - ACCOUNT_COMPACT - NAV_COMPACT - 2. * NAV_GAP - BRAND_LEFT;
    (w * 0.14).clamp(116., 188.).min(available.max(100.))
}

fn nav_width(w: f32) -> f32 {
    if w < 1140. { NAV_COMPACT } else { 466. }
}

fn account_bounds(w: f32, name: f32) -> (Rect, bool) {
    let right = w - ACCOUNT_RIGHT_INSET;
    let available = right - BRAND_LEFT - brand_width(w) - nav_width(w) - 2. * NAV_GAP;
    let show_name = w >= 1000. && name + ACCOUNT_PADDING <= available;
    let width = if show_name { name + ACCOUNT_PADDING } else { ACCOUNT_COMPACT };
    (box_at(right - width, BAR_INSET, width, BAR_HEIGHT), show_name)
}

fn nav_bounds(w: f32, account: Rect) -> Rect {
    let mid = (BRAND_LEFT + brand_width(w) + account.left()) * 0.5;
    Rect::from_center_size(pos2(mid.round(), HEADER_MID), vec2(nav_width(w), BAR_HEIGHT))
}

impl Desktop {
    fn navigation(&mut self, ui: &Ui, nav: Rect) {
        let pal = palette(ui);
        let p = ui.painter();
        paint_header_bar(ui, nav, glass::HeaderBar::Navigation);
        let compact = nav.width() == NAV_COMPACT;
        let track = nav.shrink(BAR_PADDING);
        let size = if compact { 13. } else { 14. };
        let icon_space = if compact { 0. } else { 22. };
        let tabs = [
            (Page::Play, "Play", "Play"),
            (Page::Wardrobe, "Wardrobe", "Hanger"),
            (Page::Statistics, "Stats", "Statistics"),
            (Page::Settings, "Settings", "Gear"),
            (Page::Logs, "Logs", "Logs"),
        ];
        let tabs = tabs.map(|(page, label, icon)| {
            let text = p.layout_no_wrap(label.into(), semibold(size), Color32::PLACEHOLDER);
            (page, label, icon, text)
        });
        let content: f32 = tabs.iter().map(|(.., text)| text.size().x + icon_space).sum();
        let padding = (track.width() - content) / tabs.len() as f32;
        let mut left = track.left();
        let items = tabs.map(|(page, label, icon, text)| {
            let r = box_at(left, nav.top(), text.size().x + icon_space + padding, nav.height());
            left = r.right();
            (page, label, icon, text, r)
        });
        if let Some((_, _, _, _, target)) = items.iter().find(|(page, ..)| self.page == *page) {
            let motion = self.session.cfg.animate_background && self.preview.is_none();
            let slide = |id, x| ui.ctx().animate_value_with_time(ui.id().with((id, compact)), x, if motion { 0.17 } else { 0. });
            let width = slide("nav-width", target.width());
            let x = track.left() + slide("nav-center", target.center().x - track.left());
            let marker = Rect::from_center_size(pos2(x, track.center().y), vec2(width, track.height()));
            p.rect_filled(marker, buttons::CONTROL_RADIUS, pal.ink.gamma_multiply(0.14));
        }
        let mut next = None;
        for (page, label, icon, text, r) in items {
            let b = hit(ui, r, page.name());
            let active = self.page == page;
            b.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, active, label));
            let over = header_feedback(ui, r.shrink2(vec2(0., BAR_PADDING)), &b);
            let ink = if active { pal.ink } else { blend(pal.sub, pal.ink, 0.56 + 0.44 * over) };
            let center = r.center() + vec2(0., if b.is_pointer_button_down_on() { 1. } else { 0. });
            let start = center.x - (text.size().x + icon_space) * 0.5;
            if !compact {
                glyph(p, icon, pos2(start + 8., center.y), 16., if active { pal.accent } else { ink });
            }
            p.galley(pos2(start + icon_space, center.y - text.size().y * 0.5), text, ink);
            if b.clicked() { next = Some(page); }
        }
        if let Some(page) = next { self.go(page); }
    }

    pub(super) fn header(&mut self, ui: &mut Ui, w: f32) {
        let pal = palette(ui);
        let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        let p = ui.painter().clone();
        let controls = w - ACCOUNT_RIGHT_INSET;
        let gutter = if max { 0. } else { 5. };
        let profile = self.session.active().filter(|_| {
            !matches!(self.page, Page::Welcome | Page::SignIn | Page::Setup)
        });
        let Some(profile) = profile else {
            if self.page != Page::Welcome {
                let logo_w = (w * 0.13).clamp(134., 185.);
                self.scene.mark(&p, pos2(BRAND_LEFT + logo_w * 0.5, HEADER_MID), logo_w);
            }
            caption_drag(ui, box_at(gutter, gutter, controls - gutter, 66. - gutter), "setup_drag", max);
            window_controls(ui, max);
            return;
        };
        let logo_w = brand_width(w);
        self.scene.mark(&p, pos2(BRAND_LEFT + logo_w * 0.5, HEADER_MID), logo_w);
        let name = &profile.name;
        let name_width = p
            .layout_no_wrap(name.into(), medium(14.), pal.ink)
            .size()
            .x
            .min(w * 0.25);
        let (account, show_name) = account_bounds(w, name_width);
        let resp = hit(ui, account, "profile");
        resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Account menu"));
        let menu = Id::new("account-menu");
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(menu));
        }
        let open = ui.memory(|m| m.is_popup_open(menu));
        let progress = transition(ui.ctx(), menu.with("open"), open, 0.16);
        paint_account_bar(ui, Some(account));
        let active = if self.page == Page::Accounts { 1. } else { progress };
        let face = account.shrink(BAR_PADDING);
        p.rect_filled(face, buttons::CONTROL_RADIUS, pal.ink.gamma_multiply(0.14 * active));
        header_feedback(ui, face, &resp);
        let at = account.min + vec2(7., 6.);
        self.heads
            .draw(&p, &self.session.game_root, &profile.id, at);
        p.circle_filled(at + vec2(31., 31.), 5.5, pal.bg);
        p.circle_filled(
            at + vec2(31., 31.),
            3.8,
            if profile.expired { pal.sub } else { pal.green },
        );
        if show_name {
            p.with_clip_rect(Rect::from_min_max(account.min, account.max - vec2(30., 0.)))
                .text(
                    account.left_center() + vec2(51., 0.),
                    Align2::LEFT_CENTER,
                    name,
                    medium(14.),
                    pal.ink,
                );
        }
        let center = account.right_center() - vec2(15., 0.);
        let turn = emath::Rot2::from_angle(progress * std::f32::consts::PI);
        let arrow = [vec2(-4., -2.), vec2(0., 2.), vec2(4., -2.)].map(|v| center + turn * v);
        p.add(Shape::line(
            arrow.to_vec(),
            Stroke::new(1.5_f32, blend(pal.sub, pal.ink, progress)),
        ));
        if open || progress > 0.001 {
            self.account_menu(ui, menu, &resp, open, progress);
            // Move focus after drawing so the Enter that opened the menu cannot
            // also activate the first item in the same frame.
            if open && resp.clicked() && resp.has_focus() {
                ui.memory_mut(|m| m.request_focus(menu.with(0usize)));
            }
        }
        let nav = nav_bounds(w, account);
        self.navigation(ui, nav);
        caption_drag(ui, box_at(gutter, gutter, nav.left() - gutter - 3., 68. - gutter),
            "header-left", max);
        caption_drag(ui, box_at(nav.right() + 3., gutter, account.left() - nav.right() - 8., 68. - gutter),
            "header-right", max);
        caption_buttons(ui, max);
    }
}

fn caption_bounds(bounds: Rect) -> Rect {
    box_at(bounds.right() - ACCOUNT_RIGHT_INSET, bounds.top() + BAR_INSET, 3. * CAPTION_WIDTH, BAR_HEIGHT)
}

fn paint_header_bar(ui: &Ui, bounds: Rect, bar: glass::HeaderBar) {
    let p = ui.painter();
    let pal = palette(ui);
    glass::header(p, bounds, buttons::PANEL_RADIUS, bar);
    p.rect(bounds, buttons::PANEL_RADIUS, buttons::glass_panel(pal), Stroke::new(1_f32, buttons::edge(pal)));
}

fn header_feedback(ui: &Ui, face: Rect, response: &Response) -> f32 {
    let pal = palette(ui);
    let p = ui.painter();
    let over = transition(ui.ctx(), response.id.with("over"), response.hovered() || response.has_focus(), 0.14);
    let press = if response.is_pointer_button_down_on() { 1. } else { 0. };
    p.rect_filled(face, buttons::CONTROL_RADIUS, pal.ink.gamma_multiply(0.06 * (over + press)));
    pointer_glow(p, face, buttons::CONTROL_RADIUS, response, pal.ink, over * 0.10);
    if response.has_focus() && !response.hovered() {
        p.rect_stroke(face, buttons::CONTROL_RADIUS, Stroke::new(1.5_f32, pal.accent));
    }
    over
}

fn paint_account_bar(ui: &Ui, account: Option<Rect>) {
    let controls = caption_bounds(ui.ctx().screen_rect());
    let bounds = account.map_or(controls, |a| a.union(controls));
    paint_header_bar(ui, bounds, glass::HeaderBar::Account);
    if account.is_some() {
        ui.painter().vline(controls.left(), bounds.top() + 10. ..=bounds.bottom() - 10.,
            Stroke::new(1_f32, buttons::edge(palette(ui))));
    }
}

// The visible strip stays put when maximized. Only the outside hit edges
// extend to the screen corner or stop short of the window resize gutter.
fn caption_target(bounds: Rect, i: usize, max: bool) -> Rect {
    let edge = if max { 0. } else { 6. };
    let controls = caption_bounds(bounds);
    let left = controls.left() + i as f32 * CAPTION_WIDTH;
    let right = if i == 2 { bounds.right() - edge } else { left + CAPTION_WIDTH };
    Rect::from_min_max(pos2(left, bounds.top() + edge), pos2(right, bounds.top() + 2. * HEADER_MID - edge))
}

pub(super) fn window_controls(ui: &Ui, max: bool) {
    paint_account_bar(ui, None);
    caption_buttons(ui, max);
}

fn caption_buttons(ui: &Ui, max: bool) {
    let pal = palette(ui);
    let p = ui.painter();
    for (i, key) in ["Minimize", "Maximize", "Close"].into_iter().enumerate() {
        let target = caption_target(ui.ctx().screen_rect(), i, max);
        let hit = hit(ui, target, key);
        let label = if i == 1 && max { "Restore" } else { key };
        hit.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
        let center = pos2(target.left() + CAPTION_WIDTH * 0.5, target.center().y);
        let tint = if i == 2 { pal.red } else { pal.accent };
        let over = transition(ui.ctx(), hit.id, hit.hovered() || hit.has_focus(), 0.12);
        let down = transition(ui.ctx(), hit.id.with("pressed"), hit.is_pointer_button_down_on(), 0.07);
        let face = Rect::from_center_size(center, Vec2::splat(34. - 2. * down));
        let emphasis = if i == 2 { 0.24 } else { 0.16 };
        p.rect_filled(face, buttons::CONTROL_RADIUS, tint.gamma_multiply(emphasis * over + 0.06 * down));
        if hit.has_focus() && !hit.hovered() {
            p.rect_stroke(face, buttons::CONTROL_RADIUS, Stroke::new(1.5_f32, tint));
        }
        let stroke = Stroke::new(1.45_f32, blend(pal.ink, tint, over));
        match i {
            0 => {
                p.line_segment([center - vec2(6., 0.), center + vec2(6., 0.)], stroke);
            }
            1 if max => {
                p.rect_stroke(
                    Rect::from_center_size(center + vec2(-1., 1.), Vec2::splat(9.)),
                    1.,
                    stroke,
                );
                p.add(Shape::line(
                    vec![
                        center + vec2(-3., -6.),
                        center + vec2(6., -6.),
                        center + vec2(6., 3.),
                    ],
                    stroke,
                ));
            }
            1 => {
                p.rect_stroke(Rect::from_center_size(center, Vec2::splat(11.)), 1., stroke);
            }
            _ => {
                for dy in [-5.5, 5.5] {
                    let v = vec2(5.5, dy);
                    p.line_segment([center - v, center + v], stroke);
                }
            }
        }
        if hit.clicked() {
            ui.ctx().send_viewport_cmd(match i {
                0 => ViewportCommand::Minimized(true),
                1 => ViewportCommand::Maximized(!max),
                _ => ViewportCommand::Close,
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edges_and_corners_exclude_interior() {
        use ResizeDirection::*;
        let bounds = box_at(0., 0., 1120., 700.);
        for (x, y, d) in [
            (0., 0., NorthWest),
            (600., 2., North),
            (1119., 4., NorthEast),
            (1116., 399., East),
            (1111., 699., SouthEast),
            (301., 695., South),
            (3., 692., SouthWest),
            (1., 200., West),
        ] {
            assert_eq!(edge(bounds, pos2(x, y)).unwrap().0, d);
        }
        assert!(edge(bounds, pos2(1100., 34.)).is_none());
        assert!(edge(bounds, pos2(80., 101.)).is_none());
    }

    fn frame(ctx: &Context, events: Vec<Event>, max: bool) -> Vec<ViewportCommand> {
        let bounds = box_at(0., 0., 1120., 700.);
        let input = RawInput {
            screen_rect: Some(bounds),
            events,
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            CentralPanel::default()
                .frame(Frame::none())
                .show(ctx, |ui| {
                    caption_drag(ui, box_at(500., 5., 250., 60.), "header_drag", max);
                    window_controls(ui, max);
                    resize(ctx, bounds);
                });
        });
        output.viewport_output[&ViewportId::ROOT].commands.clone()
    }
    fn button_event(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }
    fn click(ctx: &Context, x: f32, max: bool) -> Vec<ViewportCommand> {
        let pos = pos2(x, HEADER_MID);
        frame(
            ctx,
            vec![Event::PointerMoved(pos), button_event(pos, true)],
            max,
        );
        frame(ctx, vec![button_event(pos, false)], max)
    }
    #[test]
    fn caption_targets_follow_the_upper_right_corner() {
        for width in [850., 1180., 1920.] {
            let frame = box_at(0.,0.,width,740.);
            for max in [false,true] {
                let last=caption_target(frame,2,max);
                let gap=if max {0.} else {6.};
                assert_eq!(last.right_top(),pos2(width-gap,gap));
                for i in 0..3 {
                    let target=caption_target(frame,i,max);
                    assert_eq!(target.center().y, HEADER_MID);
                    assert!(edge(frame,target.center()).is_none());
                }
            }
        }
    }

    #[test]
    fn profile_and_caption_buttons_share_a_bar_without_overlapping() {
        for w in [840., 999., 1000., 1180., 1910.] {
            let frame = box_at(0., 0., w, 740.);
            let controls = caption_bounds(frame);
            for name in [42., 77., 256.] {
                let (account, _) = account_bounds(w, name);
                assert_eq!(account.right_top(), controls.left_top());
                assert_eq!(account.right_bottom(), controls.left_bottom());
                assert_eq!(frame.right() - controls.right(), controls.top());
                for max in [false, true] {
                    let mut right = account.right();
                    for i in 0..3 {
                        let target = caption_target(frame, i, max);
                        assert_eq!(target.left(), right);
                        assert_eq!(target.center().y, account.center().y);
                        right = target.right();
                    }
                    assert_eq!(right, w - if max { 0. } else { 6. });
                }
            }
        }
    }

    #[test]
    fn titlebar_buttons_issue_native_commands() {
        for (x, max, expected) in [
            (1009., false, ViewportCommand::Minimized(true)),
            (1050., false, ViewportCommand::Maximized(true)),
            (1050., true, ViewportCommand::Maximized(false)),
            (1091., false, ViewportCommand::Close),
            (1073., false, ViewportCommand::Close),
            (1109., true, ViewportCommand::Close),
        ] {
            let ctx = Context::default();
            frame(&ctx, vec![], max);
            assert!(click(&ctx, x, max).contains(&expected));
        }
    }

    #[test]
    fn navigation_keeps_clear_of_logo_and_account_controls() {
        for w in (840..=1920).map(|w| w as f32) {
            for name in [34., 80., 180., 330.] {
                let (account, show_name) = account_bounds(w, name);
                let nav = nav_bounds(w, account);
                let left = nav.left() - BRAND_LEFT - brand_width(w);
                let right = account.left() - nav.right();
                assert!((left - right).abs() <= 1.001);
                assert!(left.min(right) >= NAV_GAP - 0.501);
                assert_eq!(nav.y_range(), account.y_range());
                assert_eq!(nav.center().y, HEADER_MID);
                assert!(nav.bottom() < 68.);
                if show_name {
                    assert!(account.width() >= name + ACCOUNT_PADDING);
                }
            }
        }
    }

    #[test]
    fn caption_double_click_drag_and_resize() {
        let ctx = Context::default();
        frame(&ctx, vec![], false);
        assert!(click(&ctx, 600., false).is_empty());
        assert!(click(&ctx, 600., false).contains(&ViewportCommand::Maximized(true)));
        let pos = pos2(600., 34.);
        frame(&ctx, vec![button_event(pos, true)], false);
        let drag = frame(&ctx, vec![Event::PointerMoved(pos + vec2(35., 0.))], false);
        assert!(drag.contains(&ViewportCommand::StartDrag));
        let ctx = Context::default();
        let pos = pos2(1119., 699.);
        let out = frame(
            &ctx,
            vec![Event::PointerMoved(pos), button_event(pos, true)],
            false,
        );
        assert!(out.contains(&ViewportCommand::BeginResize(ResizeDirection::SouthEast)));
    }
}
