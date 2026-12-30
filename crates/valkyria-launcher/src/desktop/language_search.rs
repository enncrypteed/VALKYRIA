//! Language search is local. The selected pack changes only on click or Enter.
use super::*;

fn normalized(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'ñ' => 'n',
            'ç' => 'c',
            'ê' | 'é' => 'e',
            'ü' => 'u',
            'ї' => 'і',
            other => other,
        })
        .collect()
}

fn matches_language(pack: &languages::Pack, query: &str) -> bool {
    let q = normalized(query);
    q.is_empty()
        || normalized(pack.name).contains(&q)
        || pack.aliases.contains(&q)
        || q.split(['-', '_']).next() == Some(pack.code)
}

impl Review {
    pub(super) fn language_page(&mut self, ui: &mut Ui, scene: &landscape::Brand, animate: bool) {
        let area = ui.max_rect();
        let pal = palette(ui);
        let l = &PACKS[self.language];

        let compact = area.width() < 1100.;
        let short = area.height() < 630.;
        let width = if compact {
            area.width().min(650.) - 80.
        } else {
            (area.width() * 0.5 - 98.).min(590.)
        };
        let x = if compact {
            area.center().x - width * 0.5
        } else {
            area.center().x + 18.
        };
        let footer = area.bottom() - if short { 70. } else { 84. };
        let span = (footer - 74.).min(536.);
        let y = 60. + (footer - 60. - span) * 0.5;
        let t = self.language_progress(ui.ctx(), animate);
        let mut content = ui.new_child(UiBuilder::new().max_rect(area).id_salt("language-content"));
        content.set_opacity(((t - 0.25) / 0.75).clamp(0., 1.));
        let ui = &mut content;
        let p = ui.painter().clone();
        let x = x + 18. * (1. - t).powi(3);
        scene.mark(&p, pos2(99., 31.), 136.);
        p.rect_filled(box_at(0., 0., area.width(), 3.), 0., pal.line);
        p.rect_filled(box_at(0., 0., area.width() * 0.5, 3.), 0., pal.accent);
        let title_size = if short { 29. } else { 35. };
        p.text(
            pos2(x, y + 21.),
            Align2::LEFT_CENTER,
            l.choose,
            semibold(title_size),
            pal.ink,
        );
        p.text(
            pos2(x, y + 56.),
            Align2::LEFT_CENTER,
            l.scope,
            medium(15.),
            pal.sub,
        );
        let field = box_at(x, y + 82., width, 44.);
        // The scene is already softened underneath the language pane.
        let hot = ui.rect_contains_pointer(field);
        let over = transition(ui.ctx(), ui.id().with("language-field-hover"), hot, 0.14);
        let tint = if pal.light { 0.32 } else { 0.068 };
        p.rect_filled(
            field,
            12.,
            Color32::WHITE.gamma_multiply(tint + 0.04 * over),
        );
        let input_area = Rect::from_min_max(
            field.min,
            field.max - vec2(if self.query.is_empty() { 0. } else { 40. }, 0.),
        );
        let field_hit = ui
            .interact(input_area, ui.id().with("search-surface"), Sense::click())
            .on_hover_cursor(CursorIcon::Text);
        glyph(
            &p,
            "Search",
            field.left_center() + vec2(21., 0.),
            18.,
            pal.sub,
        );
        let edit = ui.put(
            box_at(x + 40., field.top() + 10., width - 84., 24.),
            TextEdit::singleline(&mut self.query)
                .id_salt("setup-search")
                .font(medium(15.))
                .text_color(pal.ink)
                .frame(false)
                .clip_text(true),
        );
        search::search_label(&edit, l.search, &self.query);
        if search_shortcut(ui) || field_hit.clicked() {
            edit.request_focus();
        }
        let focus = transition(ui.ctx(), edit.id.with("focus"), edit.has_focus(), 0.15);
        let edge = pal.ink.gamma_multiply(0.17 + over * 0.09);
        let ink = blend(edge, pal.accent, focus);
        p.hline(
            field.left() + 13. ..=field.right() - 13.,
            field.top() + 1.,
            Stroke::new(
                1_f32,
                Color32::WHITE.gamma_multiply(if pal.light { 0.34 } else { 0.07 }),
            ),
        );
        p.rect_stroke(field, 12., Stroke::new(1_f32, ink));
        if !self.query.is_empty() {
            let clear =
                Rect::from_center_size(field.right_center() - vec2(21., 0.), vec2(32., 32.));
            let b = hit(ui, clear, "clear-languages");
            glyph(
                &p,
                "Close",
                clear.center(),
                15.,
                if b.hovered() { pal.ink } else { pal.sub },
            );
            if b.clicked() {
                self.query.clear();
                edit.request_focus();
            }
        }
        let region = box_at(x, y + 140., width, span - 140.);
        let mut list = ui.new_child(
            UiBuilder::new()
                .max_rect(region)
                .layout(Layout::top_down(Align::Min)),
        );
        list.set_clip_rect(region);
        let choices: Vec<_> = PACKS
            .iter()
            .enumerate()
            .filter(|(_, pack)| matches_language(pack, &self.query))
            .collect();
        let enter = edit.lost_focus()
            && !self.query.trim().is_empty()
            && ui.input(|i| i.key_pressed(Key::Enter));
        if choices.is_empty() {
            p.text(
                region.center(),
                Align2::CENTER_CENTER,
                l.empty,
                medium(15.),
                pal.sub,
            );
        }
        let mut scroll = ScrollArea::vertical()
            .id_salt("setup-languages")
            .auto_shrink([false, false]);
        if edit.changed() || self.reveal {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        let mut select = None;
        scroll.show(&mut list, |ui| {
            ui.spacing_mut().item_spacing.y = 4.;
            for &(i, pack) in &choices {
                let (r, b) = ui.allocate_exact_size(
                    vec2(width - 15., if short { 44. } else { 50. }),
                    Sense::click(),
                );
                let b = b.on_hover_cursor(CursorIcon::PointingHand);
                let on = self.language == i;
                b.widget_info(|| {
                    WidgetInfo::selected(WidgetType::SelectableLabel, true, on, pack.name)
                });
                if (on && self.reveal) || b.gained_focus() {
                    b.scroll_to_me(None);
                }
                let hover = transition(ui.ctx(), b.id, b.hovered() || b.has_focus(), 0.12);
                let paint = ui.painter();
                if on || hover > 0. {
                    paint.rect_filled(
                        r,
                        11.,
                        if on {
                            pal.primary
                        } else {
                            pal.ink.gamma_multiply(0.075 * hover)
                        },
                    );
                }
                let color = if on { pal.on_primary } else { pal.ink };
                paint.text(
                    r.left_center() + vec2(16., 0.),
                    Align2::LEFT_CENTER,
                    pack.name,
                    medium(16.),
                    color,
                );
                if on {
                    let c = r.right_center() - vec2(23., 0.);
                    paint.add(Shape::line(
                        vec![c + vec2(-6., 0.), c + vec2(-2., 4.), c + vec2(6., -5.)],
                        Stroke::new(2_f32, color),
                    ));
                } else {
                    paint.text(
                        r.right_center() - vec2(16., 0.),
                        Align2::RIGHT_CENTER,
                        pack.code.to_ascii_uppercase(),
                        medium(12.),
                        pal.sub,
                    );
                }
                if b.clicked() {
                    select = Some(i);
                }
            }
        });
        self.reveal = false;
        if enter && let Some(&(i, _)) = choices.first() {
            select = Some(i);
        }
        if let Some(i) = select {
            self.language = i;
            self.checked = false;
            self.query.clear();
            self.reveal = true;
        }
        p.hline(area.x_range(), footer, Stroke::new(1_f32, pal.line));
        let right = area.right() - 36.;
        let mid = (footer + area.bottom()) * 0.5;
        let next = box_at(right - 148., mid - 22., 148., 44.);
        let back = box_at(right - 288., mid - 22., 128., 44.);
        for (r, label, primary) in [(back, l.back, false), (next, l.next, true)] {
            if primary && !choices.iter().any(|(i, _)| *i == self.language) {
                p.rect_filled(r, 12., pal.primary.gamma_multiply(0.28));
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    semibold(15.),
                    pal.sub,
                );
                continue;
            }
            let b = hit(ui, r, label);
            b.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
            let hot = b.hovered() || b.has_focus();
            let bg = if primary {
                pal.primary
            } else {
                blend(pal.bg, pal.ink, 0.075)
            };
            let fg = if primary { pal.on_primary } else { pal.ink };
            p.rect_filled(r, 12., if hot { blend(bg, fg, 0.09) } else { bg });
            p.text(r.center(), Align2::CENTER_CENTER, label, semibold(15.), fg);
            if b.clicked() {
                self.advance(if primary || self.from_documents {
                    Step::Documents
                } else {
                    Step::Hello
                });
            }
        }
    }
}

#[test]
fn language_aliases() {
    for (q, code) in [
        (" ESPANOL ", "es"),
        ("rus", "ru"),
        ("portugues", "pt"),
        ("uk-UA", "uk"),
        ("Deutsch", "de"),
        ("Рус", "ru"),
        ("français", "fr"),
    ] {
        assert!(
            PACKS
                .iter()
                .any(|p| p.code == code && matches_language(p, q))
        );
    }
    assert!(PACKS.iter().all(|p| !matches_language(p, "zzz")));
}
