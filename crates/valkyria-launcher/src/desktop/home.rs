use super::*;

#[path = "launch_button.rs"]
mod launch;
use launch::{Action, launch_button};

pub(super) fn margin(w: f32) -> f32 {
    (w * 0.041).clamp(30., 92.).round()
}

fn edition_card(ui: &Ui, r: Rect, title: &str, next: bool, selected: bool, enabled: bool) -> bool {
    let pal = palette(ui);
    let response = if enabled {
        hit(ui, r, title)
    } else {
        ui.interact(r, ui.id().with(title), Sense::hover())
    };
    let active = transition(ui.ctx(), response.id.with("selected"), selected, 0.18);
    let hover = transition(
        ui.ctx(),
        response.id.with("hover"),
        enabled && (response.hovered() || response.has_focus()),
        0.13,
    );
    let p = ui.painter();
    let radius = buttons::PANEL_RADIUS;
    let tint = blend(buttons::surface(pal), pal.selected, 0.60 * active + 0.18 * hover);
    let border = blend(buttons::edge(pal), pal.accent, 0.95 * active + 0.3 * hover * (1. - active));
    p.rect(r, radius, tint, Stroke::new(1. + 0.5 * active, border));
    let compact = r.width() < 154.;
    let x = if compact { 12. } else { 16. };
    let at = r.left_center() + vec2(x, 0.);
    p.text(at - vec2(0., 10.), Align2::LEFT_CENTER, title,
        semibold(if compact { 16. } else { 18. }), pal.ink);
    p.text(at + vec2(0., 11.), Align2::LEFT_CENTER,
        if next { "Coming soon" } else { "Muninn" },
        medium(if compact { 12. } else { 13. }), blend(pal.sub, pal.ink, 0.26));
    let mark = r.right_center() - vec2(x + 7., 0.);
    let symbol = if selected { "Check" } else if next { "Clock" } else { "Cube" };
    glyph(p, symbol, mark, 17., blend(pal.sub, pal.accent, active.max(hover)));
    if response.has_focus() {
        p.rect_stroke(r.expand(3.), radius + 3., Stroke::new(1_f32, pal.accent));
    }
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::SelectableLabel, enabled, selected, title)
    });
    response.clicked()
}

impl Desktop {
    pub(super) fn welcome(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let pal = palette(ui);
        let s = (w / 1180.).min(h / 730.).clamp(0.78, 1.5);
        let width = (288. * s).clamp(256., 350.);
        let cx = w * 0.5;
        let x = cx - width * 0.5;
        let mid = h * 0.49;
        let mark = 402. * s;
        let title = pos2(cx, mid - 73. * s);
        let rise = (1. - self.phase).powi(3) * 13.;
        let p = ui.painter().clone();
        let reveal = 1. - (1. - (self.phase / 0.76).min(1.)).powi(2);
        let mut clip = p.clip_rect();
        clip.max.x = title.x - mark * 0.55 + reveal * mark * 1.1;
        self.scene
            .mark(&p.with_clip_rect(clip), title + vec2(0., rise), mark);
        let mut below = ui.new_child(
            UiBuilder::new()
                .id_salt("welcome-actions")
                .max_rect(ui.max_rect()),
        );
        below.set_opacity(((self.phase - 0.18) / 0.67).clamp(0., 1.));
        let p = below.painter().clone();
        let intro = if self.session.profiles.is_empty() {
            "Sign in to play Minecraft Java Edition"
        } else {
            "Choose an account to play"
        };
        p.text(
            pos2(cx, mid + 1. * s + rise),
            Align2::CENTER_CENTER,
            intro,
            medium((17. * s).clamp(15., 21.)),
            pal.ink,
        );
        let r = box_at(x, mid + 43. * s + rise, width, (52. * s).clamp(46., 64.));
        if launch_button(
            &mut below,
            r,
            Action::Login(self.session.accounts.is_some()),
            self.session.cfg.animate_background,
            self.clock as f64,
        ) {
            self.begin_login();
        }
        if !self.session.profiles.is_empty() {
            let other = box_at(x, r.bottom() + 12., r.width(), 40.);
            let pick = hit(&below, other, "choose-saved");
            let hover = transition(ui.ctx(), pick.id, pick.hovered() || pick.has_focus(), 0.14);
            landscape::frosted(&below,other,11.,&pick,hover);
            glyph(
                &p,
                "User",
                other.left_center() + vec2(23., 0.),
                17.,
                pal.accent,
            );
            glyph(
                &p,
                "Next",
                other.right_center() - vec2(22. - hover * 2., 0.),
                16.,
                pal.sub,
            );
            p.text(
                other.center(),
                Align2::CENTER_CENTER,
                "Use a saved account",
                medium(14.),
                pal.ink,
            );
            if pick.clicked() {
                self.go(Page::Accounts);
            }
        } else if self.session.accounts.is_none() {
            p.text(
                r.left_bottom() + vec2(0., 22.),
                Align2::LEFT_CENTER,
                "Account storage unavailable",
                medium(13.),
                pal.red,
            );
        }
        self.discord_link(ui, pos2(98., h - 41.), true);
        let link = box_at(w - 167., h - 60., 145., 38.);
        let replay = hit(ui, link, "replay-onboarding");
        let hot=transition(ui.ctx(),replay.id,replay.hovered()||replay.has_focus(),0.15);
        landscape::frosted(ui,link,11.,&replay,hot);
        glyph(&p,"Review",link.left_center()+vec2(23.,0.),17.,pal.ink);
        p.text(link.center()+vec2(11.,0.), Align2::CENTER_CENTER, "Review setup", semibold(13.5), pal.ink);
        if replay.clicked() {
            self.review.replay(&self.session.cfg);
        }
    }

    pub(super) fn home(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let pal = palette(ui);
        let p = ui.painter().clone();
        let s = (w / 1180.).min(h / 740.).clamp(0.76, 1.34);
        let left = margin(w);
        let bh = (58. * s).clamp(50., 70.).round();
        let total = (352. * s).clamp(280., 450.).round();
        let gap = (8. * s).round();
        let card_h = (68. * s).clamp(58., 82.).round();
        let card_w = (total - gap) * 0.5;
        let first = box_at(left, h - (h * 0.053).clamp(26., 60.) - card_h, card_w, card_h);
        let second = first.translate(vec2(card_w + gap, 0.));
        let y = (h * 0.446 + 13. * (1. - self.phase).powi(3))
            .min(first.top() - bh - 65. * s - 78.)
            .round();
        let title = if self.preview_26 { "26.4" } else { "Muninn" };
        let face = display((72. * s).round());
        let title_y = y - 33. * s;
        p.text(
            pos2(left - 4. * s, title_y),
            Align2::LEFT_CENTER,
            title,
            face,
            pal.ink,
        );
        let tag_y = (y - 99. * s).round();
        let rule = (24. * s).round();
        p.rect_filled(box_at(left, tag_y - 1.5, rule, 3.), 1.5, pal.accent);
        let eyebrow = pos2(left + rule + 10., tag_y);
        let mut job = egui::text::LayoutJob::simple_singleline(
            if self.preview_26 {
                "MINECRAFT   /   PREVIEW"
            } else {
                "MINECRAFT   /   1.8.9"
            }
            .into(),
            semibold((12. * s).clamp(11., 16.)),
            pal.sub,
        );
        job.sections[0].format.extra_letter_spacing = 1.55 * s;
        let label = p.layout_job(job);
        p.galley_with_override_text_color(
            eyebrow - vec2(0., label.size().y * 0.5),
            label,
            blend(pal.ink, pal.sub, 0.38),
        );
        let count = self.browse.included_count();
        let mut x = left;
        let mut open = None;
        let mut stat = |icon: &str, value: &str, dest: Option<(Page, &str)>| {
            let at = pos2(x, y + 25. * s);
            if x > left {
                p.vline((x - 15. * s).round(), at.y - 7. * s..=at.y + 7. * s,
                    Stroke::new(1_f32, pal.sub.gamma_multiply(0.45)));
            }
            let text = p.layout_no_wrap(value.into(), medium((15. * s).clamp(13., 18.)), pal.ink);
            let width = 26. * s + text.size().x;
            let mut over = 0.;
            if let Some((page, hint)) = dest {
                let r = box_at(at.x - 7., at.y - 16., width + 14., 32.);
                let b = hit(ui, r, hint);
                b.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, hint));
                over = transition(
                    ui.ctx(),
                    b.id.with("hover"),
                    b.hovered() || b.has_focus(),
                    0.14,
                );
                p.rect_filled(r, buttons::CONTROL_RADIUS, pal.ink.gamma_multiply(0.09 * over));
                if over > 0.01 {
                    let end = at + vec2(width + 2. * over, 0.);
                    glyph(
                        &p,
                        "Next",
                        end + vec2(5., 0.),
                        11.,
                        pal.accent.gamma_multiply(over),
                    );
                }
                if b.has_focus() {
                    p.rect_stroke(r, buttons::CONTROL_RADIUS, Stroke::new(1_f32, pal.accent));
                }
                if b.clicked() {
                    open = Some(page);
                }
            }
            glyph(
                &p,
                icon,
                at + vec2(9. * s, 0.),
                18. * s,
                blend(pal.sub, pal.accent, 0.32 + over * 0.68),
            );
            let ink = blend(blend(pal.ink, pal.sub, 0.18), pal.ink, over);
            p.galley_with_override_text_color(at + vec2(26. * s, -text.size().y * 0.5), text, ink);
            x += width + 30. * s;
        };
        if self.preview_26 {
            stat("Clock", "Coming soon", None);
        } else {
            stat(
                "Graphics",
                self.session.cfg.game_renderer.label(),
                Some((Page::Settings, "Graphics and memory")),
            );
            let mods = count.map_or_else(|| "Manage mods".to_owned(), |n| format!("{n} mods"));
            stat("Grid", &mods, Some((Page::Browse, "Manage mods")));
        }
        let launching = self.session.play_after_setup && self.session.setup.is_some()
            || self.session.launch_pending;
        let busy = self.session.game.is_some()
            || self.session.login.is_some()
            || self.session.setup.is_some();
        let action = Action::game(&self.session, self.preview_26);
        let enabled = !launching && !busy;
        let current = edition_card(ui, first, "1.8.9", false, !self.preview_26, enabled);
        let next = edition_card(ui, second, "26.4", true, self.preview_26, enabled);
        if current || next {
            self.preview_26 = next;
            ui.ctx().request_repaint();
        }
        let button_w = if launching { total - bh - gap } else { total };
        let r = box_at(left, (y + 65. * s).round(), button_w, bh);
        let links_y = r.bottom() + (30. * s).clamp(25., 35.);
        self.community_links(ui, left, links_y, total, s);
        let activity_y = first.top() - (30. * s).clamp(24., 36.);
        if !self.preview_26 && !launching && activity_y - links_y >= 38.
            && statistics::activity(ui, &self.session.history, pos2(left, activity_y), s < 0.91)
        {
            open = Some(Page::Statistics);
        }
        if let Some(page) = open {
            match page {
                Page::Settings => {
                    self.settings_tab = settings::SettingsTab::Game;
                    self.settings_query.clear();
                }
                Page::Browse => self.browse.filter_all(),
                Page::Statistics => self.stats.select_range(7),
                _ => {}
            }
            self.go(page);
            ui.ctx().request_repaint();
            return;
        }
        let clock = if self.preview.is_some() {
            self.clock as f64
        } else {
            ui.input(|i| i.time)
        };
        if launch_button(ui, r, action, self.session.cfg.animate_background, clock) {
            if self.preview_26 {
                self.preview_26 = false;
            } else if let Err(e) = self.session.launch() {
                self.session.error(e);
            } else {
                ui.ctx().request_repaint();
            }
        }
        if launching {
            let cancel = box_at(r.right() + gap, r.top(), bh, bh);
            let response = hit(ui, cancel, "cancel_launch").on_hover_text("Cancel launch");
            let over = transition(
                ui.ctx(),
                response.id,
                response.hovered() || response.has_focus(),
                0.14,
            );
            p.rect(
                cancel,
                buttons::PANEL_RADIUS,
                blend(pal.panel, pal.hover, over),
                Stroke::new(1_f32, blend(pal.line, pal.red, over)),
            );
            glyph(
                &p,
                "Close",
                cancel.center(),
                22.,
                blend(pal.ink, pal.red, over),
            );
            if response.clicked() {
                self.cancel_flow();
            }
        }
    }
}

pub(super) fn outline(p: &Painter, kind: &str, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.45_f32, color);
    let at = |x, y| c + vec2(x, y);
    let path = |points: &[(f32, f32)]| {
        p.add(Shape::line(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            stroke,
        ));
    };
    match kind {
        "Graphics" => {
            p.rect_stroke(
                Rect::from_center_size(at(0., -1.6), vec2(16., 11.)),
                2.,
                stroke,
            );
            path(&[(0., 4.), (0., 7.)]);
            path(&[(-4., 7.), (4., 7.)]);
        }
        "Camera" => {
            path(&[
                (-8., -3.),
                (-7., -4.),
                (-4., -4.),
                (-2., -7.),
                (2., -7.),
                (4., -4.),
                (7., -4.),
                (8., -3.),
                (8., 5.),
                (7., 6.),
                (-7., 6.),
                (-8., 5.),
                (-8., -3.),
            ]);
            p.circle_stroke(at(0., 1.), 3., stroke);
        }
        "Folder" => path(&[
            (-8., -6.),
            (-3., -6.),
            (-1., -4.),
            (7., -4.),
            (8., -3.),
            (8., 5.),
            (7., 6.),
            (-7., 6.),
            (-8., 5.),
            (-8., -6.),
        ]),
        _ => glyph(p, kind, c, 17., color),
    }
}
