use super::*;

#[derive(Copy, Clone, Debug, PartialEq)]
pub(super) enum Action {
    Login(bool),
    Play(bool),
    Working(&'static str, Option<f32>),
    Running(u64),
    Preview,
}

impl Action {
    pub(super) fn game(session: &Session, preview: bool) -> Self {
        if preview {
            Self::Preview
        } else if session.game.is_some() {
            Self::Running(session.history.elapsed_secs())
        } else if session.login.is_some() {
            Self::Working("Signing in", None)
        } else if let Some(job) = &session.setup {
            Self::checking(&job.progress)
        } else if session.launch_pending {
            Self::Working("Launching", None)
        } else {
            Self::Play(
                !session.ready && !session.game_root.join("versions/1.8.9/1.8.9.jar").is_file(),
            )
        }
    }

    fn checking(progress: &install::Progress) -> Self {
        if progress.total > 0 {
            let ratio = progress.done.min(progress.total) as f32 / progress.total as f32;
            return Self::Working("Verifying", Some(ratio));
        }
        let stage = match progress.stage {
            "Installing Minecraft 1.8.9" => "Installing",
            "Checking the asset index" => "Checking assets",
            _ => "Finding game",
        };
        Self::Working(stage, None)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Login(_) => "Sign in with Microsoft",
            Self::Play(true) => "Set up and play",
            Self::Play(false) => "Launch game",
            Self::Working(stage, _) => stage,
            Self::Running(_) => "Playing",
            Self::Preview => "Back to 1.8.9",
        }
    }
}

fn play_time(seconds: u64) -> String {
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    }
}

fn rounded_gradient(p: &Painter, r: Rect, radius: f32, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    for i in 0..=17 {
        let lower = i > 8;
        let angle =
            if lower { (17 - i) as f32 } else { i as f32 } * std::f32::consts::FRAC_PI_2 / 8.;
        let dy = radius * (1. - angle.cos());
        let inset = radius * (1. - angle.sin());
        let y = if lower { r.bottom() - dy } else { r.top() + dy };
        let ink = blend(top, bottom, (y - r.top()) / r.height());
        mesh.colored_vertex(pos2(r.left() + inset, y), ink);
        mesh.colored_vertex(pos2(r.right() - inset, y), ink);
        if i > 0 {
            let k = 2 * (i - 1);
            mesh.add_triangle(k, k + 1, k + 2);
            mesh.add_triangle(k + 1, k + 2, k + 3);
        }
    }
    p.add(Shape::mesh(mesh));
}

// One diagonal highlight, clipped to the rounded silhouette. No offscreen texture.
fn shine(p: &Painter, r: Rect, radius: f32, t: f32, highlight: Color32) {
    if !(0.0..1.0).contains(&t) {
        return;
    }
    let half = r.width() * 0.21;
    let x = r.left() + r.width() * (1.62 * t - 0.31);
    let mut mesh = Mesh::default();
    for row in 0..=20 {
        let y = r.top() + r.height() * row as f32 / 20.;
        let dy = (radius - (y - r.top()).min(r.bottom() - y)).max(0.);
        let dx = radius - (radius * radius - dy * dy).max(0.).sqrt();
        let mid = x - (y - r.center().y) * 0.27;
        for offset in [-half, 0., half] {
            let point = (mid + offset).clamp(r.left() + dx, r.right() - dx);
            let weight = (1. - (point - mid).abs() / half).max(0.);
            mesh.colored_vertex(
                pos2(point, y),
                highlight.gamma_multiply(weight),
            );
        }
        if row > 0 {
            for i in [3 * row - 3, 3 * row - 2] {
                mesh.add_triangle(i, i + 1, i + 3);
                mesh.add_triangle(i + 1, i + 4, i + 3);
            }
        }
    }
    p.add(Shape::mesh(mesh));
}

const SWEEP_SECONDS: f64 = 2.4;

// The highlight wraps beyond the rounded edges. Hover never resets the cycle.
fn launch_motion(seconds: f64) -> (f32, f32) {
    let phase = (seconds.rem_euclid(SWEEP_SECONDS) / SWEEP_SECONDS) as f32;
    let pulse = 0.5 - 0.5 * (phase * std::f32::consts::TAU).cos();
    (phase, pulse)
}

// A staggered wave on hover, followed by a short forward flick on activation.
fn chevron(k: f32, elapsed: f32, hover: f32, pressed: f32, fired: f32) -> (f32, f32) {
    let wave = ((elapsed - k * 0.095).rem_euclid(1.02) / 0.54).min(1.);
    let wave = (wave * std::f32::consts::PI).sin().max(0.) * hover;
    let offset = 2. * hover + 5. * wave + (k - 3.) * pressed + 10. * fired;
    (offset, (0.28 + 0.24 * k + 0.49 * wave + 0.34 * pressed + fired).min(1.))
}

pub(super) fn launch_button(
    ui: &mut Ui,
    r: Rect,
    action: Action,
    motion: bool,
    clock: f64,
) -> bool {
    let enabled = matches!(action, Action::Play(_) | Action::Login(true) | Action::Preview);
    let login = matches!(action, Action::Login(_));
    let working = matches!(action, Action::Working(..));
    let label = action.label();
    let response = ui.interact(
        r,
        ui.id()
            .with(if login { "login_action" } else { "main_action" }),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    let hot = enabled && (response.hovered() || response.has_focus());
    let t = transition(ui.ctx(), response.id, hot, 0.17);
    let pressed = response.is_pointer_button_down_on() && enabled;
    let press = transition(ui.ctx(), response.id.with("press"), pressed, 0.075);
    let r = if login && enabled {
        buttons::primary(ui,r,&response).0
    } else if motion {
        r.translate(vec2(0., -1.5 * t + 2.5 * press))
            .shrink2(vec2(1.3, 0.6) * press)
    } else {
        r
    };
    let p = ui.painter();
    let pal = palette(ui);
    let play = matches!(action, Action::Play(_));
    let radius = buttons::PANEL_RADIUS;
    let looping = motion && play;
    let (phase, pulse) = if looping {
        let unfocused = ui.input(|i| !i.focused && !i.viewport().minimized.unwrap_or(false));
        if unfocused {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
        }
        launch_motion(clock)
    } else {
        (0., 0.)
    };
    let foreground = pal.on_primary;
    let now = ui.input(|i| i.time);
    let wave_id = response.id.with("chevrons");
    let fire_id = response.id.with("launch-flick");
    let clicked = play && motion && response.clicked();
    let (elapsed, fired) = ui.data_mut(|d| {
        if !hot || !motion { d.remove::<f64>(wave_id); }
        let start = if hot && motion { *d.get_temp_mut_or_insert_with(wave_id, || now) } else { now };
        if clicked { d.insert_temp(fire_id, now); }
        let fire = d.get_temp::<f64>(fire_id).map_or(1., |time| ((now - time) / 0.32).clamp(0., 1.) as f32);
        ((now - start) as f32, fire)
    });
    let col = if matches!(action, Action::Running(_)) {
        pal.ink
    } else if !enabled && !working {
        pal.sub
    } else {
        foreground
    };
    if !enabled && !working {
        p.rect_filled(r, radius, pal.surface);
        p.rect_stroke(r, radius, Stroke::new(1_f32, pal.line));
    } else if !login {
        let fill = blend(pal.primary, foreground, t * 0.045);
        let mut glow = epaint::RectShape::filled(
            r.shrink(5.).translate(vec2(0., 7. + t * 2.)), radius,
            pal.accent.gamma_multiply(0.07 + 0.04 * pulse + 0.12 * t - 0.06 * press),
        );
        glow.blur_width = 28. + 10. * pulse + 5. * t;
        p.add(glow);
        let base = blend(fill, Color32::BLACK, press * 0.10);
        let lip = r.translate(vec2(0., 1.5 * (1. - press)));
        p.rect_filled(lip, radius, blend(base, Color32::BLACK, 0.34));

        let top = blend(base, Color32::WHITE, 0.045);
        let bottom = blend(base, Color32::BLACK, 0.035);
        rounded_gradient(p, r, radius, top, bottom);
        if looping {
            let highlight = Color32::from_white_alpha(12);
            shine(p, r.shrink(0.5), radius - 0.5, phase, highlight);
            pointer_glow(p, r, radius, &response, Color32::WHITE, t * if pal.light { 0.09 } else { 0.24 });
        }
        p.rect_stroke(r, radius, Stroke::new(1_f32, Color32::WHITE.gamma_multiply(0.22)));
    }
    if response.has_focus() && !login {
        p.rect_stroke(r.expand(3.), radius + 3., Stroke::new(1.5_f32, pal.accent));
    }

    if play {
        let factor = (r.height() / 72.).clamp(0.75, 1.22);
        let size = (19. * factor).clamp(13., 19.);
        let face = semibold(size + 2.);
        let text = p.layout_no_wrap(label.into(), face, col);
        let icon = 24. * factor;
        let x = r.center().x - (text.size().x + icon + 9.) * 0.5;
        glyph(p, "Play", pos2(x + icon * 0.5, r.center().y), icon, col);
        p.galley(pos2(x + icon + 9., r.center().y - text.size().y * 0.5), text, col);
        let arrows = r.right() - 47. * factor;
        for i in 0..3 {
            let k = i as f32;
            let (dx, alpha) = chevron(k, elapsed, t, press, 1. - fired);
            let at = pos2(arrows + (k * 9. + if motion { dx } else { 0. }) * factor, r.center().y);
            let v = vec2(5., 6.) * factor;
            p.add(Shape::line(vec![at - v, at, at + vec2(-v.x, v.y)],
                Stroke::new(2.5 * factor, col.gamma_multiply(alpha * t))));
        }
        return response.on_hover_cursor(CursorIcon::PointingHand).clicked();
    }
    let size = if login {
        (r.height() * 0.30).clamp(14.,18.)
    } else {
        (r.height() * 0.305).clamp(14., 19.)
    };
    let text = p.layout_no_wrap(label.into(), semibold(size), col);
    let width = text.size().x;
    let tail = match action {
        Action::Working(_, Some(_)) => 51.,
        Action::Running(sec) => {
            if sec >= 3600 {
                80.
            } else {
                58.
            }
        }
        _ => 0.,
    };
    let left = r.center().x - (width + 30. + tail) / 2.;
    let cy = r.center().y - if working { 3. } else { 0. };
    let center = pos2(left + 10., cy);
    p.galley(pos2(left + 30., cy - text.size().y * 0.5), text, col);
    let end = left + 30. + width;
    match action {
        Action::Login(_) => {
            p.rect_filled(
                Rect::from_center_size(center, Vec2::splat(25.)),
                5.,
                Color32::WHITE,
            );
            for (i, c) in [0xf25022, 0x7fba00, 0x00a4ef, 0xffb900]
                .into_iter()
                .enumerate()
            {
                p.rect_filled(
                    box_at(
                        left + 1. + (i % 2) as f32 * 10.,
                        cy - 9. + (i / 2) as f32 * 10.,
                        9.,
                        9.,
                    ),
                    0.,
                    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8),
                );
            }
        }
        Action::Play(_) => unreachable!("play has its own layout"),
        Action::Running(seconds) => {
            p.circle_filled(center, 8., pal.green.gamma_multiply(0.16));
            p.circle_filled(center, 4., pal.green);
            p.text(
                pos2(end + 11., cy),
                Align2::LEFT_CENTER,
                play_time(seconds),
                medium(size - 1.),
                pal.sub,
            );
        }
        Action::Preview => glyph(p, "Back", center, size, col),
        Action::Working(_, fraction) => {
            if motion && fired < 1. && fraction.is_none() && r.right() - end > 52. {
                for i in 0..3 {
                    let k = i as f32;
                    let progress = ((fired - k * 0.07) / 0.86).clamp(0., 1.);
                    let at = pos2(end + 14. + k * 8. + (r.right() - end - 38.) * progress, cy);
                    p.add(Shape::line(vec![at - vec2(4.,5.), at, at + vec2(-4.,5.)],
                        Stroke::new(2_f32, col.gamma_multiply(0.9 * (1. - progress)))));
                }
            }
            let angle = if motion { clock as f32 * 5.8 } else { -1.57 };
            let points = (0..=24)
                .map(|i| center + Vec2::angled(angle + i as f32 * 0.2) * 7.)
                .collect();
            p.add(Shape::line(points, Stroke::new(2_f32, col)));
            let rail = box_at(r.left() + 19., r.bottom() - 9., r.width() - 38., 3.);
            p.rect_filled(rail, 1.5, col.gamma_multiply(0.18));
            if let Some(value) = fraction {
                p.text(
                    pos2(end + tail, cy),
                    Align2::RIGHT_CENTER,
                    format!("{}%", (100. * value) as u32),
                    medium(size - 2.),
                    col,
                );
                if value > 0. {
                    p.rect_filled(
                        box_at(rail.left(), rail.top(), rail.width() * value, 3.),
                        1.5,
                        col,
                    );
                }
            } else if motion {
                let shift = (1. - (clock as f32 * 3.2).cos()) * rail.width() * 0.36;
                p.rect_filled(
                    box_at(rail.left() + shift, rail.top(), rail.width() * 0.28, 3.),
                    1.5,
                    col,
                );
            }
        }
    }
    enabled && response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_light_travels_left_to_right_every_2_4_seconds() {
        for step in 0..24 {
            let time = step as f64 / 10.;
            let (phase, pulse) = launch_motion(time);
            assert!((phase - step as f32 / 24.).abs() < 0.0001);
            assert!((phase - launch_motion(time + 2.4).0).abs() < 0.0001);
            assert!((0. ..=1.).contains(&pulse));
        }
        assert_eq!(launch_motion(1.2), (0.5, 1.));
    }

    #[test]
    fn chevrons_are_still_at_rest_and_stagger_on_hover() {
        assert_eq!(chevron(0., 0., 0., 0., 0.), chevron(0., 0.45, 0., 0., 0.));
        assert!(chevron(0., 0.25, 1., 0., 0.).0 > chevron(2., 0.25, 1., 0., 0.).0);
        assert!(chevron(2., 0.45, 1., 0., 0.).0 > chevron(0., 0.45, 1., 0., 0.).0);
        assert!(chevron(1., 0., 1., 0., 1.).0 > chevron(1., 0., 1., 1., 0.).0);
    }

    #[test]
    fn preview_returns_to_the_playable_version() {
        assert!(Action::Preview.label().contains("1.8.9"));
    }

    #[test]
    fn progress_uses_verified_files_only() {
        let mut report = install::Progress::default();
        assert_eq!(
            Action::checking(&report),
            Action::Working("Finding game", None)
        );
        report.total = 40;
        report.done = 10;
        assert_eq!(
            Action::checking(&report),
            Action::Working("Verifying", Some(0.25))
        );
        report.done = 41;
        assert_eq!(
            Action::checking(&report),
            Action::Working("Verifying", Some(1.0))
        );
        assert_eq!(play_time(59), "00:59");
        assert_eq!(play_time(3601), "1:00:01");
    }

    #[test]
    fn launch_click_triggers_once_and_hands_off_to_progress() {
        let ctx = Context::default();
        fonts(&ctx);
        let point = pos2(245., 78.);
        let button = |pressed| Event::PointerButton {
            pos: point, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE,
        };
        let draw = |action, events, time| {
            let input = RawInput { time: Some(time), events, ..Default::default() };
            let mut fired = false;
            let output = ctx.run(input, |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    fired = launch_button(ui, box_at(30., 50., 348., 72.), action, true, time as f64);
                });
            });
            let has_light = output.shapes.iter().any(|s| matches!(&s.shape, Shape::Mesh(m) if m.vertices.len() == 33 * 11));
            (fired, has_light)
        };
        let play = Action::Play(false);
        assert_eq!(draw(play, vec![], 0.), (false, false));
        draw(play, vec![Event::PointerMoved(point)], 0.1);
        assert_eq!(draw(play, vec![], 0.31), (false, true));
        assert!(!draw(play, vec![button(true)], 0.35).0);
        assert!(draw(play, vec![button(false)], 0.42).0);
        assert!(!draw(Action::Working("Launching", None), vec![], 0.48).0);
    }

    #[test]
    fn compact_actions_paint_their_label_and_fit_the_button() {
        let ctx = Context::default();
        fonts(&ctx);
        for action in [
            Action::Login(true),
            Action::Play(true),
            Action::Play(false),
            Action::Working("Checking assets", None),
            Action::Working("Verifying", Some(0.75)),
            Action::Running(3650),
            Action::Preview,
        ] {
            let width = if matches!(action, Action::Login(_)) {
                262.
            } else {
                204.
            };
            let bounds = box_at(30., 50., width, 46.);
            let output = ctx.run(RawInput::default(), |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    assert!(!launch_button(ui, bounds, action, false, 0.));
                });
            });
            assert!(output.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t)
                if t.galley.text() == action.label() && bounds.contains_rect(t.visual_bounding_rect()))), "{action:?}");
        }
    }
}
