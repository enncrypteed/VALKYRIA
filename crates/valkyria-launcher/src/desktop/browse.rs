//! Browse uses the same registry, search terms and icon masks as the running client.
use super::*;
use valkyria_ui::{
    overlay_state::{ModId, ModLibrary},
    overlay_ui::{mod_icon_mask, mod_matches_query},
};
use std::path::PathBuf;
use search::search_field;
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Filter {
    #[default]
    All,
    Included,
    Removed,
    Hud,
    Pvp,
    Visuals,
    Qol,
}

impl Filter {
    fn accepts(self, id: ModId, library: &ModLibrary) -> bool {
        match self {
            Self::All => true,
            Self::Included => library.includes(id),
            Self::Removed => !library.includes(id),
            Self::Hud => id.meta().cat_hud,
            Self::Pvp => id.meta().cat_pvp,
            Self::Visuals => id.is_visual(),
            Self::Qol => id.meta().cat_qol,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::All => "All mods",
            Self::Included => "Included",
            Self::Removed => "Removed",
            Self::Hud => "HUD",
            Self::Pvp => "PvP",
            Self::Visuals => "Visuals",
            Self::Qol => "Quality of Life",
        }
    }
}

pub(super) struct Browser {
    dir: PathBuf,
    library: ModLibrary,
    filter: Filter,
    query: String,
    confirm: Option<bool>,
    error: Option<String>,
    icons: TextureHandle,
    pub(super) preview_scrolled: bool,
}
impl Browser {
    pub fn new(ctx: &Context, dir: PathBuf) -> Self {
        let masks = ModId::ALL.map(mod_icon_mask);
        let rows = masks.len().div_ceil(7);
        let mut pixels = Vec::with_capacity(448 * 64 * rows);
        for group in masks.chunks(7) {
            for row in 0..64 {
                for mask in group {
                    pixels.extend(
                        mask[row * 64..row * 64 + 64]
                            .iter()
                            .map(|&a| Color32::from_white_alpha(a)),
                    );
                }
                pixels.resize(pixels.len() + (7 - group.len()) * 64, Color32::TRANSPARENT);
            }
        }
        let icons = ctx.load_texture(
            "VALKYRIA mod symbols",
            ColorImage {
                size: [448, 64 * rows],
                pixels,
            },
            TextureOptions::LINEAR,
        );
        let mut result = Self {
            dir,
            icons,
            preview_scrolled:false,
            library: Default::default(),
            filter: Filter::All,
            query: String::new(),
            confirm: None,
            error: None,
        };
        result.reload();
        result
    }
    pub(super) fn included_count(&self) -> Option<usize> {
        self.error.is_none().then(|| self.library.included_count())
    }

    pub fn reload(&mut self) {
        self.confirm = None;
        match ModLibrary::load(&self.dir) {
            Ok(m) => {
                self.library = m;
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }
    pub fn escape(&mut self) -> bool {
        if self.confirm.take().is_some() {
            true
        } else if !self.query.is_empty() {
            self.query.clear();
            true
        } else if self.filter != Filter::All {
            self.filter = Filter::All;
            true
        } else {
            false
        }
    }
    fn change(&mut self, ids: &[ModId], remove: bool) {
        self.confirm = None;
        if let Err(e) = self.library.update(&self.dir, ids, remove) {
            self.error = Some(e);
        }
    }
    fn symbol(&self, p: &Painter, id: ModId, at: Pos2, size: f32, ink: Color32) {
        let n = id as usize;
        let uv = box_at(
            (n % 7) as f32 / 7.,
            (n / 7) as f32 / ModId::ALL.len().div_ceil(7) as f32,
            1. / 7.,
            1. / ModId::ALL.len().div_ceil(7) as f32,
        );
        p.image(
            self.icons.id(),
            Rect::from_center_size(at, Vec2::splat(size)),
            uv,
            ink,
        );
    }
    fn results(&self) -> Cow<'static, [ModId]> {
        let query = self.query.trim();
        if self.filter == Filter::All && query.is_empty() {
            return Cow::Borrowed(&ModId::ALL);
        }
        let query = query.to_lowercase();
        ModId::ALL.into_iter()
            .filter(|&id| self.filter.accepts(id, &self.library) && mod_matches_query(id, &query))
            .collect()
    }
    pub fn filter_all(&mut self) {
        self.query.clear();
        self.filter = Filter::All;
    }
    pub fn preview_removed(&mut self) {
        self.reload();
        self.filter = Filter::Removed;
    }
}

#[derive(Clone, Copy)]
struct LayoutBox {
    left: f32,
    top: f32,
    side: f32,
    x: f32,
    w: f32,
    bottom: f32,
    small: bool,
}
impl LayoutBox {
    fn new(w: f32, h: f32) -> Self {
        let small = w < 990. || h < 640.;
        let pad = ((w - 1330.) * 0.5).max(if small { 24. } else { 48. });
        let left = pad;
        let side = if small { 168. } else { 184. };
        let x = left + side + if small { 24. } else { 32. };
        Self {
            left,
            top: if small { 83. } else { 94. },
            side,
            x,
            w: w - pad - x,
            bottom: h - if small { 17. } else { 31. },
            small,
        }
    }
    fn sidebar(self, ui: &Ui) {
        let c = palette(ui);
        let x = self.left + self.side + if self.small { 12. } else { 16. };
        ui.painter().vline(x, self.top..=self.bottom, Stroke::new(1_f32, c.ink.gamma_multiply(0.10)));
    }

    fn caption(self, ui: &Ui, name: &str, y: f32) {
        let c = palette(ui);
        ui.painter().text(
            pos2(self.left + 11., y),
            Align2::LEFT_CENTER,
            name,
            semibold(11.5),
            blend(c.sub,c.ink,0.28),
        );
    }
    fn side_item(
        self,
        ui: &mut Ui,
        y: f32,
        title: &str,
        icon: &str,
        count: Option<usize>,
        active: bool,
    ) -> bool {
        let c = palette(ui);
        let h = if self.small { 33. } else { 39. };
        let r = box_at(self.left, y, self.side, h);
        let b = hit(ui, r, title);
        let p = ui.painter();
        let over = transition(ui.ctx(), b.id.with("over"), b.hovered() || b.has_focus(), 0.13);
        let selected = transition(ui.ctx(), b.id.with("selected"), active, 0.16);
        b.widget_info(||WidgetInfo::selected(WidgetType::SelectableLabel,true,active,title));
        let active_ink = buttons::segment(ui,r,&b,active);
        let ink = blend(active_ink,c.accent,0.42);
        let offset = over * 2. + selected;
        glyph(p, icon, r.left_center() + vec2(21. + offset, 0.), 17. + over, ink);
        let size = if self.small {13.} else {14.5};
        p.text(
            r.left_center() + vec2(40. + offset, 0.),
            Align2::LEFT_CENTER,
            title,
            if active { semibold(size) } else { medium(size) },
            active_ink,
        );
        if let Some(n) = count {
            let at = r.right_center() - vec2(23., 0.);
            p.rect_filled(Rect::from_center_size(at,vec2(27.,20.)),6.,
                c.ink.gamma_multiply(0.055+selected*0.06));
            p.text(at, Align2::CENTER_CENTER, n.to_string(), semibold(11.5), active_ink);
        }
        b.clicked()
    }
    fn heading(self, ui: &mut Ui, title: &str, query: &mut String, ph: &str) -> bool {
        let c = palette(ui);
        let p = ui.painter().clone();
        p.text(
            pos2(self.x, self.top + 18.),
            Align2::LEFT_CENTER,
            title,
            semibold(if self.small { 23. } else { 28. }),
            c.ink,
        );
        let width = (self.w * 0.36).clamp(207., 284.);
        let r = box_at(self.x + self.w - width, self.top, width, 38.);
        search_field(ui,r,query,ph)
    }
}
fn pill(ui: &Ui, r: Rect, tag: &str, label: &str, ink: Color32, bg: Color32) -> bool {
    let b = hit(ui, r, tag);
    let p = ui.painter();
    let hot=transition(ui.ctx(),b.id.with("bulk-hover"),b.hovered() || b.has_focus(),0.13);
    p.rect(r,9.,blend(bg,ink,hot*0.095),Stroke::new(1_f32,ink.gamma_multiply(if b.has_focus(){0.9}else{0.14+hot*0.25})));
    pointer_glow(p,r,9.,&b,ink,hot*0.08);
    let extra=if matches!(tag,"Remove all"|"Restore all") {10.}else{0.};
    let text=p.layout_no_wrap(label.into(),semibold(12.5),ink);
    if extra>0. {
        glyph(p,if tag=="Remove all"{"Trash"}else{"Reset"},r.center()-vec2(text.size().x*0.5+3.,0.),15.,ink);
    }
    p.galley(r.center()+vec2(extra,0.)-text.size()*0.5,text,ink);
    b.clicked()
}

impl Desktop {
    pub(super) fn browse_page(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let layout = LayoutBox::new(w, h);
        layout.sidebar(ui);
        let LayoutBox {
            left,
            top,
            side,
            x,
            w: width,
            bottom,
            small,
        } = layout;
        let c = palette(ui);
        let browser = &mut self.browse;
        let p = ui.painter().clone();
        let mut y = top + 10.;
        layout.caption(ui, "LIBRARY", y);
        y += 17.;
        let row = if small { 36. } else { 43. };
        let mut reset = layout.heading(ui, "Mods", &mut browser.query, "Search mods");
        let all = ModId::ALL.len();
        let included = browser.library.included_count();
        for (f, icon) in [
            (Filter::All, "Grid"),
            (Filter::Included, "Check"),
            (Filter::Removed, "Trash"),
            (Filter::Hud, "Layout"),
            (Filter::Pvp, "Sword"),
            (Filter::Visuals, "Eye"),
            (Filter::Qol, "Star"),
        ] {
            if f == Filter::Hud {
                y += if small { 17. } else { 26. };
                layout.caption(ui, "CATEGORIES", y);
                y += 17.;
            }
            let count = match f {
                Filter::All => None,
                Filter::Included => Some(included),
                Filter::Removed => Some(all - included),
                _ => Some(ModId::ALL.iter().filter(|&&id| f.accepts(id, &browser.library)).count()),
            };
            if layout.side_item(ui, y, f.label(), icon, count, browser.filter == f) {
                browser.filter = f;
                browser.confirm = None;
                reset = true;
            }
            y += row;
        }
        let by = bottom - 78.;
        p.hline(
            left + 9.0..=left + side - 9.,
            by - 13.,
            Stroke::new(1_f32, c.line),
        );
        if let Some(remove) = browser.confirm {
            p.text(
                pos2(left + 10., by + 10.),
                Align2::LEFT_CENTER,
                if remove {
                    "Remove all mods?"
                } else {
                    "Restore all mods?"
                },
                semibold(13.5),
                c.ink,
            );
            let half = (side - 6.) * 0.5;
            if pill(
                ui,
                box_at(left, by + 33., half, 34.),
                "cancel-bulk",
                "Cancel",
                c.ink,
                c.surface,
            ) {
                browser.confirm = None;
            }
            if pill(
                ui,
                box_at(left + half + 6., by + 33., half, 34.),
                "confirm-bulk",
                if remove { "Remove" } else { "Restore" },
                Color32::WHITE,
                if remove {
                    Color32::from_rgb(179, 55, 82)
                } else {
                    c.purple
                },
            ) {
                browser.change(&ModId::ALL, remove);
                reset = true;
            }
        } else {
            for (i, (remove, name, available)) in [
                (false, "Restore all", included < all),
                (true, "Remove all", included > 0),
            ]
            .into_iter()
            .enumerate()
            {
                let r = box_at(left, by + i as f32 * 40., side, 34.);
                if available && browser.error.is_none() {
                    if pill(
                        ui,
                        r,
                        name,
                        name,
                        if remove { c.red } else { c.ink },
                        if remove { c.red.gamma_multiply(0.11) } else { buttons::surface(c) },
                    ) {
                        browser.confirm = Some(remove);
                    }
                } else {
                    p.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        name,
                        medium(12.5),
                        blend(c.sub,c.ink,0.1).gamma_multiply(0.72),
                    );
                }
            }
        }
        let items = browser.results();
        let header = top + if small { 54. } else { 60. };
        let status = if !browser.query.trim().is_empty() {
            format!("{} results", items.len())
        } else if browser.filter != Filter::All {
            format!("{} · {}", browser.filter.label(), items.len())
        } else if included==all {
            format!("{all} included")
        } else {
            format!("{included} of {all} included")
        };
        let count_pos=pos2(x + if small {76.}else{90.},top+19.);
        let label=p.layout_no_wrap(status,semibold(12.),blend(c.sub,c.ink,0.42));
        let badge=Rect::from_min_size(count_pos-vec2(0.,12.),vec2(label.size().x+20.,24.));
        p.rect_filled(badge,8.,c.ink.gamma_multiply(0.075));
        p.galley(badge.center()-label.size()*0.5,label,c.ink);
        let area = Rect::from_min_max(pos2(x, header), pos2(x + width + 10., bottom));
        if let Some(msg) = &browser.error {
            p.text(
                area.left_top() + vec2(0., 18.),
                Align2::LEFT_CENTER,
                "Could not load the mod library",
                semibold(17.),
                c.red,
            );
            let g = p.layout(msg.clone(), medium(13.), c.sub, width);
            p.galley(area.left_top() + vec2(0., 42.), g, c.sub);
            if pill(
                ui,
                box_at(x, area.top() + 110., 120., 36.),
                "reload",
                "Retry",
                c.ink,
                c.panel,
            ) {
                browser.reload();
            }
            return;
        }
        if items.is_empty() {
            let msg = if !browser.query.is_empty() {
                "No matching mods"
            } else if browser.filter == Filter::Removed {
                "No mods removed"
            } else {
                "No mods in this section"
            };
            p.text(
                area.center() - vec2(0., 23.),
                Align2::CENTER_CENTER,
                msg,
                semibold(19.),
                c.ink,
            );
            if pill(
                ui,
                Rect::from_center_size(area.center() + vec2(0., 20.), vec2(148., 36.)),
                "reset-filters",
                "Show all mods",
                c.accent,
                c.selected,
            ) {
                browser.filter_all();
            }
            return;
        }
        let mut list = ui.new_child(UiBuilder::new().id_salt("browser-list").max_rect(area));
        let columns = if area.width() >= 1080. { 3 } else if area.width() >= 700. { 2 } else { 1 };
        let gap = 12.;
        let visible = (area.height() / if columns == 1 { 68. } else { 92. }).round().max(1.);
        let height = (area.height() + gap) / visible - gap;
        list.spacing_mut().item_spacing.y = gap;
        let mut scroll = ScrollArea::vertical()
            .id_salt("mod-scroll")
            .auto_shrink([false, false]);
        if reset {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        if self.preview.is_some() && browser.preview_scrolled {
            scroll=scroll.vertical_scroll_offset((height+gap)*4.5);
        }
        let mut change = None;
        // Register every mod for keyboard traversal, but paint only the visible rows.
        scroll.show(&mut list, |ui| {
            for row in 0..items.len().div_ceil(columns) {
                let (full, _) = ui.allocate_exact_size(vec2(ui.available_width() - 12., height), Sense::hover());
                let cell = (full.width() + gap) / columns as f32 - gap;
                for column in 0..columns {
                    let Some(&id) = items.get(row * columns + column) else { break };
                    let r = box_at(full.left() + column as f32 * (cell + gap), full.top(), cell, height);
                    let meta = id.meta();
                    let included = browser.library.includes(id);
                    let track = Rect::from_center_size(r.right_center() - vec2(38., 0.), vec2(40., 22.));
                    let button = hit(ui, r, meta.name);
                    button.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, included, meta.name));
                    if button.gained_focus() { button.scroll_to_me(None); }
                    if button.clicked() { change = Some((id, included)); }
                    if !ui.is_rect_visible(r) { continue; }
                    let p = &buttons::scrolling(ui,r);
                    let hover = transition(ui.ctx(), button.id.with("row"), button.hovered() || button.has_focus(), 0.14);
                    let active = transition(ui.ctx(), button.id.with("tint"), included, 0.16);
                    let down = transition(ui.ctx(), button.id.with("press"), button.is_pointer_button_down_on(), 0.07);
                    let fill=blend(buttons::surface(c), c.accent, 0.067*hover + 0.046*down);
                    let edge=blend(buttons::edge(c),c.accent,0.56*hover);
                    p.rect(r.shrink(0.5 + down), 12., fill, Stroke::new(1_f32, edge));
                    pointer_glow(p, r.shrink(2.), 11., &button, c.accent, hover * if c.light { 0.065 } else { 0.18 });
                    if button.has_focus() { p.rect_stroke(r.shrink(2.), 11., Stroke::new(2_f32, c.accent)); }
                    let at = r.left_center() + vec2(36., 0.);
                    let tint = blend(c.sub, c.accent, active * (0.84 + 0.16 * hover));
                    let emblem = Rect::from_center_size(at, Vec2::splat(38.));
                    p.rect(emblem,10.,tint.gamma_multiply(0.075+0.07*active+hover*0.09),
                        Stroke::new(1_f32,tint.gamma_multiply(0.11+0.10*hover)));
                    browser.symbol(p, id, at, 20. + hover - down, tint);
                    let left = at.x + 32.;
                    let max_desc = track.left() - 14. - left;
                    let mut job = egui::text::LayoutJob::simple(
                        meta.desc.into(), medium(12.5), blend(c.sub,c.ink,0.23), max_desc,
                    );
                    job.wrap.max_rows = if height >= 72. { 2 } else { 1 };
                    let desc = p.layout_job(job);
                    let tip = if included { "Remove from all profiles on next launch" } else { "Restore to all profiles on next launch" };
                    let button = if desc.elided {
                        button.on_hover_text(format!("{}\n{tip}", meta.desc))
                    } else if ui.rect_contains_pointer(track.expand(4.)) {
                        button.on_hover_text(tip)
                    } else { button };
                    let start = r.center().y - (desc.size().y + 22.) * 0.5;
                    p.text(pos2(left, start + 9.), Align2::LEFT_CENTER, meta.name, semibold(15.),
                        if included { c.ink } else { blend(c.ink, c.sub, 0.44) });
                    p.galley(pos2(left, start + 22.), desc, c.sub);
                    paint_switch_on(ui, p, track, &button, included, false);
                }
            }
        });
        if let Some((id, remove)) = change {
            browser.change(&[id], remove);
        }
    }
}

#[cfg(test)]
#[path = "browse_tests.rs"]
mod tests;
