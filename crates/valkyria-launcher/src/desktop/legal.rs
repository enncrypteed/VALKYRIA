//! Offline, revisioned agreements. Nothing here contacts a remote service.
use super::*;

pub(super) const REVISION: &str = "2026-12-30.1";
#[path = "language_search.rs"]
mod language_search;
#[path = "languages.rs"]
mod languages;
use languages::PACKS;

fn section_titles(text: &str) -> Vec<&str> {
    let mut start = false;
    text.lines()
        .skip(2)
        .filter(|line| {
            let blank = line.trim().is_empty();
            let take = start && !blank;
            start = blank;
            take
        })
        .collect()
}

fn language_index(tag: &str) -> Option<usize> {
    let code = tag.split(['-', '_', '.']).next()?;
    PACKS.iter().position(|p| p.code.eq_ignore_ascii_case(code))
}

fn saved_language(cfg: &LauncherConfig) -> usize {
    language_index(&cfg.agreement_language).unwrap_or_else(|| {
        if cfg.agreement_russian {
            1
        } else if cfg.agreement_accepted_at != 0 {
            0
        } else {
            language_index(&display_language()).unwrap_or(0)
        }
    })
}

// Decorative greetings only. Never change the document language on a timer.
pub(super) const GREETINGS: &[&str] = &[
    "Hello",
    "Aloha",
    "Привет",
    "Hola",
    "Bonjour",
    "Szia",
    "Ciao",
    "Olá",
    "Γεια σου",
    "Hallo",
    "Cześć",
    "Hej",
    "Привіт",
    "Merhaba",
    "Bună",
    "Xin chào",
    "Ahoj",
    "Moi",
    "Здравей",
    "Hæ",
    "Sveiki",
    "Tere",
    "Salam",
    "Kia ora",
    "Jambo",
    "Halo",
    "Chào",
    "Bok",
    "Здраво",
    "Kaixo",
];
#[path = "lettering.rs"]
mod lettering;
const PERIOD: f32 = 3.0;
const WRITE: f32 = 1.54;
const CHANGE: f32 = 0.36;

fn first_greeting(tag: &str) -> usize {
    let lang = tag
        .split(['-', '_', '.'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let word = match lang.as_str() {
        "haw" => "Aloha",
        "ru" => "Привет",
        "es" => "Hola",
        "fr" => "Bonjour",
        "hu" => "Szia",
        "it" => "Ciao",
        "pt" => "Olá",
        "el" => "Γεια σου",
        "de" | "nl" | "nb" | "nn" | "no" => "Hallo",
        "pl" => "Cześć",
        "sv" | "da" => "Hej",
        "uk" => "Привіт",
        "tr" => "Merhaba",
        "ro" => "Bună",
        "vi" => "Xin chào",
        "cs" | "sk" => "Ahoj",
        "fi" => "Moi",
        "bg" => "Здравей",
        "is" => "Hæ",
        "lt" | "lv" => "Sveiki",
        "et" => "Tere",
        "az" => "Salam",
        "mi" => "Kia ora",
        "sw" => "Jambo",
        "id" => "Halo",
        "hr" => "Bok",
        "sr" | "mk" => "Здраво",
        "eu" => "Kaixo",
        _ => "Hello",
    };
    GREETINGS.iter().position(|g| *g == word).unwrap_or(0)
}

#[cfg(windows)]
fn display_language() -> String {
    use windows_sys::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    let mut name = [0u16; 85];
    // SAFETY: default sort uses the LANGID in the low word. The writable
    // buffer length is supplied in UTF-16 units, including the terminator.
    let len = unsafe {
        LCIDToLocaleName(
            GetUserDefaultUILanguage() as u32,
            name.as_mut_ptr(),
            name.len() as i32,
            0,
        )
    };
    String::from_utf16_lossy(&name[..(len as usize).saturating_sub(1)])
}

#[cfg(not(windows))]
fn display_language() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|v| !v.is_empty())
        .unwrap_or_default()
}

fn greeting(elapsed: f32, first: usize) -> (usize, f32) {
    let index = (first + (elapsed / PERIOD).floor() as usize) % GREETINGS.len();
    let t = ((elapsed % PERIOD - (PERIOD - CHANGE)) / CHANGE).clamp(0., 1.);
    (index, t * t * (3. - 2. * t))
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Step {
    #[default]
    Hello,
    Language,
    Documents,
}

#[derive(Default)]
pub(super) struct Review {
    pub open: bool,
    replaying: bool,
    step: Step,
    started: Option<f64>,
    pub outgoing_hello: Option<f32>,
    first_word: Option<usize>,
    initialized: bool,
    demo: bool,
    pub demo_time: Option<f32>,
    language: usize,
    query: String,
    reveal: bool,
    zoom: i8,
    jump: Option<usize>,
    current_section: usize,
    from_documents: bool,
    read_only_preview: bool,
    tab: usize,
    checked: bool,
    failed: bool,
    sharing: Option<(bool, bool)>,
}

impl Review {
    pub fn replay(&mut self, cfg: &LauncherConfig) {
        *self = Self {
            open: true,
            replaying: true,
            language: saved_language(cfg),
            ..Default::default()
        };
    }

    pub fn pen_preview(&mut self, frame: usize, recording: bool) {
        self.preview(0);
        let seconds = frame as f32 / 30.;
        self.first_word = Some(if recording {
            // The six-second sample pairs English and Russian; compensate
            // for the advance performed by greeting() on the second loop.
            let step = (seconds / PERIOD) as usize;
            let locale = if step == 0 { "en" } else { "ru" };
            (first_greeting(locale) + GREETINGS.len() - step % GREETINGS.len()) % GREETINGS.len()
        } else {
            frame % GREETINGS.len()
        });
        self.demo_time = Some(if recording { seconds } else { 2. });
    }

    pub fn preview(&mut self, frame: usize) {
        self.demo = true;
        self.query = if frame == 17 {
            "port".into()
        } else {
            String::new()
        };
        self.step = match frame {
            0 => Step::Hello,
            1 | 2 | 7 | 17 | 18 => Step::Language,
            _ => Step::Documents,
        };
        self.language = match frame {
            2 | 4 | 6 | 19 | 20 => 1,
            7 | 8 => 2,
            9..=14 => frame - 6,
            _ => 0,
        };
        self.tab = match frame {
            4 | 9 | 13 => 2,
            5 | 6 | 11 | 14 | 16 => 1,
            _ => 0,
        };
        self.read_only_preview = frame >= 15;
        self.zoom = if frame == 16 { 2 } else { 0 };
    }

    fn advance(&mut self, step: Step) {
        self.query.clear();
        self.reveal = true;
        self.step = step;
        self.started = None;
        self.checked = false;
    }

    fn language_progress(&mut self, ctx: &Context, animate: bool) -> f32 {
        if !animate && self.demo_time.is_none() {
            return 1.;
        }
        let now = ctx.input(|i| i.time);
        let elapsed = self
            .demo_time
            .unwrap_or_else(|| (now - *self.started.get_or_insert(now)) as f32);
        let t = (elapsed / 0.46).clamp(0., 1.);
        if t < 1. {
            ctx.request_repaint();
        }
        t * t * (3. - 2. * t)
    }

    fn intro(&mut self, ui: &mut Ui, scene: &landscape::Brand, animate: bool) {
        let now = ui.input(|i| i.time);
        let elapsed = self
            .demo_time
            .unwrap_or_else(|| (now - *self.started.get_or_insert(now)) as f32);
        if self.step == Step::Language {
            let fade = (1. - self.language_progress(ui.ctx(), animate) * 2.5).max(0.);
            if let Some(previous) = self.outgoing_hello.filter(|_| fade > 0.) {
                self.draw_hello(ui, scene, animate, previous, fade, true);
            } else {
                self.outgoing_hello = None;
            }
            self.language_page(ui, scene, animate);
            return;
        }
        self.draw_hello(ui, scene, animate, elapsed, 1., false);
    }

    fn draw_hello(
        &mut self,
        ui: &mut Ui,
        scene: &landscape::Brand,
        animate: bool,
        elapsed: f32,
        opacity: f32,
        leaving: bool,
    ) {
        let pal = palette(ui);
        let t = if (animate && !self.demo) || self.demo_time.is_some() {
            (elapsed / 0.9).clamp(0., 1.)
        } else {
            1.
        };
        if t < 1. {
            ui.ctx().request_repaint();
        }
        let c = ui.max_rect().center();
        let mut p = ui.painter().clone();
        p.set_opacity(opacity);
        let l = &PACKS[self.language];
        scene.mark(&p, c + vec2(0., -151. + 10. * (1. - t)), 214.);
        let cycling = animate || self.demo_time.is_some();
        let seconds = if cycling { elapsed } else { 0. };
        let first = *self
            .first_word
            .get_or_insert_with(|| first_greeting(&display_language()));
        let (index, fade) = greeting(seconds, first);
        let phase = seconds % PERIOD;
        if cycling && !self.demo {
            if phase < WRITE || phase >= PERIOD - CHANGE {
                ui.ctx().request_repaint();
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f32(PERIOD - CHANGE - phase));
            }
        }
        let mut pen=p.clone();
        let progress=if cycling { (phase / WRITE).min(1.) } else {1.};
        let intro=(progress*8.).min(1.);
        let blend_in=intro*intro*(3.-2.*intro);
        pen.multiply_opacity((1.-fade)*blend_in);
        lettering::draw(&pen,c+vec2(0.,-50.-6.*fade+4.*(1.-blend_in)),index,progress,pal.ink);
        let mut actions = ui.new_child(UiBuilder::new().id_salt("intro").max_rect(ui.max_rect()));
        actions.set_opacity(opacity * ((t - 0.18) / 0.58).clamp(0., 1.));
        if leaving {
            actions.disable();
        }
        let p = actions.painter().clone();
        p.text(
            c + vec2(0., 30.),
            Align2::CENTER_CENTER,
            l.hello,
            medium(17.),
            pal.ink,
        );
        let r = Rect::from_center_size(c + vec2(0., 97. + 10. * (1. - t)), vec2(238., 50.));
        let label = l.start;
        let next = hit(&actions, r, label);
        let (r,hover) = buttons::primary(&actions,r,&next);
        next.widget_info(|| WidgetInfo::labeled(WidgetType::Button,true,label));
        let text=p.layout_no_wrap(label.into(),semibold(16.),pal.on_primary);
        let width=text.size().x;
        p.galley(r.center()-vec2(width*0.5+14.,text.size().y*0.5),text,pal.on_primary);
        glyph(&p,"Forward",r.center()+vec2(width*0.5+6.+3.*hover,0.),17.,pal.on_primary);
        if leaving {
            return;
        }
        if next.clicked() {
            self.outgoing_hello = Some(elapsed);
            self.from_documents = false;
            self.advance(Step::Language);
        }
        if self.replaying {
            let close = Rect::from_center_size(c + vec2(0., 146.), vec2(150., 34.));
            let b = hit(&actions, close, "onboarding-close");
            p.text(
                close.center(),
                Align2::CENTER_CENTER,
                l.close,
                medium(14.),
                if b.hovered() || b.has_focus() {
                    pal.accent
                } else {
                    pal.ink
                },
            );
            if b.clicked() {
                self.open = false;
                self.replaying = false;
            }
        }
    }

    pub fn required(cfg: &LauncherConfig) -> bool {
        cfg.agreement_revision != REVISION || cfg.agreement_accepted_at == 0
    }

    // Reading another translation never acknowledges or revises an agreement.
    fn save_language(&self, session: &mut Session) -> bool {
        if saved_language(&session.cfg) == self.language {
            return true;
        }
        let previous = session.cfg.clone();
        session.cfg.agreement_language = PACKS[self.language].code.into();
        session.cfg.agreement_russian = self.language == 1;
        if session.save().is_err() {
            session.cfg = previous;
            return false;
        }
        true
    }

    fn accept(&mut self, session: &mut Session) -> bool {
        if !self.checked {
            return false;
        }
        let old = session.cfg.clone();
        if let Some((counts, online)) = self.sharing {
            session.cfg.share_launch_counts = counts;
            session.cfg.share_online = online;
        }
        session.cfg.agreement_language = PACKS[self.language].code.into();
        session.cfg.agreement_russian = self.language == 1;
        session.cfg.agreement_revision = REVISION.into();
        session.cfg.agreement_accepted_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if session.save().is_err() {
            session.cfg = old;
            self.failed = true;
            return false;
        }
        self.open = false;
        self.initialized = false;
        self.sharing = None;
        self.checked = false;
        self.failed = false;
        true
    }

    pub fn draw(&mut self, ctx: &Context, session: &mut Session, scene: &landscape::Brand) -> bool {
        let required = Self::required(&session.cfg) && !self.read_only_preview;
        let mut accepted = false;
        if !required && !self.replaying && !self.demo && !self.initialized {
            self.initialized = true;
            self.advance(Step::Documents);
            self.language = saved_language(&session.cfg);
        }
        if required && !self.initialized && !self.demo {
            self.initialized = true;
            self.language = saved_language(&session.cfg);
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.step == Step::Language && !self.query.is_empty() {
                self.query.clear();
                self.reveal = true;
            } else if required {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else {
                self.open = false;
                self.initialized = false;
                self.replaying = false;
            }
        }
        CentralPanel::default()
            .frame(Frame::none())
            .show(ctx, |ui| {
                let pal = palette(ui);
                let area = ui.max_rect();
                let p = ui.painter().clone();
                let running = session.cfg.animate_background && !self.demo;
                let seconds = if running { ctx.input(|i| i.time) } else { 0. };
                if self.step == Step::Language {
                    let t = self.language_progress(ctx, running);
                    landscape::language_backdrop(&p, area, pal, seconds, running, t);
                } else if self.step == Step::Documents {
                    landscape::reader_backdrop(&p, area, pal, seconds, running);
                } else {
                    landscape::backdrop(&p, area, pal, seconds, running, Page::Welcome);
                    p.rect_filled(area, 0., pal.bg.gamma_multiply(0.16));
                }
                window::resize(ctx, area);
                let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
                let buttons = area.right() - 138.;
                window::caption_drag(ui, box_at(6., 6., buttons - 12., 50.), "legal-drag", max);
                window::window_controls(ui, max);
                if self.step != Step::Documents {
                    self.intro(ui, scene, running);
                    return;
                }
                if required || self.replaying {
                    p.rect_filled(box_at(0., 0., area.width(), 3.), 0., pal.line);
                    p.rect_filled(box_at(0., 0., area.width() * 0.75, 3.), 0., pal.accent);
                }
                scene.mark(&p, pos2(99., 31.), 136.);
                let l = &PACKS[self.language];
                let small = area.width() < 990. || area.height() < 640.;
                let rail = if small {
                    190.
                } else {
                    (area.width() * 0.26).clamp(240., 330.)
                };
                let card = area.shrink2(vec2(if small { 14. } else { 30. }, 0.));
                let x = card.left();
                let y = if small { 56. } else { 72. };
                let pad = if small { 20. } else { 38. };
                let left = x + rail + pad;
                let right = (card.right() - pad).min(left + 840.);
                let footer = card.bottom()
                    - if required {
                        if self.failed { 174. } else { 150. }
                    } else {
                        67.
                    };
                let line = pal.ink.gamma_multiply(0.16);
                let mut pal = pal;
                pal.sub = blend(pal.ink, pal.sub, 0.62);
                pal.accent = if pal.light { Color32::from_rgb(73,40,153) } else { Color32::from_rgb(211,196,255) };
                let gutter = (x + rail + left - pad * 0.4) * 0.5;
                p.vline(gutter, y + 10. ..=card.bottom() - 18., Stroke::new(1_f32, line));
                p.text(
                    pos2(x + 21., y + 34.),
                    Align2::LEFT_CENTER,
                    l.docs,
                    semibold(if small { 18. } else { 24. }),
                    pal.ink,
                );
                for (i, title) in [l.short_terms, "EULA", l.short_privacy]
                    .into_iter()
                    .enumerate()
                {
                    let r = box_at(x + 11., y + 67. + i as f32 * 49., rail - 22., 43.);
                    let b = hit(ui, r, title);
                    let active = self.tab == i;
                    b.widget_info(|| {
                        WidgetInfo::selected(WidgetType::SelectableLabel, true, active, title)
                    });
                    let h = transition(ctx, b.id, b.hovered() || b.has_focus(), 0.14);
                    let selected = transition(ctx, b.id.with("doc-active"), active, 0.16);
                    let tint = if pal.light { pal.primary } else { Color32::from_rgb(159, 127, 255) };
                    p.rect_filled(r, 10., tint.gamma_multiply(0.27 * selected + 0.11 * h));
                    p.rect_stroke(r, 10., Stroke::new(1_f32, pal.accent.gamma_multiply(selected * 0.42)));

                    if b.has_focus() {
                        p.rect_stroke(r, 11., Stroke::new(1_f32, pal.accent));
                    }
                    let ink = if active {
                        if pal.light {pal.accent} else {pal.ink}
                    } else {
                        blend(pal.ink, pal.accent, h)
                    };
                    let at = r.left_center() + vec2(22., 0.);
                    let stroke = Stroke::new(1.45_f32, ink);
                    match i {
                        0 => {
                            p.rect_stroke(Rect::from_center_size(at, vec2(13., 16.)), 2.5, stroke);
                            for dy in [-3.5, 0., 3.5] {
                                p.hline(
                                    at.x - 3.5..=at.x + if dy > 0. { 0.5 } else { 3.5 },
                                    at.y + dy,
                                    stroke,
                                );
                            }
                        }
                        1 => {
                            let pts = [
                                (0., -8.),
                                (7., -5.),
                                (6., 3.),
                                (4., 6.),
                                (0., 8.),
                                (-4., 6.),
                                (-6., 3.),
                                (-7., -5.),
                            ];
                            p.add(Shape::closed_line(
                                pts.map(|(dx, dy)| at + vec2(dx, dy)).to_vec(),
                                stroke,
                            ));
                            p.add(Shape::line(
                                vec![at + vec2(-3., 0.), at + vec2(-1., 2.), at + vec2(3., -2.)],
                                stroke,
                            ));
                        }
                        _ => glyph(&p, "Lock", at, 18., ink),
                    }
                    p.text(
                        r.left_center() + vec2(41., 0.),
                        Align2::LEFT_CENTER,
                        title,
                        semibold(if small { 13.5 } else { 14.5 }),
                        ink,
                    );
                    if b.clicked() {
                        self.tab = i;
                        self.jump = Some(0);
                        self.current_section = 0;
                    }
                }
                // Reuse the localized section headings as the table of contents.
                let nav = box_at(x + 15., y + 230., rail - 30., card.bottom() - y - 330.);
                let doc = l.documents[self.tab];
                let sections = section_titles(doc);
                let mut links = ui.new_child(
                    UiBuilder::new()
                        .id_salt("outline")
                        .max_rect(nav)
                        .layout(Layout::top_down(Align::Min)),
                );
                links.set_clip_rect(nav);
                p.hline(
                    nav.x_range(),
                    nav.top() - 10.,
                    Stroke::new(1_f32, pal.ink.gamma_multiply(0.16)),
                );
                ScrollArea::vertical()
                    .id_salt(("outline", l.code, self.tab))
                    .auto_shrink([false, false])
                    .show(&mut links, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.;
                        for (n, title) in sections.iter().enumerate() {
                            let active = n == self.current_section;
                            let ink = if active {
                                pal.ink
                            } else {
                                blend(pal.ink, pal.sub, 0.42)
                            };
                            let font = if active { semibold(13.5) } else { medium(13.5) };
                            let text =
                                ui.painter()
                                    .layout((*title).into(), font, ink, nav.width() - 44.);
                            let (r, b) = ui.allocate_exact_size(
                                vec2(nav.width() - 10., text.size().y + 13.),
                                Sense::click(),
                            );
                            let b = b.on_hover_cursor(CursorIcon::PointingHand);
                            let paint = ui.painter();
                            if b.hovered() || b.has_focus() {
                                paint.rect_filled(r, 7., pal.ink.gamma_multiply(0.09));
                            }
                            paint.text(
                                r.left_center() + vec2(4., 0.),
                                Align2::LEFT_CENTER,
                                format!("{:02}", n + 1),
                                medium(12.),
                                if active { pal.accent } else { ink },
                            );
                            paint.galley(
                                r.left_center() + vec2(29., -text.size().y * 0.5),
                                text,
                                ink,
                            );
                            if b.clicked() {
                                self.jump = Some(n);
                            }
                        }
                    });
                let lang = box_at(x + 13., card.bottom() - 57., rail - 26., 40.);
                let choose = hit(ui, lang, "reader-language");
                let hot = choose.hovered() || choose.has_focus();
                p.text(
                    pos2(lang.left() + 5., lang.top() - 16.),
                    Align2::LEFT_CENTER,
                    l.language,
                    medium(12.5),
                    pal.sub,
                );
                p.rect_filled(
                    lang,
                    10.,
                    pal.ink.gamma_multiply(if hot { 0.10 } else { 0.05 }),
                );
                p.rect_stroke(
                    lang,
                    10.,
                    Stroke::new(1_f32, if hot { pal.accent } else { line }),
                );
                p.text(
                    lang.left_center() + vec2(12., 0.),
                    Align2::LEFT_CENTER,
                    l.name,
                    medium(14.),
                    pal.ink,
                );
                glyph(
                    &p,
                    "Next",
                    lang.right_center() - vec2(17., 0.),
                    14.,
                    pal.sub,
                );
                if choose.clicked() {
                    self.from_documents = true;
                    self.advance(Step::Language);
                }
                let title = [l.terms, l.license, l.privacy][self.tab];

                let mut lines = doc.lines();
                let original = lines.next().unwrap_or_default();
                let date = lines.next().unwrap_or_default();
                let cap = if small { 25. } else { 34. };
                let width = p
                    .layout_no_wrap(title.into(), semibold(cap), pal.ink)
                    .size()
                    .x;
                let size = cap * ((right - left - 116.) / width.max(1.)).min(1.);
                p.text(
                    pos2(left, y + 34.),
                    Align2::LEFT_CENTER,
                    title,
                    semibold(size),
                    pal.ink,
                );
                p.text(
                    pos2(left, y + 64.),
                    Align2::LEFT_CENTER,
                    format!("VALKYRIA   ·   {date}"),
                    medium(13.),
                    pal.sub,
                );
                let scale = box_at(right - 100., y + 21., 100., 36.);
                p.rect_filled(scale, 10., pal.ink.gamma_multiply(0.07));
                p.rect_stroke(scale,10.,Stroke::new(1_f32,line));
                for (i, k) in [-1, 0, 1].into_iter().enumerate() {
                    let r = box_at(scale.left() + i as f32 * 33., scale.top(), 33., 36.);
                    let txt = ["−", "Aa", "+"][i];
                    let b = hit(ui, r, txt).on_hover_text(l.size);
                    let hot = b.hovered() || b.has_focus();
                    if hot {
                        p.rect_filled(r, 9., pal.ink.gamma_multiply(0.09));
                    }
                    p.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        txt,
                        medium(if k == 0 { 14. } else { 18. }),
                        if hot { pal.accent } else { pal.ink },
                    );
                    if b.clicked() {
                        self.zoom = if k == 0 {
                            0
                        } else {
                            (self.zoom + k).clamp(-1, 3)
                        };
                    }
                }
                p.hline(left..=right, y + 84., Stroke::new(1_f32, line));
                let pane = Rect::from_min_max(pos2(left, y + 96.), pos2(right + 10., footer - 11.));
                let mut body = ui.new_child(
                    UiBuilder::new()
                        .max_rect(pane)
                        .layout(Layout::top_down(Align::Min)),
                );
                let px = if small { 14.5 } else { 16. } + self.zoom as f32 * 1.5;
                let mut current = 0;
                let mut number: usize = 0;
                let jump = self.jump.take();
                let result = ScrollArea::vertical()
                    .id_salt(("legal-body", self.tab, l.code))
                    .auto_shrink([false, false])
                    .show(&mut body, |ui| {
                        ui.set_clip_rect(ui.clip_rect().intersect(pane));
                        ui.set_width(ui.available_width() - 18.);
                        ui.spacing_mut().item_spacing.y = if small { 7. } else { 10. };
                        let mut heading = false;
                        if self.tab == 1 {
                            ui.label(RichText::new(original).font(medium(13.)).color(pal.accent));
                        }
                        for line in lines {
                            if line.trim().is_empty() {
                                heading = true;
                                ui.add_space(if small || number == 0 {9.} else {15.});
                                continue;
                            }
                            let text = if heading {
                                RichText::new(line).font(semibold(px + 2.)).color(pal.ink)
                            } else {
                                RichText::new(line)
                                    .font(medium(px))
                                    .color(blend(pal.ink, pal.sub, 0.42))
                            };
                            let label = ui.add(Label::new(text).wrap().selectable(true));
                            if heading {
                                if label.rect.top() <= pane.top() + 42. {
                                    current = number;
                                }
                                if jump == Some(number) {
                                    ui.scroll_to_rect(label.rect.expand(9.), Some(Align::Min));
                                }
                                number += 1;
                            }
                            heading = false;
                        }
                        ui.add_space(12.);
                    });
                let extent = result.content_size.y - result.inner_rect.height();
                let visible = if extent > 1. && result.state.offset.y >= extent - 1. {
                    number.saturating_sub(1)
                } else {
                    current
                };
                if self.current_section != visible {
                    self.current_section = visible;
                    ctx.request_repaint();
                }
                if extent > 1. {
                    let amount = (result.state.offset.y / extent).clamp(0., 1.);
                    p.hline(
                        left..=left + (right - left) * amount,
                        y + 84.,
                        Stroke::new(2_f32, pal.accent),
                    );
                }
                p.hline(left..=right, footer, Stroke::new(1_f32, line));
                let bottom = card.bottom() - 14.;
                if required {
                    let (counts, online) = self
                        .sharing
                        .get_or_insert((session.cfg.share_launch_counts, session.cfg.share_online));
                    let half = (right - left - 16.) * 0.5;
                    p.text(
                        pos2(left, footer + 16.),
                        Align2::LEFT_CENTER,
                        l.optional,
                        medium(if small { 12. } else { 13. }),
                        pal.sub,
                    );
                    for (i, (label, hint, value)) in [
                        (l.launch, l.launch_hint, counts),
                        (l.online, l.online_hint, online),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let tile = box_at(left + i as f32 * (half + 16.), footer + 25., half, 48.);
                        p.text(
                            tile.left_top() + vec2(0., 13.),
                            Align2::LEFT_CENTER,
                            label,
                            semibold(13.5),
                            pal.ink,
                        );
                        p.text(
                            tile.left_top() + vec2(0., 33.),
                            Align2::LEFT_CENTER,
                            hint,
                            medium(if small { 11.5 } else { 12. }),
                            pal.sub,
                        );
                        let mut toggle = ui.new_child(
                            UiBuilder::new()
                                .id_salt(("optional", i))
                                .max_rect(tile)
                                .layout(Layout::right_to_left(Align::Center)),
                        );
                        switch(&mut toggle, value);
                    }
                    p.hline(left..=right, footer + 81., Stroke::new(1_f32, line));
                    if self.failed {
                        p.text(
                            pos2(left, footer + 96.),
                            Align2::LEFT_CENTER,
                            l.error,
                            medium(12.),
                            pal.red,
                        );
                    }
                }
                let mut bar = ui.new_child(
                    UiBuilder::new()
                        .max_rect(box_at(left, bottom - 40., right - left, 40.))
                        .layout(Layout::right_to_left(Align::Center)),
                );
                if required {
                    let next = bar
                        .add_enabled_ui(self.checked, |ui| {
                            if !self.checked {
                                ui.set_opacity(0.68);
                            }
                            button(ui, l.next, true)
                        })
                        .inner;
                    if next && !self.demo {
                        accepted = self.accept(session);
                    }
                    if button(&mut bar, l.decline, false) {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    let label_width = (bar.available_width() - 10.).max(1.);
                    let mut row = ui.new_child(
                        UiBuilder::new()
                            .max_rect(box_at(left, bottom - 45., label_width, 50.))
                            .layout(Layout::left_to_right(Align::Center)),
                    );
                    row.spacing_mut().icon_width = 18.;
                    row.spacing_mut().icon_spacing = 8.;
                    let widgets = &mut row.visuals_mut().widgets;
                    widgets.inactive.rounding = Rounding::same(5.);
                    widgets.hovered.rounding = Rounding::same(5.);
                    widgets.active.rounding = Rounding::same(5.);
                    widgets.inactive.bg_stroke = Stroke::new(1.3_f32, pal.sub);
                    row.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    row.add(Checkbox::new(
                        &mut self.checked,
                        RichText::new(l.agree)
                            .font(medium(if small { 12.5 } else { 13.5 }))
                            .color(pal.ink),
                    ));
                } else {
                    p.text(
                        pos2(left, bottom - 20.),
                        Align2::LEFT_CENTER,
                        if self.failed {
                            l.error.into()
                        } else {
                            format!("v{REVISION}")
                        },
                        medium(12.),
                        if self.failed { pal.red } else { pal.sub },
                    );
                    if button(&mut bar, l.done, true) && !self.demo {
                        if !self.save_language(session) {
                            self.failed = true;
                            return;
                        }
                        self.failed = false;
                        self.open = false;
                        self.initialized = false;
                        self.from_documents = false;
                        self.replaying = false;
                    }
                }
            });
        accepted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_selects_only_the_start_of_the_loop() {
        for (locale, expected) in [
            ("ru-RU", "Привет"),
            ("es-MX", "Hola"),
            ("PT_br", "Olá"),
            ("hu-HU", "Szia"),
            ("uk-UA", "Привіт"),
            ("haw-US", "Aloha"),
            ("eu-ES", "Kaixo"),
            ("", "Hello"),
            ("unknown", "Hello"),
        ] {
            let first = first_greeting(locale);
            assert_eq!(GREETINGS[greeting(0., first).0], expected);
            assert_eq!(
                greeting(PERIOD + 0.01, first).0,
                (first + 1) % GREETINGS.len()
            );
            assert_eq!(
                greeting(PERIOD * GREETINGS.len() as f32 + 0.01, first).0,
                first
            );
        }
    }

    #[test]
    fn multilingual_greetings_fit_and_wrap() {
        assert_eq!(GREETINGS[greeting(0., first_greeting("ru-RU")).0], "Привет");
        assert_eq!(greeting(PERIOD * GREETINGS.len() as f32 + 0.01, 0), (0, 0.));
        let ctx = Context::default();
        fonts(&ctx);
        let _ = ctx.run(RawInput::default(), |ctx| {
            ctx.fonts(|f| {
                let face = semibold(74.);
                for (i, word) in GREETINGS.iter().enumerate() {
                    assert_eq!(greeting(i as f32 * PERIOD + 0.1, 0), (i, 0.));
                    assert!(word.chars().all(|c| f.has_glyph(&face, c)), "{word}");
                    assert!(
                        f.layout_no_wrap(word.to_string(), face.clone(), Color32::WHITE)
                            .size()
                            .x
                            < 700.
                    );
                }
            })
        });
    }

    #[test]
    fn setup_clicks_choose_language_without_accepting() {
        let path = std::env::temp_dir().join(format!("valk-setup-clicks-{}", std::process::id()));
        let mut session = Session::new(path.clone(), true);
        session.cfg.animate_background = false;
        session.can_save = true;
        let mut review = Review::default();
        let ctx = Context::default();
        fonts(&ctx);
        Theme::Black.install(&ctx);
        let mut click = |review: &mut Review, x: f32, y: f32| {
            let pos = pos2(425. + x, 270. + y);
            for pressed in [None, Some(true), Some(false)] {
                let mut events = vec![Event::PointerMoved(pos)];
                if let Some(pressed) = pressed {
                    events.push(Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    });
                }
                let _ = ctx.run(
                    RawInput {
                        screen_rect: Some(box_at(0., 0., 850., 540.)),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        assert!(!review.draw(ctx, &mut session, &landscape::Brand));
                    },
                );
            }
        };
        click(&mut review, 0., 106.);
        assert!(review.step == Step::Language);
        review.query = "zzz".into();
        click(&mut review, 315., 235.);
        assert!(review.step == Step::Language);
        for (i, pack) in PACKS.iter().enumerate() {
            review.query = pack.name.to_string();
            click(&mut review, 0., -41.);
            assert_eq!(review.language, i);
        }
        review.query = "russian".into();
        click(&mut review, 0., -41.);
        assert_eq!(review.language, 1);
        click(&mut review, 165., 235.);
        assert!(review.step == Step::Hello);
        click(&mut review, 0., 106.);
        click(&mut review, 315., 235.);
        assert!(review.step == Step::Documents && review.language == 1 && !review.checked);
        click(&mut review, -325., -28.);
        assert_eq!(review.tab, 2);
        // The first Russian heading wraps to two lines at the compact width.
        click(&mut review, -325., 82.);
        for _ in 0..24 {
            click(&mut review, -410., -215.);
        }
        assert!(review.current_section > 0);
        assert!(!review.checked);
        click(&mut review, 362., -175.);
        assert_eq!(review.zoom, 1);
        click(&mut review, -322., 233.);
        assert!(review.step == Step::Language);
        assert!(Review::required(&session.cfg));
        assert!(!path.join(LAUNCHER_CONFIG_REL).exists());
    }

    #[test]
    fn acceptance_is_explicit_local_and_revisioned() {
        let path = std::env::temp_dir().join(format!("valk-terms-{}", std::process::id()));
        let mut session = Session::new(path.clone(), true);
        session.cfg.vulkan_gpu = "chosen-card".into();
        let mut review = Review::default();
        assert!(Review::required(&session.cfg));
        assert!(!review.accept(&mut session));
        assert!(!path.join(LAUNCHER_CONFIG_REL).exists());
        assert!(session.cfg.share_online && session.cfg.share_launch_counts);
        review.language = 1;
        review.sharing = Some((false, false));
        review.checked = true;
        assert!(!review.accept(&mut session));
        assert!(Review::required(&session.cfg));
        assert!(session.cfg.share_online && session.cfg.share_launch_counts);
        session.can_save = true;
        assert!(review.accept(&mut session));
        let mut loaded = LauncherConfig::load(&path).unwrap();
        assert!(!Review::required(&loaded));
        assert!(loaded.agreement_russian);
        let date = loaded.agreement_accepted_at;
        review.language = 2;
        assert!(review.save_language(&mut session));
        loaded = LauncherConfig::load(&path).unwrap();
        assert_eq!(loaded.agreement_language, "es");
        assert_eq!(loaded.agreement_accepted_at, date);
        assert!(!loaded.agreement_russian && !Review::required(&loaded));
        assert!(!loaded.discord_rpc && !loaded.discord_hypixel);
        assert!(!loaded.share_online && !loaded.share_launch_counts);
        assert_eq!(loaded.vulkan_gpu, "chosen-card");
        loaded.agreement_revision = "old".into();
        assert!(Review::required(&loaded));
        session.cfg = loaded;
        review.checked = true;
        assert!(review.accept(&mut session));
        let updated = LauncherConfig::load(&path).unwrap();
        assert!(!updated.share_launch_counts && !updated.share_online);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn escape_before_acceptance_exits_without_writing_any_settings() {
        let path = std::env::temp_dir().join(format!("valk-escape-{}", std::process::id()));
        let mut session = Session::new(path.clone(), true);
        session.can_save = true;
        let mut review = Review::default();
        let ctx = Context::default();
        fonts(&ctx);
        Theme::Black.install(&ctx);
        let scene = landscape::Brand;
        let event = Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let output = ctx.run(
            RawInput {
                events: vec![event],
                ..Default::default()
            },
            |ctx| {
                assert!(!review.draw(ctx, &mut session, &scene));
            },
        );
        assert!(output.viewport_output.values().any(|vp| {
            vp.commands
                .iter()
                .any(|cmd| matches!(cmd, ViewportCommand::Close))
        }));
        assert!(Review::required(&session.cfg) && !path.join(LAUNCHER_CONFIG_REL).exists());
    }

    #[test]
    fn local_documents_are_available_in_every_language() {
        for (i, pack) in PACKS.iter().enumerate() {
            assert_eq!(language_index(pack.code), Some(i));
            for (translated, source) in pack.documents.iter().zip(PACKS[0].documents) {
                assert_eq!(
                    translated.lines().filter(|l| !l.trim().is_empty()).count(),
                    source.lines().filter(|l| !l.trim().is_empty()).count(),
                    "{}",
                    pack.code
                );
            }
        }
        assert_eq!(language_index("pt-BR"), Some(5));
        assert_eq!(language_index("uk_UA"), Some(8));
        for pack in PACKS {
            for text in pack.documents {
                assert!(section_titles(text).len() >= 8);
                assert!(text.contains("encrypted@valkclient.com"));
                assert!(text.lines().count() > 10);
            }
        }
    }
}
