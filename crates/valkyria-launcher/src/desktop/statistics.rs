use super::*;
use jiff::{ToSpan, civil::Date};
pub(super) struct Chart {
    days: i32,
    back: i32,
    changed_at: Option<f64>,
}
impl Default for Chart {
    fn default() -> Self {
        Self { days: 14, back: 0, changed_at: None }
    }
}

fn duration(s: u64) -> String {
    match s {
        0 => "0m".into(),
        1..60 => format!("{s}s"),
        60..3600 => format!("{}m", s / 60),
        _ => format!("{}h {:02}m", s / 3600, s / 60 % 60),
    }
}
fn date_str(date: Date) -> String {
    date.strftime("%b %-d").to_string()
}

fn segment(ui: &Ui, r: Rect, key: &str, active: bool, enabled: bool) -> bool {
    let pal = palette(ui);
    let response = ui.interact(r, ui.id().with(key), if enabled { Sense::click() } else { Sense::hover() });
    let hover = transition(ui.ctx(),response.id, response.hovered() && enabled, 0.12);
    let p = ui.painter();
    let selected = transition(ui.ctx(), response.id.with("selected"), active, 0.14);
    p.rect_filled(r, 4., pal.ink.gamma_multiply(0.17 * selected + 0.08 * hover));
    let col = if !enabled {
        pal.ink.gamma_multiply(0.45)
    } else if active {
        pal.ink
    } else {
        blend(pal.sub, pal.ink, hover)
    };
    if response.has_focus() {
        p.rect_stroke(r, 4., Stroke::new(1_f32, pal.ink));
    }
    if key == "previous" || key == "next" {
        let d = if key == "previous" { 1. } else { -1. };
        p.add(Shape::line(
            vec![
                r.center() + vec2(2.5 * d, -5.),
                r.center() - vec2(2.5 * d, 0.),
                r.center() + vec2(2.5 * d, 5.),
            ],
            Stroke::new(1.7_f32, col),
        ));
    } else {
        p.text(r.center() - vec2(0., 1.), Align2::CENTER_CENTER, key, font(13.), col);
    }
    let response = match key {
        "previous" => response.on_hover_text("Previous period"),
        "next" => response.on_hover_text("Next period"),
        "Today" => response.on_hover_text("Return to the latest period"),
        _ => response,
    };
    enabled && response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

const RANGES: [i32; 4] = [7, 14, 30, 90];

fn period(stats: &history::Summary, end: Date, days: i32) -> Vec<(Date, u64)> {
    (0..days)
        .rev()
        .map(|offset| {
            let date = end.saturating_sub(offset.days());
            (date, stats.daily.get(&date).copied().unwrap_or_default())
        })
        .collect()
}

// Prefer time intervals that can be read at a glance. Every gridline must have
// a distinct label even for sessions shorter than a minute.
fn tick_step(peak: u64) -> u64 {
    [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 5400, 7200, 10800, 14400, 21600]
        .into_iter()
        .find(|step| step * 4 >= peak)
        .unwrap_or_else(|| peak.div_ceil(14400) * 3600)
}

fn tick_label(seconds: u64) -> String {
    if seconds > 0 && seconds % 3600 == 0 {
        format!("{}h", seconds / 3600)
    } else if seconds < 3600 && seconds % 60 != 0 && seconds >= 60 {
        format!("{}m {}s", seconds / 60, seconds % 60)
    } else {
        duration(seconds)
    }
}

fn section_info(
    p: &Painter,
    mut x: f32,
    y: f32,
    label: &str,
    value: &str,
    pal: &theme::Palette,
    size: f32,
    room: f32,
) {
    let width = p.layout_no_wrap(label.into(), medium(size), pal.sub).size().x
        + p.layout_no_wrap(value.into(), semibold(size), pal.ink).size().x;
    let size = size * ((room - 8.) / width).min(1.);
    x = p.text(pos2(x, y), Align2::LEFT_CENTER, label, medium(size), pal.sub).right() + 8.;
    p.text(pos2(x, y), Align2::LEFT_CENTER, value, semibold(size), pal.ink);
}

#[derive(Clone, Copy)]
struct Week {
    seconds: [u64; 7],
    total: u64,
    lifetime: u64,
}

impl Week {
    fn from_summary(today: Date, stats: &history::Summary) -> Self {
        let days = period(stats, today, 7);
        let seconds = std::array::from_fn(|i| days[i].1);
        Self { seconds, total: seconds.iter().sum(), lifetime: stats.total }
    }
}

// Match the calendar boundaries of the detailed statistics chart.
pub(super) fn activity(ui: &Ui, history: &history::History, at: Pos2, compact: bool) -> bool {
    let id = ui.id().with("home-week");
    let now = ui.input(|i| i.time);
    let cached = ui.data(|d| d.get_temp::<(f64, Week)>(id));
    let week = match cached {
        Some((last, week)) if now - last < 1. => week,
        _ => {
            let (today, summary) = history.snapshot();
            let week = Week::from_summary(today, &summary);
            ui.data_mut(|d| d.insert_temp(id, (now, week)));
            week
        }
    };
    if week.lifetime == 0 { return false; }
    let pal = palette(ui);
    let p = ui.painter();
    let (value, label) = if week.total > 0 {
        (duration(week.total), "in the last 7 days")
    } else {
        (duration(week.lifetime), "played in total")
    };
    let face = if compact { 12. } else { 13. };
    let time = p.layout_no_wrap(value, semibold(face), pal.ink);
    let text = p.layout_no_wrap(label.into(), medium(face), pal.ink);
    let offset = if week.total > 0 { 53. } else { 25. };
    let width = offset + time.size().x + text.size().x + 29.;
    let r = box_at(at.x - 8., at.y - 17., width + 14., 34.);
    let b = hit(ui, r, "weekly-activity");
    b.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "View play statistics"));
    let hover = transition(ui.ctx(), b.id.with("over"), b.hovered() || b.has_focus(), 0.14);
    p.rect_filled(r, 10., pal.ink.gamma_multiply(0.07 * hover));
    if b.has_focus() { p.rect_stroke(r, 10., Stroke::new(1_f32, pal.accent)); }
    let sub = blend(pal.sub, pal.ink, 0.34 + 0.66 * hover);
    if week.total > 0 {
        let peak = week.seconds.into_iter().max().unwrap_or(1) as f32;
        for (i, seconds) in week.seconds.into_iter().enumerate() {
            let h = if seconds == 0 { 3. } else { 5. + seconds as f32 / peak * 13. };
            let bar = box_at(at.x + 6. * i as f32, at.y + 8. - h, 4., h);
            p.rect_filled(bar, 2., if seconds == 0 { sub.gamma_multiply(0.48) } else { pal.accent });
        }
    } else {
        glyph(p, "Clock", at + vec2(8., 0.), 16., pal.accent);
    }
    let tx = at.x + offset;
    let vx = tx + time.size().x + 5.;
    let arrow = vx + text.size().x + 13. + 2. * hover;
    p.galley(pos2(tx, at.y - time.size().y * 0.5), time, pal.ink);
    p.galley_with_override_text_color(pos2(vx, at.y - text.size().y * 0.5), text, sub);
    glyph(p, "Next", pos2(arrow, at.y), 13., sub);
    b.clicked()
}

impl Chart {
    pub(super) fn select_range(&mut self, days: i32) {
        self.days = days;
        self.back = 0;
    }

    pub fn show(&mut self, ui: &mut Ui, history: &history::History, phase: f32, animate: bool, live: bool) {
        let pal = palette(ui);
        let (today, stats) = history.snapshot();
        let area = ui.available_rect_before_wrap();
        let w = area.width();
        let compact = area.height() < 475.;
        let small = w < 940.;
        let gap = if compact { 8. } else { 12. };
        let pad = if small { 16. } else { 24. };
        let (current, best) = stats.streaks(today);
        let p = ui.painter().clone();

        // Lifetime totals and streaks stay fixed while browsing a different period.
        let edge = Stroke::new(1_f32, buttons::edge(pal));
        let rule = pal.ink.gamma_multiply(0.13);
        let top = area.top() + 13.;
        let title = p.text(pos2(area.left(), top), Align2::LEFT_CENTER, "All time",
            semibold(if compact { 18. } else { 21. }), pal.ink);
        if live {
            let dot = title.right_center() + vec2(19., 0.);
            p.circle_filled(dot, 4., pal.green);
            p.text(dot + vec2(11., 0.), Align2::LEFT_CENTER, "Live", semibold(13.), pal.green);
        }
        let mut right = area.right();
        for (label, value) in [
            ("Best streak", format!("{best}d")),
            ("Current streak", format!("{current}d")),
            ("Days played", stats.daily.len().to_string()),
        ] {
            let at = p.text(pos2(right, top), Align2::RIGHT_CENTER, value, semibold(13.5), pal.ink);
            let name = p.text(pos2(at.left() - 7., top), Align2::RIGHT_CENTER, label, medium(13.), pal.sub);
            right = name.left() - 24.;
        }
        let card_y = top + if compact { 23. } else { 30. };
        let card_h = (area.height() * 0.154).clamp(74., 115.);
        let col = (w - 3. * gap) / 4.;
        let metrics = [
            ("Total playtime", duration(stats.total), "Clock"),
            ("Sessions", stats.sessions.to_string(), "Statistics"),
            (
                "Average session",
                duration(stats.total.checked_div(stats.sessions).unwrap_or_default()),
                "Trend",
            ),
            ("Longest session", duration(stats.longest), "Star"),
        ];
        for (i, (label, value, icon)) in metrics.into_iter().enumerate() {
            let r = box_at(area.left() + i as f32 * (col + gap), card_y, col, card_h);
            let inset = if small { 13. } else { 20. };
            p.rect(r, buttons::PANEL_RADIUS, buttons::glass_panel(pal), edge);
            let y = r.top() + card_h * 0.30;
            let icon_size = if small { 15. } else { 18. };
            glyph(&p, icon, pos2(r.right() - inset - icon_size * 0.5, y), icon_size, pal.ink.gamma_multiply(0.78));
            sub(&p, pos2(r.left() + inset, y), label, if small { 12.5 } else { 14.5 }, blend(pal.sub, pal.ink, 0.35));
            let mut size = (card_h * 0.30).clamp(22., 32.);
            size *= ((col - 2. * inset)
                / p.layout_no_wrap(value.clone(), semibold(size), pal.ink).size().x)
                .min(1.);
            text(
                &p,
                pos2(r.left() + inset, r.top() + card_h * 0.67),
                &value,
                size,
                pal.ink,
            );
        }
        let chart_y = card_y + card_h + gap;
        let r = Rect::from_min_max(
            pos2(area.left(), chart_y),
            area.right_bottom(),
        );
        p.rect(r, buttons::PANEL_RADIUS, buttons::glass_panel(pal), edge);
        let header_y = r.top() + if compact { 31. } else { 42. };
        let prev = (self.days, self.back);
        let controls = box_at(r.right() - pad - 338., header_y - 19., 338., 38.);
        let ranges = box_at(controls.left(), controls.top(), 196., 38.);
        let paging = box_at(controls.right() - 130., controls.top(), 130., 38.);
        for group in [ranges, paging] {
            p.rect(group, buttons::CONTROL_RADIUS, pal.ink.gamma_multiply(0.045), edge);
        }
        for (i, days) in RANGES.into_iter().enumerate() {
            let b = box_at(ranges.left() + 4. + i as f32 * 47., ranges.top() + 4., 47., 30.);
            if segment(ui, b, &format!("{days}D"), self.days == days, true) {
                self.days = days;
                self.back = 0;
            }
        }
        let oldest = stats.daily.keys().next().copied().unwrap_or(today);
        let first = today.saturating_sub((self.back + self.days - 1).days());
        let x = paging.left() + 4.;
        let y = paging.top() + 4.;
        if segment(ui, box_at(x, y, 30., 30.), "previous", false, oldest < first) {
            self.back += self.days;
        }
        if segment(ui, box_at(x + 30., y, 62., 30.), "Today", false, self.back > 0) {
            self.back = 0;
        }
        if segment(ui, box_at(x + 92., y, 30., 30.), "next", false, self.back > 0) {
            self.back = (self.back - self.days).max(0);
        }
        let now = ui.input(|i| i.time);
        if prev != (self.days, self.back) {
            ui.ctx().request_repaint();
            self.changed_at = Some(now);
        }
        let transition = if animate {
            self.changed_at.map_or(1., |start| ((now - start) / 0.22).clamp(0., 1.) as f32)
        } else {
            1.
        };
        if transition < 1. {
            ui.ctx().request_repaint();
        }
        let end = today.saturating_sub(self.back.days());
        let data = period(&stats, end, self.days);
        let total: u64 = data.iter().map(|(_, n)| n).sum();
        let active = data.iter().filter(|(_, n)| *n > 0).count();
        let (peak_date, peak) = data.iter().copied().max_by_key(|(_, n)| *n).unwrap_or((end, 0));
        let start = data[0].0;
        let first = if start.year() == end.year() {
            date_str(start)
        } else {
            start.strftime("%b %-d, %Y").to_string()
        };
        let dates = format!("{first} – {}", end.strftime("%b %-d, %Y"));
        text(
            &p,
            pos2(r.left() + pad, header_y - 11.),
            "Daily playtime",
            if compact { 16. } else { 19. },
            pal.ink,
        );
        sub(&p, pos2(r.left() + pad, header_y + 13.), &dates, 13.5, pal.sub);

        let summary_h = if compact { 41. } else { 60. };
        let summary_y = r.bottom() - summary_h;
        let plot = Rect::from_min_max(
            pos2(r.left() + pad + 60., header_y + if compact { 38. } else { 52. }),
            pos2(r.right() - pad - 8., summary_y - if compact { 30. } else { 40. }),
        );
        if peak > 0 {
            let step = tick_step(peak);
            for k in 0..=4 {
                let y = plot.bottom() - k as f32 * plot.height() / 4.;
                p.hline(plot.x_range(), y, Stroke::new(1_f32, rule));
                p.text(
                    pos2(plot.left() - 12., y),
                    Align2::RIGHT_CENTER,
                    tick_label(k * step),
                    medium(12.),
                    pal.sub,
                );
            }
            let dx = plot.width() / self.days as f32;
            let every = (64. / dx).ceil().max(1.) as usize;
            for (i, (day, seconds)) in data.iter().enumerate() {
                let x = plot.left() + dx * (i as f32 + 0.5);
                let region = box_at(x - dx * 0.5, plot.top(), dx, plot.height());
                let response = ui.interact(region, ui.id().with(("play-day", i)), Sense::hover());
                let hot = response.hovered();
                let hover = if animate {
                    super::transition(ui.ctx(), response.id, hot, 0.12)
                } else {
                    hot as u8 as f32
                };
                if hover > 0.001 {
                    p.rect_filled(
                        region.shrink2(vec2(1., 0.)),
                        6.,
                        pal.ink.gamma_multiply(0.065 * hover),
                    );
                }
                let bw = (dx * 0.56).min(60.);
                let progress = 1. - (1. - phase.min(transition)).powi(3);
                let h = plot.height() * (*seconds as f32 / (step * 4) as f32) * progress;
                let is_today = *day == today;
                let base = if is_today {
                    pal.green
                } else {
                    let ice = if pal.light { Color32::from_rgb(39, 72, 99) } else { Color32::from_rgb(193, 221, 242) };
                    ice.gamma_multiply(0.65 + 0.29 * *seconds as f32 / peak as f32)
                };
                let color = blend(base, pal.ink, hover * 0.25);
                if *seconds > 0 {
                    let h = h.max(3.);
                    let radius = (bw * 0.22).min(6.).min(h * 0.5);
                    let bar = box_at(x - bw * 0.5, plot.bottom() - h, bw, h);
                    p.rect_filled(bar, Rounding { nw: radius, ne: radius, sw: 0., se: 0. }, color);
                } else {
                    p.rect_filled(box_at(x - bw * 0.5, plot.bottom() - 2., bw, 2.), 1., rule);
                }
                let last = data.len() - 1;
                if i == last || (i % every == 0 && last - i >= every) {
                    let label = if is_today { "Today".to_owned() } else { date_str(*day) };
                    let align =
                        if i == last && dx < 54. { Align2::RIGHT_CENTER } else { Align2::CENTER_CENTER };
                    p.text(
                        pos2(
                            if align == Align2::RIGHT_CENTER { plot.right() } else { x },
                            plot.bottom() + 17.,
                        ),
                        align,
                        label,
                        medium(12.),
                        if is_today { pal.green } else { pal.sub },
                    );
                }
                response.on_hover_text(format!(
                    "{}  ·  {}",
                    day.strftime("%a, %b %-d"),
                    duration(*seconds)
                ));
            }
        } else {
            let center = plot.center();
            glyph(&p, "Statistics", center - vec2(0., 20.), 21., pal.accent);
            p.text(
                center + vec2(0., 13.),
                Align2::CENTER_CENTER,
                if stats.sessions == 0 {
                    "Launch a game to start tracking playtime."
                } else {
                    "No playtime in this period."
                },
                medium(15.),
                pal.sub,
            );
        }
        p.hline((r.left() + pad)..=(r.right() - pad), summary_y, Stroke::new(1_f32, rule));
        let items = [
            ("Playtime", duration(total)),
            ("Active days", format!("{active} / {}", self.days)),
            ("Daily average", duration(total / self.days as u64)),
            (
                "Peak day",
                if peak == 0 {
                    "—".into()
                } else {
                    format!("{} · {}", date_str(peak_date), duration(peak))
                },
            ),
        ];
        let mid = summary_y + summary_h * 0.5;
        let usable = w - 2. * pad;
        let starts = [0., 0.23, 0.45, 0.70];
        for (i, (label, value)) in items.iter().enumerate() {
            let x = r.left() + pad + starts[i] * usable;
            if i > 0 {
                p.vline(
                    x - if small { 9. } else { 16. },
                    mid - 8. ..=mid + 8.,
                    Stroke::new(1_f32, rule),
                );
            }
            let end = starts.get(i + 1).map_or(1., |v| *v);
            let room = usable * (end - starts[i])
                - if i == 3 {
                    0.
                } else if small {
                    16.
                } else {
                    26.
                };
            section_info(&p, x, mid, label, value, &pal, if small { 12. } else { 14. }, room);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_buttons_work_on_both_glass_layouts() {
        let history = history::History::new(std::path::Path::new("."), true).0;
        for (w, h, first_x, y) in [(790., 430., 463., 149.), (1000., 600., 665., 189.)] {
            let ctx = Context::default();
            fonts(&ctx);
            let mut chart = Chart::default();
            let frame = |chart: &mut Chart, events| {
                let input = RawInput { screen_rect: Some(box_at(0., 0., w, h)), events, ..Default::default() };
                let _ = ctx.run(input, |ctx| {
                    CentralPanel::default().frame(Frame::none()).show(ctx, |ui| {
                        chart.show(ui, &history, 1., false, true);
                    });
                });
            };
            frame(&mut chart, vec![]);
            for (i, days) in RANGES.into_iter().enumerate() {
                let pos = pos2(first_x + 47. * i as f32, y);
                frame(&mut chart, vec![Event::PointerMoved(pos)]);
                for pressed in [true, false] {
                    frame(&mut chart, vec![Event::PointerButton {
                        pos, pressed, button: PointerButton::Primary, modifiers: Modifiers::NONE,
                    }]);
                }
                assert_eq!(chart.days, days);
            }
        }
    }

    #[test]
    fn home_week_matches_the_chart_and_keeps_zero_days_in_order() {
        let today = jiff::civil::date(2026, 12, 24);
        let mut stats = history::Summary::default();
        stats.daily.insert(today.saturating_sub(7.days()), 1800);
        stats.daily.insert(today.saturating_sub(6.days()), 47);
        stats.daily.insert(today, 125);
        stats.total = 1972;
        let week = Week::from_summary(today, &stats);
        assert_eq!(week.seconds, [47, 0, 0, 0, 0, 0, 125]);
        assert_eq!(week.total, 172);
        assert_eq!(week.lifetime, 1972);
    }

    #[test]
    fn periods_cover_full_calendar_days_and_exclude_outside_records() {
        let end: Date = "2026-01-03".parse().unwrap();
        let mut stats = history::Summary::default();
        for (offset, seconds) in [(0, 60), (6, 90), (7, 120), (13, 30), (90, 60)] {
            stats.daily.insert(end.saturating_sub(offset.days()), seconds);
        }
        for (days, expected) in [(7, 150), (14, 300), (30, 300), (90, 300)] {
            let data = period(&stats, end, days);
            assert_eq!(data.len(), days as usize);
            assert_eq!(data.last(), Some(&(end, 60)));
            assert_eq!(data[days as usize - 2].1, 0);
            assert_eq!(data.iter().map(|(_, n)| n).sum::<u64>(), expected);
        }
        let earlier = period(&stats, end.saturating_sub(7.days()), 7);
        assert_eq!(earlier.last().unwrap().1, 120);
    }

    #[test]
    fn chart_ticks_are_distinct_and_cover_the_peak() {
        for peak in [1, 58, 60, 90, 239, 3600, 15180, 86400, 172801] {
            let step = tick_step(peak);
            assert!(4 * step >= peak);
            let labels: std::collections::BTreeSet<_> = (0..=4).map(|i| tick_label(i * step)).collect();
            assert_eq!(labels.len(), 5);
        }
    }
}
