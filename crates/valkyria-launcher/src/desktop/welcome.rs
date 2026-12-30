//! Account actions sit over the scene. Installation uses the centered progress dialog.
use super::*;

fn heading(p: &Painter, at: Pos2, label: &str, size: f32, color: Color32) {
    p.text(at, Align2::CENTER_CENTER, label, font(size), color);
}
fn description(p: &Painter, at: Pos2, label: &str, width: f32, size: f32, color: Color32) {
    let mut job = egui::text::LayoutJob::simple(label.into(), medium(size), color, width);
    job.wrap.max_rows = 3;
    job.halign = Align::Center;
    let galley = p.layout_job(job);
    p.galley(at - vec2(0., galley.size().y * 0.5), galley, color);
}
fn primary(
    ui: &mut Ui,
    center: Pos2,
    width: f32,
    label: &str,
    microsoft: bool,
    enabled: bool,
) -> bool {
    let rect = Rect::from_center_size(center, vec2(width, 48.));
    let resp = hit(ui, rect, label);
    let p = ui.painter();
    let pal = palette(ui);
    let r = if enabled {
        buttons::primary(ui,rect,&resp).0
    } else {
        p.rect_filled(rect,11.,pal.surface);
        rect
    };
    let ink = if enabled {pal.on_primary} else {pal.sub};
    let label_width = p.layout_no_wrap(label.into(), font(15.), ink).size().x;
    let pos = r.center() - vec2(label_width * 0.5 + 17., 0.);
    if microsoft {
        p.rect_filled(
            Rect::from_center_size(pos + vec2(10.5, 0.), Vec2::splat(26.)),
            5.,
            Color32::WHITE,
        );
        for (i, color) in [0xf25022, 0x7fba00, 0x00a4ef, 0xffb900]
            .into_iter()
            .enumerate()
        {
            let at = pos + vec2((i % 2) as f32 * 11., (i / 2) as f32 * 11. - 10.5);
            p.rect_filled(
                Rect::from_min_size(at, Vec2::splat(10.)),
                0.,
                Color32::from_rgb((color >> 16) as u8, (color >> 8) as u8, color as u8),
            );
        }
    } else {
        glyph(p, "Play", pos + vec2(11., 0.), 18., ink);
    }
    text(p, pos + vec2(34., -1.), label, 15., ink);
    resp.clicked() && enabled
}
fn link(ui: &mut Ui, at: Pos2, label: &str, width: f32) -> bool {
    let pal = palette(ui);
    let r = Rect::from_center_size(at, vec2(width, 34.));
    let b = hit(ui, r, label);
    ui.painter().rect_filled(
        r,
        9.,
        if b.hovered() || b.has_focus() {
            pal.hover
        } else {
            pal.surface
        },
    );
    heading(
        ui.painter(),
        at,
        label,
        14.,
        if b.hovered() { pal.accent } else { pal.ink },
    );
    b.clicked()
}

impl Desktop {
    pub(super) fn cancel_flow(&mut self) {
        self.session.login = None;
        self.session.setup = None;
        self.session.launch_pending = false;
        self.session.setup_error = None;
        self.session.notice = None;
        let destination = if self.page == Page::SignIn && self.login_from == Page::Accounts {
            Page::Accounts
        } else if self.session.active().is_some() {
            Page::Play
        } else {
            Page::Welcome
        };
        self.go(destination);
    }
    pub(super) fn begin_login(&mut self) {
        self.session.notice = None;
        self.session.sign_in();
        self.go(Page::SignIn);
    }
    fn sign_in_dialog(&mut self, ui: &mut Ui, center: Pos2, s: f32) {
        let pal = palette(ui);
        let p = ui.painter().clone();

        let demo = self.login_preview.unwrap_or("");
        let login = self.session.login.as_ref();
        let failed = (login.is_none() && self.preview.is_none()) || demo.ends_with("Relogin");
        let refreshing = login.is_some_and(|job| job.refreshing) || demo.ends_with("Refresh");
        let checking = login.is_some_and(|job| job.checking_profile) || demo.ends_with("Checking");
        let code = if demo.ends_with("DeviceCode") {
            "DEMO1234"
        } else {
            login.map_or("", |job| job.code.as_str())
        };
        let browser = login.is_some_and(|job| !job.url.is_empty()) || demo.ends_with("Browser");
        let expires = login
            .and_then(|job| job.expires)
            .map(|until| until.saturating_duration_since(Instant::now()).as_secs())
            .or_else(|| demo.ends_with("DeviceCode").then_some(548));
        let width = (436. * s).clamp(360., 510.);
        let left = center.x - width * 0.5;

        let device = !code.is_empty() && !checking && !refreshing && !failed;
        let top = center.y - if device { 174. * s } else { 130. * s };
        let row = |dy: f32| pos2(left, top + dy * s);
        // Keep all account states on one baseline as the browser connects.
        for (i, color) in [0xf25022, 0x7fba00, 0x00a4ef, 0xffb900]
            .into_iter()
            .enumerate()
        {
            let origin = row(0.) + vec2((i % 2) as f32 * 11., (i / 2) as f32 * 11.) * s;
            p.rect_filled(
                Rect::from_min_size(origin, Vec2::splat(9.5 * s)),
                0.,
                Color32::from_rgb((color >> 16) as u8, (color >> 8) as u8, color as u8),
            );
        }
        p.text(
            row(10.) + vec2(31. * s, 0.),
            Align2::LEFT_CENTER,
            "Microsoft",
            semibold(17. * s),
            pal.ink,
        );
        let title = if failed {
            "Sign in again"
        } else if checking {
            "Checking your profile"
        } else if refreshing {
            "Refreshing your session"
        } else if device {
            "Your sign-in code"
        } else if browser {
            "Check your browser"
        } else {
            "Connecting to Microsoft"
        };
        let size = 36. * s;
        let measured = p
            .layout_no_wrap(title.into(), semibold(size), pal.ink)
            .size()
            .x;
        p.text(
            row(62.),
            Align2::LEFT_CENTER,
            title,
            semibold(size * (width / measured).min(1.)),
            pal.ink,
        );
        let message = if failed {
            self.session.notice.as_ref().map_or(
                "Your session has expired. Sign in with Microsoft to continue.",
                |n| n.0.as_str(),
            )
        } else if device {
            "Copy the code and paste it on Microsoft’s sign-in page. Keep it private."
        } else if checking {
            "Microsoft sign-in is complete. Loading your Minecraft profile…"
        } else if refreshing {
            "Checking your saved Microsoft account."
        } else if browser {
            "Finish signing in on the Microsoft page. VALKYRIA will continue automatically."
        } else {
            "Your browser will open automatically."
        };
        let mut job = egui::text::LayoutJob::simple(
            message.into(),
            medium((16. * s).max(14.)),
            blend(pal.ink, pal.sub, 0.44),
            width,
        );
        job.wrap.max_rows = if failed { 5 } else { 3 };
        let body = p.layout_job(job);
        let text_bottom = row(99.).y + body.size().y;
        p.galley(row(99.), body, pal.ink);
        let mut action_y = (text_bottom + 30. * s).max(row(159.).y);
        if device {
            let field = box_at(left, action_y, width, 84. * s);
            let copy = hit(ui, field, "copy-device-code");
            let id = copy
                .id
                .with(("copied-at", login.and_then(|job| job.expires)));
            let now = ui.input(|i| i.time);
            if copy.clicked() && self.preview.is_none() {
                ui.ctx().copy_text(code.to_owned());
                ui.ctx().data_mut(|d| d.insert_temp(id, now));
            }
            let copied = ui
                .ctx()
                .data(|d| d.get_temp::<f64>(id))
                .is_some_and(|then| now - then < 1.6);
            let hover = transition(ui.ctx(), copy.id, copy.hovered() || copy.has_focus(), 0.14);
            let accent = if copied { pal.green } else { pal.accent };
            p.rect_filled(field, 16., pal.panel.gamma_multiply(0.61 + hover * 0.19));
            p.rect_stroke(
                field,
                16.,
                Stroke::new(1.2_f32, blend(pal.ink.gamma_multiply(0.2), accent, hover)),
            );
            let badge = Rect::from_center_size(
                field.right_center() - vec2(63. * s, 0.),
                vec2(98., 42.) * s,
            );
            p.rect_filled(badge, 11., accent.gamma_multiply(0.15 + hover * 0.09));
            glyph(
                &p,
                if copied { "Check" } else { "Copy" },
                badge.left_center() + vec2(21. * s, 0.),
                17. * s,
                accent,
            );
            p.text(
                badge.center() + vec2(10. * s, 0.),
                Align2::CENTER_CENTER,
                if copied { "Copied" } else { "Copy" },
                semibold(14. * s),
                accent,
            );
            let count = code.chars().count().max(1) as f32;
            let span = badge.left() - left - 41. * s;
            let step = (span / count).min(31. * s);
            let face = FontId::monospace((step * 1.35).min(38. * s));
            for (i, ch) in code.chars().enumerate() {
                p.text(
                    field.left_center() + vec2(21. * s + (i as f32 + 0.5) * step, 0.),
                    Align2::CENTER_CENTER,
                    ch,
                    face.clone(),
                    pal.ink,
                );
            }
            let timer = field.left_bottom() + vec2(8., 23.) * s;
            if let Some(seconds) = expires {
                let col = if seconds < 60 { pal.red } else { pal.sub };
                glyph(&p, "Clock", timer, 15. * s, col);
                p.text(
                    timer + vec2(15. * s, 0.),
                    Align2::LEFT_CENTER,
                    format!("Expires in {}:{:02}", seconds / 60, seconds % 60),
                    medium(14. * s),
                    col,
                );
            }
            action_y = field.bottom() + 58. * s;
        }
        if failed {
            if primary(
                ui,
                pos2(center.x, action_y + 24.),
                width,
                "Sign in with Microsoft",
                true,
                true,
            ) {
                self.begin_login();
            }
            action_y += 48.;
        } else if device || (browser && !checking && !refreshing) {
            let r = box_at(left, action_y, width, 52. * s);
            let open = hit(ui, r, "reopen-browser");
            let (r,hover) = buttons::primary(ui,r,&open);
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                "Open Microsoft in browser",
                semibold(16. * s),
                pal.on_primary,
            );
            glyph(
                &p,
                "External",
                r.right_center() - vec2(26. * s - 2.*hover, 0.),
                17. * s,
                pal.on_primary,
            );
            if open.clicked()
                && let Some(job) = login
                && !job.url.is_empty()
            {
                ui.ctx().open_url(OpenUrl::new_tab(&job.url));
            }
            action_y = r.bottom();
        } else {
            ui.put(
                Rect::from_center_size(pos2(center.x, action_y + 16.), Vec2::splat(30. * s)),
                Spinner::new().color(pal.accent),
            );
            action_y += 32.;
        }
        let cancel = Rect::from_center_size(
            pos2(
                center.x,
                (action_y + 34. * s).min(ui.max_rect().bottom() - 25.),
            ),
            vec2(128., 38.),
        );
        let b = hit(ui, cancel, "cancel-sign-in");
        p.text(
            cancel.center(),
            Align2::CENTER_CENTER,
            if failed { "Back" } else { "Cancel" },
            medium(15. * s),
            if b.hovered() || b.has_focus() {
                pal.accent
            } else {
                pal.ink
            },
        );
        if b.clicked() {
            self.cancel_flow();
        }
    }

    pub(super) fn landing(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let pal = palette(ui);
        let s = (h / 700.).min(w / 1120.).clamp(0.86, 1.26);
        let x = w * 0.5;
        let y = h * 0.50 + (1. - self.phase).powi(3) * 18.;
        let at = |dy: f32| pos2(x, y + s * dy);
        let p = ui.painter().clone();
        if self.page == Page::Setup {
            self.glass_surface(
                ui,
                Rect::from_center_size(at(0.), vec2(506., 384.) * s),
                26.,
            );
            p.circle_filled(at(-130.), 26. * s, pal.selected);
            glyph(&p, "Cube", at(-130.), 23. * s, pal.accent);
        }
        match self.page {
            Page::Welcome => self.welcome(ui, w, h),
            Page::Play => self.home(ui, w, h),
            Page::SignIn => self.sign_in_dialog(
                ui,
                pos2(
                    if w < 1100. {
                        x
                    } else {
                        (w * 0.74).min(w - 280.)
                    },
                    y,
                ),
                s,
            ),
            Page::Setup => {
                if let Some(error) = self.session.setup_error.as_deref() {
                    heading(&p, at(-76.), "Setup interrupted", 29. * s, pal.ink);
                    description(&p, at(-14.), error, 445. * s, 15. * s, pal.ink);
                    if primary(ui, at(65.), 300. * s, "Retry setup", false, true) {
                        if !self.session.play_after_setup {
                            self.session.prepare(false);
                        } else if let Err(e) = self.session.launch() {
                            self.session.setup_error = Some(e);
                        }
                    }
                } else {
                    heading(&p, at(-75.), "Preparing Muninn", 27. * s, pal.ink);
                    let demo = install::Progress {
                        stage: "Verifying game resources",
                        done: 495,
                        total: 722,
                    };
                    let progress = self
                        .session
                        .setup
                        .as_ref()
                        .map(|j| &j.progress)
                        .unwrap_or(&demo);
                    let rect = Rect::from_center_size(at(22.), vec2(356. * s, 8.));
                    let ratio = (progress.done as f32 / progress.total.max(1) as f32).clamp(0., 1.);
                    let count = if progress.total == 0 {
                        "1.8.9".to_owned()
                    } else {
                        format!("{:.0}%", 100. * ratio)
                    };
                    text(
                        &p,
                        pos2(rect.left(), at(-9.).y),
                        progress.stage,
                        15. * s,
                        pal.ink,
                    );
                    p.text(
                        pos2(rect.right(), at(-9.).y),
                        Align2::RIGHT_CENTER,
                        count,
                        font(14. * s),
                        pal.accent,
                    );
                    p.rect_filled(rect, 4., pal.line);
                    let mut bar = rect;
                    if progress.total == 0 {
                        bar.min.x += rect.width() * (0.39 + 0.38 * (self.clock * 2.7).sin());
                        bar.max.x = bar.min.x + rect.width() * 0.22;
                    } else {
                        bar.max.x = bar.min.x + rect.width() * ratio;
                    }
                    p.rect_filled(bar, 4., pal.purple);
                    if progress.total > 0 {
                        p.circle_filled(bar.right_center(), 5., pal.accent);
                    }
                    heading(
                        &p,
                        at(63.),
                        if self.session.play_after_setup || self.preview.is_some() {
                            "The game will open when setup is complete."
                        } else {
                            "Only missing or damaged files are downloaded."
                        },
                        13.5 * s,
                        pal.sub,
                    );
                }
                if link(
                    ui,
                    at(133.),
                    if self.session.setup_error.is_some() {
                        "Back"
                    } else {
                        "Cancel"
                    },
                    110.,
                ) {
                    self.cancel_flow();
                }
            }
            _ => {}
        }
    }
}
