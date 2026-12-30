//! Account actions and quick folders, anchored to the profile on every signed-in page.
use super::*;

const QUICK_LINKS: [(&str, &str, &str); 5] = [
    ("Screenshots", "Camera", "screenshots"),
    ("Resource packs", "Cube", "resourcepacks"),
    ("Game folder", "Folder", ""),
    ("Join Discord", "Discord", community::DISCORD),
    ("valkclient.com", "Website", community::WEBSITE),
];

// Intercept navigation before egui moves focus into the page behind the popup.
pub(super) fn menu_keys(ctx: &Context, input: &mut RawInput) {
    let menu = Id::new("account-menu");
    if !ctx.memory(|m| m.is_popup_open(menu)) { return; }
    let count = QUICK_LINKS.len() + 1;
    input.events.retain(|event| {
        let Event::Key { key, pressed: true, modifiers, .. } = event else { return true };
        let backwards = match key {
            Key::Tab => modifiers.shift,
            Key::ArrowUp | Key::ArrowLeft => true,
            Key::ArrowDown | Key::ArrowRight => false,
            _ => return true,
        };
        ctx.memory_mut(|m| {
            let from = (0..count).find(|i| m.has_focus(menu.with(*i)));
            let next = if backwards {
                (from.unwrap_or(0) + count - 1) % count
            } else {
                (from.unwrap_or(count - 1) + 1) % count
            };
            m.request_focus(menu.with(next));
        });
        false
    });
}

fn menu_item(ui: &Ui, id: Id, r: Rect, label: &str, web: bool) -> Response {
    let response = ui.interact(r, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let kind = if web { WidgetType::Link } else { WidgetType::Button };
    response.widget_info(|| WidgetInfo::labeled(kind, ui.is_enabled(), label));
    if response.has_focus() {
        ui.painter().rect_stroke(r, buttons::CONTROL_RADIUS, Stroke::new(1.5_f32, palette(ui).accent));
    }
    response
}

impl Desktop {
    pub(super) fn account_menu(&mut self, ui: &Ui, id: Id, trigger: &Response, open: bool, t: f32) {
        let pal = palette(ui);
        let anchor = trigger.rect.right_bottom() + vec2(0., 10. * t);
        let size = vec2(278., 338.);
        let mut manage = false;
        let mut folder = None;
        let mut link = None;
        let panel = Area::new(id)
            .kind(UiKind::Popup)
            .order(Order::Foreground)
            .fixed_pos(anchor)
            .pivot(Align2::RIGHT_TOP)
            .default_size(size)
            .interactable(open)
            .movable(false)
            .show(ui.ctx(), |ui| {
                ui.set_opacity(t);
                if !open {
                    ui.disable();
                }
                let (bounds, _) = ui.allocate_exact_size(size, Sense::hover());
                let p = ui.painter();
                let mut shadow = epaint::RectShape::filled(
                    bounds.translate(vec2(0., 8.)),
                    10.,
                    Color32::from_black_alpha(58),
                );
                shadow.blur_width = 28.;
                let blurred = glass::blur(p, bounds, 10.);
                p.add(shadow);
                let tint = if pal.light {
                    Color32::WHITE.gamma_multiply(if blurred { 0.58 } else { 0.95 })
                } else {
                    rgba(24, 25, 28, if blurred { 125 } else { 242 })
                };
                p.rect(bounds, 10., tint, Stroke::new(1_f32, buttons::edge(pal)));
                let line=pal.ink.gamma_multiply(0.13);
                let at = bounds.min;
                let profile = box_at(at.x + 9., at.y + 9., size.x - 18., 55.);
                let account = menu_item(ui, id.with(0usize), profile, "Manage accounts", false);
                let over = transition(
                    ui.ctx(),
                    account.id,
                    account.hovered() || account.has_focus(),
                    0.12,
                );
                p.rect_filled(profile, buttons::CONTROL_RADIUS, pal.ink.gamma_multiply(0.044+over * 0.07));
                pointer_glow(p,profile,buttons::CONTROL_RADIUS,&account,pal.accent,over*0.14);
                if let Some(active) = self.session.active() {
                    self.heads
                        .draw(p, &self.session.game_root, &active.id, at + vec2(19., 20.));
                    let status=at+vec2(49.,50.);
                    p.circle_filled(status,5.5,pal.bg);
                    p.circle_filled(status,4.,if active.expired{pal.sub}else{pal.green});
                    p.with_clip_rect(Rect::from_min_max(profile.min,profile.max-vec2(33.,0.))).text(
                        at + vec2(65., 26.),
                        Align2::LEFT_CENTER,
                        &active.name,
                        semibold(15.),
                        pal.ink,
                    );
                }
                p.text(
                    at + vec2(65., 46.),
                    Align2::LEFT_CENTER,
                    "Manage accounts",
                    medium(12.5),
                    pal.sub,
                );
                glyph(
                    p,
                    "Next",
                    profile.right_center() - vec2(17. - over * 2., 0.),
                    16.,
                    pal.sub,
                );
                manage = account.clicked();
                p.hline(
                    bounds.left() + 17. ..=bounds.right() - 17.,
                    at.y + 72.,
                    Stroke::new(1_f32, line),
                );
                p.text(
                    at + vec2(20., 91.),
                    Align2::LEFT_CENTER,
                    "Quick access",
                    semibold(12.),
                    pal.sub,
                );
                p.hline(bounds.left() + 17. ..=bounds.right() - 17., at.y + 222., Stroke::new(1_f32, line));
                p.text(at + vec2(20., 241.), Align2::LEFT_CENTER, "Community", semibold(12.), pal.sub);
                for (i, (title, icon, target)) in QUICK_LINKS.into_iter().enumerate() {
                    let web = matches!(target, community::DISCORD | community::WEBSITE);
                    let y = at.y + 104. + 38. * i as f32 + if web { 36. } else { 0. };
                    let row = box_at(at.x + 9., y, size.x - 18., 37.);
                    let item = menu_item(ui, id.with(i + 1), row, title, web);
                    let item = if web { item.on_hover_text(target) } else { item };
                    let hover =
                        transition(ui.ctx(), item.id, item.hovered() || item.has_focus(), 0.12);
                    p.rect_filled(row, buttons::CONTROL_RADIUS, pal.ink.gamma_multiply(hover * 0.09));
                    pointer_glow(p,row,buttons::CONTROL_RADIUS,&item,pal.ink,hover*0.11);
                    let icon_pos = row.left_center() + vec2(23. + hover * 2., 0.);
                    if web {
                        community::icon(p, &self.discord_icon, target, icon_pos, 18., blend(pal.sub, pal.ink, 0.55 + hover * 0.45));
                    } else {
                        glyph(p, icon, icon_pos, 18., blend(pal.sub, pal.ink, 0.55 + hover * 0.45));
                    }
                    p.text(
                        icon_pos + vec2(21., 0.),
                        Align2::LEFT_CENTER,
                        title,
                        medium(14.5),
                        blend(pal.ink, pal.sub, 0.06 * (1. - hover)),
                    );
                    if web {glyph(
                        p,
                        "External",
                        row.right_center() - vec2(17. - hover, hover),
                        15.,
                        blend(pal.sub, pal.accent, hover),
                    );}
                    if item.clicked() {
                        if web { link = Some(target); } else { folder = Some(target); }
                    }
                }
            });
        if !open {
            return;
        }
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        if escape
            || manage
            || folder.is_some()
            || link.is_some()
            || (trigger.clicked_elsewhere() && panel.response.clicked_elsewhere())
        {
            ui.memory_mut(|m| m.close_popup());
            if escape {
                trigger.request_focus();
            }
        }
        if manage {
            self.go(Page::Accounts);
        } else if let Some(url) = link {
            ui.ctx().open_url(OpenUrl::new_tab(url));
        } else if let Some(dir) = folder {
            open_folder_in_explorer(&self.session.game_root.join(dir));
        }
    }

    /// Register last to consume dismiss clicks before they reach the page underneath.
    pub(super) fn account_dismiss_layer(&self, ui: &Ui) {
        let menu = Id::new("account-menu");
        if ui.memory(|m| m.is_popup_open(menu)) {
            let mut r = ui.max_rect();
            r.min.y = 68.;
            ui.interact(r, menu.with("outside"), pointer_click());
        }
    }
}
