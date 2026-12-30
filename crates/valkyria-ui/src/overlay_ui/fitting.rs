const FIT_GRID_H: f32 = 445.;
const FIT_PAD: f32 = 16.;
const FIT_LEFT: f32 = 250.;
const FIT_RIGHT: f32 = 352.;
const FIT_HEIGHT: f32 = 644.;

fn fitting_panels(w: f32, h: f32, progress: f32) -> (f32, [Rect; 2]) {
    let scale = (w / 1280.).min(h / 720.);
    let height = FIT_HEIGHT * scale;
    let top = ((h - height) * 0.5).round();
    let slide = (1. - progress) * (FIT_RIGHT + FIT_PAD * 2.) * scale;
    let left = (FIT_PAD * scale - slide).round();
    let right = (w - (FIT_RIGHT + FIT_PAD) * scale + slide).round();
    (
        scale,
        [
            [left, top, FIT_LEFT * scale, height],
            [right, top, FIT_RIGHT * scale, height],
        ],
    )
}

/// Screen-clipped blur regions for the two sliding panels.
pub fn fitting_glass_regions(w: u32, h: u32, progress: f32) -> Vec<[u32; 5]> {
    let (s, panels) = fitting_panels(w as f32, h as f32, progress);
    panels
        .into_iter()
        .filter_map(|[x, y, width, height]| {
            let start = (x.round() as u32).min(w);
            let end = ((x + width).round() as u32).min(w);
            (start < end).then(|| {
                [
                    start,
                    y as u32,
                    end - start,
                    height.round() as u32,
                    (6. * s).round().clamp(3., 10.) as u32,
                ]
            })
        })
        .collect()
}

fn fit_thumb(state: &Wardrobe, height: f32, scale: f32) -> f32 {
    let rows = state.fitting_grid().1 as f32;
    (height * rows / (rows + state.max_row() as f32))
        .max(22. * scale)
        .min(height)
}

fn fit_button(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    m: [f32; 2],
    r: Rect,
    action: Action,
    text: &str,
    primary: bool,
    s: f32,
) {
    let hot = hit(ui, r, action, m);
    let ink = if c.light { DARK_INK } else { WHITE };
    let fill = alpha(
        ink,
        match (primary, hot) {
            (true, true) => 1.,
            (true, false) => 0.94,
            (false, true) => 0.14,
            (false, false) => 0.064,
        },
    );
    c.panel(r, 10. * s, s, fill, alpha(ink, 0.14));
    let [x, y, w, h] = r;
    button_label(
        c,
        [x + 7. * s, y, w - 14. * s, h],
        if primary { 16. * s } else { 15. * s },
        text,
        primary.then_some(fill),
        WHITE,
    );
}

fn fit_text(c: &mut Canvas<'_>, [x, y, w, h]: Rect, px: f32, text: &str, ink: Color, right: bool) {
    let width = c.measure(px, true, c.modern_menu, text);
    let size = px * (w / width.max(1.)).min(1.);
    let start = if right {
        let fitted = if size == px { width } else { c.measure(size, true, c.modern_menu, text) };
        x + w - fitted
    } else {
        x
    };
    c.text(
        start.round(),
        (y + (h - size) * 0.5).round(),
        size,
        true,
        c.modern_menu,
        text,
        ink,
        false,
    );
}

fn wardrobe_tabs(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    state: &Wardrobe,
    [x, y, w, h]: Rect,
    m: [f32; 2],
    s: f32,
    reduced: bool,
) {
    let ink = if c.light { DARK_INK } else { WHITE };
    c.panel([x, y, w, h], 11. * s, s, alpha(ink, 0.052), alpha(ink, 0.13));
    let pad = 3. * s;
    let width = (w - 2. * pad) / FILTERS.len() as f32;
    let target = FILTERS
        .iter()
        .position(|&(id, _)| id == state.filter)
        .unwrap_or(0) as f32;
    let pos = if reduced {
        target
    } else {
        ui.motion.detail(super::detail::Part::WardrobeTab, target, 0.16)
    };
    c.panel(
        [x + pad + pos * width, y + pad, width, h - 2. * pad],
        8. * s,
        s,
        alpha(ink, 0.15),
        alpha(ink, 0.10),
    );
    for (i, (id, name)) in FILTERS.into_iter().enumerate() {
        let r = [x + pad + i as f32 * width, y, width, h];
        let hot = hit(ui, r, Action::Filter(id), m);
        if hot && id != state.filter {
            c.panel(
                [r[0], y + pad, width, h - 2. * pad],
                8. * s,
                s,
                alpha(ink, 0.08),
                [0.; 4],
            );
        }
        let size = if w > 450. * s { 15. } else { 12.5 };
        label(
            c,
            [r[0] + 2. * s, y, width - 4. * s, h],
            size * s,
            name,
            if hot || id == state.filter { WHITE } else { INK_2 },
        );
    }
}

// Rows 0 and 1 are the visible catalog. Row 2 holds the equipped outfit.
fn fit_art(c: &mut Canvas<'_>, index: usize, item: Item, [x, y, w, h]: Rect) {
    let side = FITTING_TILE as f32;
    let size = side * 3.;
    let aspect = if item.cape().is_some() { 5. / 8. } else { 1. };
    let u = (index % 3) as f32 * side;
    let v = (index / 3) as f32 * side;
    let uv = [
        (u + 0.5) / size,
        (v + 0.5) / size,
        (u + side * aspect - 0.5) / size,
        (v + side - 0.5) / size,
    ];
    let height = h.min(w / aspect).round();
    let width = (height * aspect).round();
    c.current_list_mut(ScreenTexture::DynamicUiIcon(FITTING_ATLAS))
        .push_textured_rect(
            (x + (w - width) * 0.5).round(),
            (y + (h - height) * 0.5).round(),
            width,
            height,
            uv,
            WHITE,
        );
}

fn outfit_switcher(
    c: &mut Canvas<'_>,
    ui: &mut OverlayUiState,
    m: [f32; 2],
    [x, y, w, h]: Rect,
    title: &str,
    s: f32,
) {
    let ink = if c.light { DARK_INK } else { WHITE };
    c.panel([x, y, w, h], 11. * s, s, alpha(ink, 0.052), alpha(ink, 0.13));
    label(c, [x + h, y, w - 2. * h, h], 15. * s, title, WHITE);
    for step in [-1, 1] {
        let dir = step as f32;
        let left = if step < 0 { x } else { x + w - h };
        let hot = hit(ui, [left, y, h, h], Action::Outfit(step), m);
        if hot {
            c.panel(
                [left + 3. * s, y + 3. * s, h - 6. * s, h - 6. * s],
                8. * s,
                s,
                alpha(ink, 0.11),
                [0.; 4],
            );
        }
        let cx = left + h * 0.5;
        let cy = y + h * 0.5;
        let color = alpha(ink, if hot { 1. } else { 0.83 });
        c.push_solid(|d| {
            d.push_rect(
                (cx - dir * h * 0.5).round(),
                y + 9. * s,
                s.max(1.),
                h - 18. * s,
                alpha(ink, 0.12),
            );
            for sign in [-1., 1.] {
                d.push_solid_line(
                    cx - dir * 2. * s,
                    cy + sign * 4. * s,
                    cx + dir * 2. * s,
                    cy,
                    (1.7 * s).max(1.),
                    0.4,
                    color,
                );
            }
        });
    }
}

pub(super) fn fitting(
    c: &mut Canvas<'_>,
    rt: &OverlayRuntime,
    ui: &mut OverlayUiState,
    tel: &OverlayTelemetry,
    [w, h]: [f32; 2],
    m: [f32; 2],
) {
    let state = &rt.wardrobe;
    let reduced = rt.store.prefs.reduce_motion;
    let t = state.approach(tel.elapsed_secs, reduced).unwrap_or(1.);
    ui.live_preview = true;
    let ink = if c.light { DARK_INK } else { WHITE };
    let theme = super::native::Theme::new(rt);
    let fill = alpha(mix(theme.base, theme.card, 0.58), 0.89);
    let outline = alpha(ink, 0.14);
    let (s, panels) = fitting_panels(w, h, t);
    let [[left, top, ..], [right, ..]] = panels;
    let inset = FIT_PAD;
    let at = |base: f32, dx: f32, y: f32, width: f32, height: f32| {
        [base + dx * s, top + y * s, width * s, height * s]
    };
    let l = |dx, y, width, height| at(left, dx + inset, y, width, height);
    let r = |dx, y, width, height| at(right, dx + inset, y, width, height);
    let lw = FIT_LEFT - 2. * inset;
    let rw = FIT_RIGHT - 2. * inset;
    let ready = tel.avatar.available;
    c.push_solid(|d| d.push_rect(0., 0., w, h, [0.012, 0.013, 0.03, 0.12 * t]));
    if t >= 1. {
        let start = left + FIT_LEFT * s;
        hit(ui, [start, 0., (right - start).max(0.), h], Action::Orbit, m);
    }
    for panel in panels {
        c.panel(panel, 14. * s, s, fill, outline);
        c.push_solid(|d| {
            d.push_rect(
                panel[0] + inset * s,
                (top + 565. * s).round(),
                panel[2] - 2. * inset * s,
                s.max(1.),
                outline,
            )
        });
    }

    fit_text(c, l(0., 12., 135., 36.), 21. * s, "Equipped", WHITE, false);
    let worn = state.equipped.iter().flatten().count();
    let status = if state.save_error {
        "Save failed".to_owned()
    } else {
        format!("{worn} / 3")
    };
    fit_text(c, l(135., 12., 83., 36.), 14. * s, &status, INK_2, true);
    outfit_switcher(
        c,
        ui,
        m,
        l(0., 56., lw, 38.),
        &format!("Outfit {}", state.saved.index + 1),
        s,
    );

    c.panel(l(0., 110., lw, 255.), 11. * s, s, alpha(ink, 0.04), outline);
    for (slot, title) in ["Wings", "Cape / Back", "Head"].into_iter().enumerate() {
        let y = 110. + slot as f32 * 85.;
        let row = l(0., y, lw, 85.);
        let hot = hit(ui, row, Action::Slot(slot), m);
        if slot > 0 {
            c.push_solid(|d| {
                d.push_rect(
                    row[0] + 10. * s,
                    row[1].round(),
                    (lw - 20.) * s,
                    s.max(1.),
                    outline,
                )
            });
        }
        if hot {
            c.panel(l(3., y + 3., lw - 6., 79.), 8. * s, s, alpha(ink, 0.07), [0.; 4]);
        }
        let thumb = l(10., y + 13., 59., 59.);
        c.panel(thumb, 9. * s, s, alpha(ink, 0.06), outline);
        let piece = state.equipped[slot];
        if let Some(item) = piece {
            if ready {
                fit_art(c, 6 + slot, item, l(13., y + 16., 53., 53.));
            }
        } else {
            super::icons::draw_icon(
                c,
                super::icons::IconKind::Plus,
                thumb[0] + thumb[2] * 0.5,
                thumb[1] + thumb[3] * 0.5,
                18. * s,
                alpha(ink, 0.7),
            );
        }
        fit_text(c, l(81., y + 20., 127., 21.), 14. * s, title, INK_2, false);
        fit_text(
            c,
            l(81., y + 41., 127., 23.),
            16. * s,
            piece.map_or("Empty", |v| v.details().0),
            WHITE,
            false,
        );
    }
    fit_button(
        c,
        ui,
        m,
        l(0., 375., lw, 40.),
        Action::Clear,
        "Clear outfit",
        false,
        s,
    );
    let local_count = state.local.available.iter().filter(|&&v| v).count();
    fit_text(c, l(0., 439., 146., 30.), 16. * s, "Local capes", WHITE, false);
    fit_text(
        c,
        l(146., 439., 72., 30.),
        13. * s,
        &format!("{local_count} / {}", LOCAL_CAPES.len()),
        INK_2,
        true,
    );
    let custom = state.selected.local_index().is_some();
    fit_button(
        c,
        ui,
        m,
        l(0., 474., if custom { 122. } else { lw }, 40.),
        Action::ImportCape,
        state.import_label(),
        false,
        s,
    );
    if custom {
        fit_button(
            c,
            ui,
            m,
            l(130., 474., 88., 40.),
            Action::DeleteCape,
            state.delete_label(),
            false,
            s,
        );
    }
    label(
        c,
        l(0., 519., lw, 32.),
        13.5 * s,
        state.local.message.unwrap_or("5:8 image · Only visible to you"),
        INK_2,
    );
    fit_button(c, ui, m, l(0., 580., lw, 48.), Action::Done, "Done", false, s);

    let count = state.visible().count();
    fit_text(c, r(0., 12., 164., 36.), 21. * s, "Wardrobe", WHITE, false);
    fit_text(
        c,
        r(164., 12., 156., 36.),
        14. * s,
        &format!("{count} cosmetics"),
        INK_2,
        true,
    );
    wardrobe_tabs(c, ui, state, r(0., 56., rw, 38.), m, s, reduced);
    let (cols, rows) = state.fitting_grid();
    let max = state.max_row();
    let tiles = state.fitting_tiles();
    let item = state.selected;
    let gap = 7.;
    let cw = (rw + gap) / cols as f32 - gap;
    let ch = (FIT_GRID_H + gap) / rows as f32 - gap;
    ui.scroll_area = Some(at(right, 0., 110., FIT_RIGHT, FIT_GRID_H));
    for (i, entry) in tiles[..6].iter().enumerate() {
        let Some(piece) = *entry else { continue };
        let x = (i % cols) as f32 * (cw + gap);
        let y = 110. + (i / cols) as f32 * (ch + gap);
        let card = r(x, y, cw, ch);
        let hot = hit(ui, card, Action::Try(piece), m);
        let selected = piece == item;
        let equipped = state.equipped.contains(&Some(piece));
        let (name, rgb) = piece.details();
        let tint = rgb_u8(rgb, 1.);
        let border = if selected {
            alpha(ink, 0.83)
        } else if hot {
            alpha(ink, 0.44)
        } else {
            outline
        };
        c.panel(
            card,
            11. * s,
            s,
            alpha(
                mix(ink, tint, 0.50),
                if selected {
                    0.14
                } else if hot {
                    0.10
                } else {
                    0.044
                },
            ),
            border,
        );
        // Reserve horizontal space for the check so caption baselines stay aligned.
        if ready {
            fit_art(c, i, piece, r(x + 3., y + 4., cw - 6., ch - 35.));
        }
        let mark = if equipped { 16. } else { 0. };
        let caption = r(x + 4. + mark, y + ch - 30., cw - 8. - mark, 27.);
        label(c, caption, 14. * s, name, WHITE);
        if equipped {
            let tx = caption[0] - 12. * s;
            let ty = caption[1] + caption[3] * 0.5;
            let weight = (2. * s).max(1.);
            c.push_solid(|d| {
                d.push_solid_line(tx, ty, tx + 3. * s, ty + 3. * s, weight, 0.4, ink);
                d.push_solid_line(
                    tx + 3. * s,
                    ty + 3. * s,
                    tx + 10. * s,
                    ty - 4. * s,
                    weight,
                    0.4,
                    ink,
                );
            });
        }
    }
    if max > 0 {
        let thumb = fit_thumb(state, FIT_GRID_H * s, s);
        let offset = (FIT_GRID_H * s - thumb) * state.first_row.min(max) as f32 / max as f32;
        let [x, y, w, h] = at(right, FIT_RIGHT - 10., 110., 3., FIT_GRID_H);
        c.push_solid(|d| {
            d.push_rounded_rect(x, y, w, h, w * 0.5, alpha(ink, 0.10));
            d.push_rounded_rect(x, y + offset, w, thumb, w * 0.5, alpha(ink, 0.53));
        });
    }
    let name = item.details().0;
    let (a, verb) = if state.equipped.contains(&Some(item)) {
        (Action::Wear(item), "Remove")
    } else if state.trying {
        (Action::Wear(item), "Wear")
    } else {
        (Action::Try(item), "Try on")
    };
    fit_button(
        c,
        ui,
        m,
        r(0., 580., rw, 48.),
        a,
        &format!("{verb} {name}"),
        true,
        s,
    );
    if t < 1. || state.returning.is_some() {
        ui.hits.clear();
        ui.scroll_area = None;
    }
}
