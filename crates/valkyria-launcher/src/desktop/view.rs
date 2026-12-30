use super::*;
use egui::*;
#[path = "account_menu.rs"]
mod account_menu;
#[path = "community.rs"]
mod community;
#[path = "art.rs"]
mod art;
#[path = "avatar.rs"]
mod avatar3d;
#[path = "wardrobe.rs"]
mod wardrobe;
#[path = "browse.rs"]
mod browse;
#[path = "gpu_picker.rs"]
mod gpu_picker;
#[path = "home.rs"]
mod home;
#[path = "buttons.rs"]
mod buttons;
#[path = "legal.rs"]
mod legal;
#[path = "landscape.rs"]
mod landscape;
mod glass;
mod preview;
mod search;
mod settings;
#[path = "rooftop.rs"]
mod rooftop;
#[path = "statistics.rs"]
mod statistics;
#[path = "theme.rs"]
mod theme;
#[path = "welcome.rs"]
mod welcome;
#[path = "window.rs"]
mod window;
use art::*;
pub(super) use theme::Theme;
use theme::palette;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Welcome,
    SignIn,
    Setup,
    Play,
    Wardrobe,
    Browse,
    Statistics,
    Settings,
    Accounts,
    Logs,
}
impl Page {
    fn name(self) -> &'static str {
        match self {
            Self::Welcome => "Welcome",
            Self::SignIn => "SignIn",
            Self::Setup => "Setup",
            Self::Play => "Play",
            Self::Wardrobe => "Wardrobe",
            Self::Browse => "Browse",
            Self::Statistics => "Statistics",
            Self::Accounts => "Accounts",
            Self::Settings => "Settings",
            Self::Logs => "Logs",
        }
    }
}
struct Confirm(String, String);
struct Desktop {
    browse: browse::Browser,
    review: legal::Review,
    settings_tab: settings::SettingsTab,
    gpu_picker: gpu_picker::Picker,
    settings_query: String,
    session: Session,
    wardrobe: wardrobe::Room,
    discord_icon: TextureHandle,
    preview_26: bool,
    heads: Heads,
    scene: landscape::Brand,
    query: String,
    follow: bool,
    log_level: Option<Level>,
    page: Page,
    settings_from: Page,
    login_from: Page,
    login_preview: Option<&'static str>,
    confirm: Option<Confirm>,
    preview: Option<PathBuf>,
    frame: usize,
    settle: u8,
    phase: f32,
    clock: f32,
    stats: statistics::Chart,
    draft: LauncherConfig,
    #[cfg(windows)]
    ram: settings::RamDraft,
}

pub(super) fn run() -> eframe::Result<()> {
    let preview = if cfg!(debug_assertions) {
        std::env::var_os("VALKYRIA_LAUNCHER_PREVIEW").map(PathBuf::from)
    } else {
        None
    };
    let size = if preview.is_some() && std::env::var_os("VALK_PREVIEW_DESKTOP").is_some() {
        [2560., 1390.]
    } else if preview.is_some() && std::env::var_os("VALK_PREVIEW_WIDE").is_some() {
        [1910., 940.]
    } else if preview.is_some() && std::env::var_os("VALKYRIA_SMALL").is_some() {
        [850., 540.]
    } else {
        [1180., 740.]
    };
    let mark = valkyria_assets::window_icon();
    let viewport = ViewportBuilder::default()
        .with_decorations(false)
        .with_resizable(true)
        .with_inner_size(size)
        .with_min_inner_size([840., 540.])
        .with_icon(IconData {
            width: mark.width,
            height: mark.height,
            rgba: mark.rgba,
        })
        .with_active(preview.is_none())
        .with_taskbar(preview.is_none());
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "VALKYRIA Launcher | Muninn 1.8.9",
        options,
        Box::new(move |cc| {
            #[cfg(windows)]
            window::configure(cc);
            let ctx = &cc.egui_ctx;
            fonts(ctx);
            ctx.all_styles_mut(|s| {
                if preview.is_some() {
                    s.animation_time = 0.01;
                }
                s.spacing.item_spacing = vec2(10., 10.);
                s.spacing.button_padding = vec2(15., 10.);
                s.spacing.combo_height = 260.;
                s.spacing.scroll.floating_width = 3.;
                s.spacing.scroll.bar_width = 9.;
                s.spacing.scroll.dormant_handle_opacity = 0.26;
                s.spacing.scroll.active_handle_opacity = 0.47;
                s.text_styles.insert(TextStyle::Body, medium(14.));
                s.text_styles.insert(TextStyle::Button, font(14.));
            });
            let mut session = Session::new(detect_root_dir(), preview.is_some());
            if preview.is_none() && session.cfg.start_maximized {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
            }
            if let Some(dir) = &preview {
                // Preview fixtures are kept separate from the user's game history.
                session.history = history::History::new(dir, false).0;
            }
            let page = if session.active().is_some() && preview.is_none() {
                Page::Play
            } else {
                Page::Welcome
            };
            session.cfg.theme.install(ctx);
            let dir = if let Some(dir) = &preview {
                dir.join("demo")
            } else {
                session.game_root.join("valk")
            };
            Ok(Box::new(Desktop {
                browse: browse::Browser::new(ctx, dir.clone()),
                gpu_picker: Default::default(),
                review: Default::default(),
                settings_tab: if preview.is_some() && std::env::var_os("VALK_PREVIEW_GPU").is_some() {
                    settings::SettingsTab::Game
                } else {
                    Default::default()
                },
                settings_query: String::new(),
                wardrobe: Default::default(),
                discord_icon: community::discord_icon(ctx),
                preview_26: false,
                heads: Heads::default(),
                #[cfg(windows)]
                ram: settings::RamDraft::load(&dir),
                draft: session.cfg.clone(),
                scene: landscape::Brand,
                session,
                query: String::new(),
                follow: true,
                log_level: None,
                page,
                settings_from: Page::Play,
                login_from: Page::Welcome,
                login_preview: None,
                confirm: None,
                preview,
                frame: 0,
                settle: 0,
                phase: 0.,
                clock: 0.,
                stats: statistics::Chart::default(),
            }))
        }),
    )
}

fn page_width(w: f32) -> (f32, f32) {
    let width = (w - 2. * (w * 0.04).clamp(28., 80.)).min(1160.);
    ((w - width) * 0.5, width)
}

// Pointer-only extensions of an existing keyboard target must not add another Tab stop.
fn pointer_click() -> Sense {
    Sense { focusable: false, ..Sense::click() }
}

fn hit(ui: &Ui, r: Rect, id: &str) -> Response {
    ui.interact(r, ui.id().with(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
}
fn transition(ctx: &Context, id: Id, on: bool, duration: f32) -> f32 {
    if ctx.data(|d| d.get_temp::<bool>(Id::new("reduce-motion")).unwrap_or(false)) {
        on as u8 as f32
    } else {
        ctx.animate_bool_with_time(id, on, duration)
    }
}

fn action(ui: &mut Ui, label: &str, primary: bool, icon: Option<&str>) -> bool {
    let pal = palette(ui);
    let danger = matches!(label, "Remove" | "Sign out");
    let glass_button = !primary && !danger && icon.is_some();
    let extra = if icon.is_some() { 23. } else { 0. };
    let compact = ui.ctx().screen_rect().width() < 990.;
    let font = semibold(if compact { 12.7 } else { 13.6 });
    let width = ui
        .painter()
        .layout_no_wrap(label.into(), font.clone(), pal.ink)
        .size()
        .x
        + extra
        + if compact { 24. } else { 32. };
    let (r, response) =
        ui.allocate_exact_size(vec2(width, if compact { 36. } else { 40. }), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let t = transition(ui.ctx(),response.id,response.hovered() || response.has_focus(),0.14);
    let p = ui.painter();
    let r = r.translate(vec2(
        0.,
        if response.is_pointer_button_down_on() {
            1.
        } else {
            -t
        },
    ));
    let fill = if primary {
        blend(pal.primary, pal.on_primary, t * 0.09)
    } else if danger {
        blend(rgba(230, 74, 108, 22), rgba(230, 74, 108, 53), t)
    } else {
        blend(if glass_button {buttons::surface(pal)} else {pal.surface}, pal.hover, t*0.68)
    };
    let ink = if danger {
        pal.red
    } else if primary {
        pal.on_primary
    } else {
        pal.ink
    };
    if primary && t > 0.01 {
        let mut glow = epaint::RectShape::filled(r.shrink(2.), buttons::CONTROL_RADIUS, pal.purple.gamma_multiply(0.25*t));
        glow.blur_width = 16.;
        p.add(glow);
    }
    let radius = buttons::CONTROL_RADIUS;
    p.rect_filled(r, radius, fill);
    if glass_button {
        pointer_glow(p,r,radius,&response,pal.accent,t*0.16);
    }
    p.rect_stroke(
        r,
        radius,
        Stroke::new(
            1_f32,
            if response.has_focus() {
                pal.accent
            } else {
                blend(if glass_button {buttons::edge(pal)} else if pal.light {pal.line} else {glass(if primary {36}else{16})},pal.accent,t*0.44)
            },
        ),
    );
    let left = r.left() + if compact { 12. } else { 16. };
    if let Some(icon) = icon {
        glyph(
            p,
            icon,
            pos2(left + 8., r.center().y),
            16.,
            if primary { ink } else { pal.accent },
        );
    }
    p.text(
        pos2(left + extra, r.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        ink,
    );
    response.clicked()
}
fn button(ui: &mut Ui, label: &str, primary: bool) -> bool {
    action(ui, label, primary, None)
}
fn switch(ui: &mut Ui, value: &mut bool) {
    let (r, response) = ui.allocate_exact_size(vec2(42., 23.), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        *value = !*value;
    }
    paint_switch(ui, r, &response, *value, true);
}

fn paint_switch(ui: &Ui, r: Rect, response: &Response, on: bool, show_focus: bool) {
    paint_switch_on(ui,ui.painter(),r,response,on,show_focus)
}
fn paint_switch_on(ui: &Ui, p:&Painter, r: Rect, response: &Response, on: bool, show_focus: bool) {
    let pal = palette(ui);
    let t = transition(ui.ctx(), response.id, on, 0.16);
    let hover = transition(ui.ctx(), response.id.with("hover"), response.hovered() || response.has_focus(), 0.12);
    let down = transition(ui.ctx(), response.id.with("knob-down"), response.is_pointer_button_down_on(), 0.09);
    let radius = r.height() * 0.5;
    let off = Color32::from_gray(if pal.light { 120 } else { 92 });
    if hover > 0.005 {
        p.rect_filled(r.expand(4.), radius + 4., pal.accent.gamma_multiply(0.15 * hover));
    }
    let track = blend(off, pal.primary, t);
    p.rect(r, radius, track, Stroke::new(1_f32, pal.ink.gamma_multiply(0.12 + 0.12 * hover)));
    let thumb = radius - 3. + hover * 0.5;
    let stretch = 4. * t * (1. - t) * 5. + down * 3.;
    let x = radius + (r.width() - r.height()) * t + stretch * (0.5 - t);
    let center = r.left_center() + vec2(x, 0.);
    let knob = if pal.neutral && !pal.light {
        blend(Color32::WHITE, pal.bg, t)
    } else { Color32::WHITE };
    let shape = Rect::from_center_size(center, vec2(thumb * 2. + stretch, thumb * 2.));
    p.rect_filled(shape.translate(vec2(0., 1.)), thumb, Color32::from_black_alpha(54));
    p.rect_filled(shape, thumb, knob);
    // A mod card already has its own focus ring around the full row.
    if response.has_focus() && show_focus {
        p.rect_stroke(r.expand(3.), radius + 3., Stroke::new(1.5_f32, pal.accent));
    }
}

// Clip the radial falloff so it cannot spill into adjacent controls.
fn pointer_glow(p: &Painter, r: Rect, corner: f32, response: &Response, color: Color32, alpha: f32) {
    let ctx = p.ctx();
    let id = response.id.with("pointer-light");
    if alpha < 0.001 {
        ctx.data_mut(|d| d.remove::<Pos2>(id));
        return;
    }
    if ctx.data(|d| d.get_temp::<bool>(Id::new("reduce-motion")).unwrap_or(false)) { return; }
    let dt = ctx.input(|i| i.stable_dt);
    let old = ctx.data(|d| d.get_temp::<Pos2>(id));
    let target = response.hover_pos().unwrap_or_else(|| old.unwrap_or(r.center()));
    let at = old.unwrap_or(target).lerp(target, 1. - (-48. * dt).exp());
    if at.distance(target) > 0.5 { ctx.request_repaint(); }
    ctx.data_mut(|d| d.insert_temp(id, at));
    let reach = (r.height() * 1.35).clamp(86., 124.);
    let mut mesh = Mesh::default();
    let x0 = r.left().max(at.x - reach);
    let x1 = r.right().min(at.x + reach);
    if x0 >= x1 { return; }
    for i in 0..=32 {
        let u = i as f32 / 32.;
        let x = x0 + (x1 - x0) * (0.5 - 0.5 * (u * std::f32::consts::PI).cos());
        let dx = (corner - (x - r.left()).min(r.right() - x)).max(0.);
        let inset = corner - (corner * corner - dx * dx).max(0.).sqrt();
        for j in 0..=10 {
            let pt = pos2(x, r.top() + inset + (r.height() - 2. * inset) * j as f32 / 10.);
            let weight = (1. - pt.distance_sq(at) / (reach * reach)).max(0.).powi(3);
            mesh.colored_vertex(pt, color.gamma_multiply(weight * alpha));
            if i > 0 && j > 0 {
                let k = i * 11 + j;
                mesh.add_triangle(k - 12, k - 1, k);
                mesh.add_triangle(k - 12, k, k - 11);
            }
        }
    }
    p.add(Shape::mesh(mesh));
}

fn danger(ui: &mut Ui, label: &str) -> bool {
    button(ui, label, false)
}
fn card(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    let pal = palette(ui);
    let small = ui.ctx().screen_rect().height() < 630.;
    Frame::none()
        .inner_margin(if small { 12. } else { 18. })
        .fill(pal.panel)
        .stroke(Stroke::new(1_f32, pal.ink.gamma_multiply(0.075)))
        .rounding(16.)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            f(ui)
        });
}
fn label(ui: &mut Ui, s: &str) {
    let pal = palette(ui);
    ui.label(RichText::new(s).font(semibold(15.)).color(pal.ink));
}
fn hint(ui: &mut Ui, s: &str) {
    let pal = palette(ui);
    ui.label(RichText::new(s).font(medium(12.5)).color(pal.sub));
}
fn search_shortcut(ui: &Ui) -> bool {
    ui.is_enabled() && !ui.memory(|m| m.any_popup_open())
        && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::K)
            || i.consume_key(Modifiers::CTRL, Key::F))
}

fn input(ui: &mut Ui, v: &mut String, ph: &str, w: f32) -> bool {
    let r = ui.add(
        TextEdit::singleline(v)
            .hint_text(ph)
            .font(medium(13.))
            .margin(vec2(12., 9.))
            .desired_width(w.max(64.) - 24.),
    );
    if r.gained_focus() { r.scroll_to_me(None); }
    r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}
impl Desktop {
    fn signed_out_page(page: Page, has_saved: bool) -> Page {
        match page {
            Page::SignIn => Page::SignIn,
            Page::Accounts if has_saved => Page::Accounts,
            _ => Page::Welcome,
        }
    }

    fn go(&mut self, page: Page) {
        if self.page != page {
            if !matches!((self.page, page), (Page::Play, Page::Settings) | (Page::Settings, Page::Play)) {
                self.preview_26 = false;
            }
            if page == Page::SignIn {
                self.login_from = self.page;
            }
            if page == Page::Settings {
                self.settings_from = match self.page {
                    Page::Browse | Page::Wardrobe | Page::Statistics | Page::Logs | Page::Accounts => self.page,
                    _ => Page::Play,
                };
                self.gpu_picker = Default::default();
                #[cfg(windows)]
                self.ram.refresh();
            }
            if page == Page::Browse || page == Page::Play {
                self.browse.reload();
            }
            self.phase = 0.;
            self.follow = true;
        }
        self.page = if page == Page::Play && self.session.active().is_none() {
            Page::Welcome
        } else {
            page
        };
    }

    fn accounts(&mut self, ui: &mut Ui) {
        let pal = palette(ui);
        let s = &mut self.session;
        enum Request {
            SignIn,
            Refresh(String),
            Select(String),
        }
        let mut request = None;
        if let Some(active) = s.active() {
            let small = ui.ctx().screen_rect().height() < 630.;
            let (r, _) = ui.allocate_exact_size(
                vec2(ui.available_width(), if small { 109. } else { 152. }),
                Sense::hover(),
            );
            let p = ui.painter();
            p.rect(r, 16., pal.panel, Stroke::new(1_f32,pal.line));
            let x = r.left() + 24.;
            let y = r.center().y;
            let head = Rect::from_center_size(pos2(x + 30., y), Vec2::splat(60.));
            p.rect_filled(head, 16., pal.accent.gamma_multiply(0.12));
            self.heads.draw(
                p,
                &s.game_root,
                &active.id,
                head.center() - vec2(16., 16.),
            );
            let active_label = if active.expired {
                "Session expired"
            } else {
                "Active account"
            };
            p.circle_filled(
                pos2(x + 83., y - 15.),
                3.8,
                if active.expired { pal.red } else { pal.green },
            );
            p.text(pos2(x + 95., y - 15.), Align2::LEFT_CENTER, active_label, medium(13.), pal.sub);
            p.text(pos2(x + 79., y + 12.), Align2::LEFT_CENTER, &active.name, semibold(24.), pal.ink);
        }
        ui.add_space(6.);
        label(ui, "Saved accounts");
        if s.profiles.is_empty() {
            hint(ui, "Add an account to start playing.");
        }
        // Preserve the saved order after the active profile. Defer changes until
        // all rows are painted so the list can be borrowed instead of copied.
        let selected = s.cfg.active_account_id.as_deref();
        let active_id = |profile: &Profile| Some(profile.id.as_str()) == selected;
        let accounts = s.profiles.iter().filter(|p| active_id(p))
            .chain(s.profiles.iter().filter(|p| !active_id(p)));
        for profile in accounts {
            let active = active_id(profile);
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(38., 42.), Sense::hover());
                    self.heads.draw(
                        ui.painter(),
                        &s.game_root,
                        &profile.id,
                        r.min + vec2(0., 5.),
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.;
                        ui.horizontal(|ui| {
                            label(ui, &profile.name);
                            if active {
                                let (status, ink) = if profile.expired { ("Selected", pal.sub) } else { ("Active", pal.green) };
                                ui.label(RichText::new(status).font(medium(12.)).color(ink));
                            }
                        });
                        hint(
                            ui,
                            if profile.expired {
                                "Session expired"
                            } else {
                                "Microsoft"
                            },
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_enabled_ui(s.login.is_none(), |ui| {
                            if danger(ui, if active { "Sign out" } else { "Remove" }) {
                                self.confirm =
                                    Some(Confirm(profile.id.clone(), profile.name.clone()));
                            }
                            if profile.expired {
                                if button(ui, "Sign in again", true) { request = Some(Request::SignIn); }
                            } else if button(ui, "Refresh", false) {
                                request = Some(Request::Refresh(profile.id.clone()));
                            } else if !active && button(ui, "Use account", true) {
                                request = Some(Request::Select(profile.id.clone()));
                            }
                        });
                    });
                });
            });
        }
        match request {
            Some(Request::SignIn) => self.begin_login(),
            Some(Request::Refresh(id)) => {
                if let Err(e) = s.refresh(&id) { s.error(e); }
            }
            Some(Request::Select(id)) => match s.select(id) {
                Ok(()) => self.go(Page::Play),
                Err(e) => s.error(e),
            },
            None => {}
        }
    }

    fn logs(&mut self, ui: &mut Ui, copy:bool) {
        let pal = palette(ui);
        let s=&self.session;
        let small=ui.available_width()<920.;
        let (bar,_)=ui.allocate_exact_size(vec2(ui.available_width(),40.),Sense::hover());
        let filter_width=if small {304.} else {356.};
        let filter=box_at(bar.left(),bar.top(),filter_width,40.);
        let follow=box_at(bar.right()-153.,bar.top(),153.,40.);
        let search_width=follow.left()-filter.right()-24.;
        let search=box_at(follow.left()-12.-search_width,bar.top()+1.,search_width,38.);
        let mut field=ui.new_child(UiBuilder::new().id_salt("log-query").max_rect(search));
        search::search_field(&mut field,search,&mut self.query,"Search logs");
        let p=ui.painter();
        let follow_button=hit(ui,follow,"log-follow");
        if follow_button.clicked(){self.follow=!self.follow;}
        follow_button.widget_info(||WidgetInfo::selected(WidgetType::Checkbox,true,self.follow,"Auto-scroll"));
        let hot=transition(ui.ctx(),follow_button.id.with("hover"),follow_button.hovered(),0.14);
        p.rect(follow,11.,blend(buttons::surface(pal),pal.hover,0.5*hot),
            Stroke::new(1_f32,if follow_button.has_focus(){pal.accent}else{buttons::edge(pal)}));
        p.text(follow.left_center()+vec2(13.,0.),Align2::LEFT_CENTER,"Auto-scroll",semibold(13.),pal.ink);
        paint_switch(ui,Rect::from_center_size(follow.right_center()-vec2(33.,0.),vec2(40.,22.)),&follow_button,self.follow,false);

        let needle=self.query.trim().to_lowercase();
        let mut counts=[0usize;3];
        let mut rows=Vec::new();
        for entry in &s.logs {
            if !needle.is_empty()&&!entry.msg.to_lowercase().contains(&needle){continue}
            counts[0]+=1;
            match entry.level { Level::Warn=>counts[1]+=1,Level::Error=>counts[2]+=1,Level::Info=>{} }
            rows.push(entry);
        }
        let warn=if pal.light{Color32::from_rgb(147,82,6)}else{Color32::from_rgb(255,201,121)};
        let opts=[(None,"All",pal.accent,0.25),(Some(Level::Warn),"Warnings",warn,0.414),(Some(Level::Error),"Errors",pal.red,0.336)];
        buttons::group(ui,filter);
        let mut x=filter.left()+4.;
        for (i,(level,name,color,ratio)) in opts.into_iter().enumerate(){
            let width=(filter.width()-8.)*ratio;
            let rect=box_at(x,filter.top()+4.,width,32.).shrink2(vec2(1.,0.));
            x+=width;
            let clicked=hit(ui,rect,name);
            let selected=self.log_level==level;
            clicked.widget_info(||WidgetInfo::selected(WidgetType::SelectableLabel,true,selected,name));
            let ink=buttons::segment(ui,rect,&clicked,selected);
            let label=p.layout_no_wrap(name.into(),semibold(if small{12.}else{13.}),ink);
            let number=p.layout_no_wrap(counts[i].to_string(),semibold(11.5),color);
            let gap=7.;
            let badge_width=(number.size().x+10.).max(19.);
            let left=rect.center().x-(label.size().x+gap+badge_width)*0.5;
            let badge=Rect::from_center_size(pos2(left+label.size().x+gap+badge_width*0.5,rect.center().y),vec2(badge_width,19.));
            p.rect_filled(badge,6.,color.gamma_multiply(0.13));
            p.galley(badge.center()-number.size()*0.5,number,color);
            p.galley(pos2(left,rect.center().y-label.size().y*0.5),label,ink);
            if clicked.clicked(){self.log_level=level}
        }
        rows.retain(|entry|self.log_level.is_none_or(|level|entry.level==level));
        let count=rows.len();
        ui.add_space(6.);
        // Grow with live output and reserve a fixed area only once scrolling is necessary.
        const ROW_HEIGHT:f32=29.;
        let limit=(ui.available_height()-44.).max(94.);
        let height=((count as f32 * (ROW_HEIGHT + 2.))+10.).clamp(94.,limit);
        if copy && !rows.is_empty(){
            ui.ctx().copy_text(rows.iter().map(|e|e.msg.as_str()).collect::<Vec<_>>().join("\n"));
        }

        Frame::none()
            .fill(buttons::surface(pal))
            .stroke(Stroke::new(1_f32, pal.ink.gamma_multiply(0.10)))
            .rounding(16.)
            .inner_margin(14.)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.set_height(height);
                ui.spacing_mut().item_spacing.y = 2.;
                if rows.is_empty() {
                    ui.painter().text(
                        ui.max_rect().center(),
                        Align2::CENTER_CENTER,
                        if s.logs.is_empty() { "Game output will appear here after launch" } else { "No log entries match these filters" },
                        medium(15.),
                        pal.sub,
                    );
                    return;
                }

                let mut scroll = ScrollArea::both()
                    .auto_shrink([false, false])
                    .id_salt("output");
                if self.follow {
                    scroll = scroll.vertical_scroll_offset(
                        ((ROW_HEIGHT + ui.spacing().item_spacing.y) * count as f32
                            - ui.spacing().item_spacing.y
                            - height)
                            .max(0.),
                    );
                }
                let result = scroll.show_rows(ui, ROW_HEIGHT, count, |ui, range| {
                    for index in range {
                        let e = rows[index];
                        let color = match e.level {
                            Level::Error => pal.red,
                            Level::Warn => {
                                if pal.light {
                                    Color32::from_rgb(149, 79, 6)
                                } else {
                                    Color32::from_rgb(255, 195, 112)
                                }
                            }
                            Level::Info => pal.ink,
                        };
                        let secs = e.elapsed.as_secs();
                        let t =
                            format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60);
                        let row=box_at(ui.cursor().left(), ui.cursor().top(),ui.available_width(),ROW_HEIGHT);
                        if ui.rect_contains_pointer(row){
                            ui.painter().rect_filled(row.expand2(vec2(5.,0.)),7.,pal.ink.gamma_multiply(0.055));
                        }
                        ui.horizontal(|ui| {
                            ui.set_height(ROW_HEIGHT);
                            ui.add(
                                Label::new(RichText::new(t).monospace().size(13.).color(pal.sub))
                                    .extend(),
                            );
                            let tag = match e.level {
                                Level::Error => "ERROR",
                                Level::Warn => "WARN",
                                Level::Info => "INFO",
                            };
                            let (badge, _) = ui.allocate_exact_size(vec2(53., 19.), Sense::hover());
                            let tint = if e.level == Level::Info {
                                pal.accent
                            } else {
                                color
                            };
                            ui.painter()
                                .rect_filled(badge, 8., tint.gamma_multiply(0.12));
                            ui.painter().text(
                                badge.center(),
                                Align2::CENTER_CENTER,
                                tag,
                                semibold(10.5),
                                tint,
                            );
                            ui.add(
                                Label::new(
                                    RichText::new(&e.msg).monospace().size(13.5).color(color),
                                )
                                .extend()
                                .selectable(true),
                            );
                        });
                    }
                });
                if result
                    .inner_rect
                    .contains(ui.ctx().pointer_hover_pos().unwrap_or(Pos2::ZERO))
                    && ui.input(|i| i.raw_scroll_delta.y > 0.)
                {
                    self.follow = false;
                }
            });
    }
    fn page(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let pal = palette(ui);
        if self.page == Page::Wardrobe {
            self.wardrobe_page(ui, w, h);
            return;
        }
        if self.page == Page::Browse {
            self.browse_page(ui, w, h);
            return;
        }
        if self.page == Page::Settings {
            self.settings_page(ui, w, h);
            return;
        }
        let (left, width) = if matches!(self.page, Page::Statistics | Page::Logs) {
            let pad=((w-1260.)*0.5).max(if w<1060.||h<640.{24.}else{48.});
            (pad,w-2.*pad)
        } else {
            page_width(w)
        };
        let top = (if h < 646. { 82. } else { 94. }) + 9. * (1. - self.phase).powi(3);
        let mut child = ui.new_child(UiBuilder::new().id_salt(self.page.name()).max_rect(box_at(
            left,
            top,
            width,
            h - top - 20.,
        )));
        if self.page == Page::Statistics {
            self.stats.show(&mut child, &self.session.history, self.phase,
                self.session.cfg.animate_background && self.preview.is_none(), self.session.game.is_some());
            return;
        }
        let mut copy_logs=false;
        child.horizontal(|ui| {
            let title = match self.page {
                Page::Logs => "Game logs",
                Page::Accounts => "Microsoft accounts",
                _ => self.page.name(),
            };
            ui.label(
                RichText::new(title)
                    .font(semibold(if h < 646. { 23. } else { 26. }))
                    .color(pal.ink),
            );
            if self.page==Page::Logs {
                let s=&self.session;
                let label=if let Some(g)=&s.game {format!("Live · PID {}",g.child.id())}
                    else if let Some(code)=s.last_exit {format!("Exited · {code}")}
                    else {"Waiting for launch".to_owned()};
                let tint=if s.game.is_some(){pal.green}else{blend(pal.sub,pal.ink,0.44)};
                ui.add_space(6.);
                let (dot,_)=ui.allocate_exact_size(vec2(10.,12.),Sense::hover());
                ui.painter().circle_filled(dot.center(),3.4,tint);
                ui.label(RichText::new(label).color(tint).font(medium(13.)));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.page == Page::Accounts
                    && self.session.active().is_none()
                    && self.session.login.is_none()
                    && button(ui, "Back", false)
                {
                    self.go(Page::Welcome);
                    return;
                }
                if self.page == Page::Accounts
                    && self.session.login.is_none()
                    && action(ui, "Add account", true, Some("Plus"))
                {
                    self.begin_login();
                }
                if self.page == Page::Logs {
                    if action(ui, "Open log folder", false, Some("Folder")) {
                        open_folder_in_explorer(&self.session.root.join(".local"));
                    }
                    let needle=self.query.trim().to_lowercase();
                    let can_copy = self.session.logs.iter().any(|entry| {
                        self.log_level.is_none_or(|lv|entry.level==lv)
                        && (needle.is_empty() || entry.msg.to_lowercase().contains(&needle))
                    });
                    let copied=ui.id().with("copied-logs");
                    let now=ui.input(|i|i.time);
                    let done=ui.data(|d| d.get_temp::<f64>(copied)).is_some_and(|until|now<until);
                    copy_logs=ui.add_enabled_ui(can_copy,|ui|action(ui,"Copy output",false,Some(if done {"Check"}else{"Copy"}))).inner;
                    if copy_logs {
                        ui.data_mut(|d|d.insert_temp(copied,now+1.4));
                        ui.ctx().request_repaint();
                        ui.ctx().request_repaint_after(Duration::from_millis(1420));
                    }
                }
            });
        });
        child.add_space(if h < 646. { 3. } else { 10. });
        if self.page == Page::Logs {
            self.logs(&mut child,copy_logs);
            return;
        }
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                ui.set_width(ui.available_width() - 2.);
                match self.page {
                    Page::Wardrobe | Page::Browse
                    | Page::Play
                    | Page::Logs
                    | Page::Welcome
                    | Page::SignIn
                    | Page::Setup => (),
                    Page::Accounts => self.accounts(ui),
                    Page::Settings | Page::Statistics => (),
                }
            });
    }
}

impl eframe::App for Desktop {
    fn raw_input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        if self.preview.is_some() {
            input
                .events
                .retain(|e| matches!(e, Event::Screenshot { .. }));
        } else {
            account_menu::menu_keys(ctx, input);
        }
    }
    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        glass::prepare(ctx, frame);
        if self.preview.is_none() && self.session.cfg.animate_background && !legal::Review::required(&self.session.cfg) {
            let now = ctx.input(|i| i.time);
            let start = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(Id::new("brand-intro"), || now));
            let t = ((now - start) as f32 / 0.58).clamp(0., 1.);
            if t < 1. {
                CentralPanel::default().frame(Frame::none()).show(ctx, |ui| {
                    let r = ui.max_rect();
                    let p = ui.painter();
                    let pal = palette(ui);
                    p.rect_filled(r,0.,pal.bg);
                    let ease = 1. - (1. - t).powi(3);
                    self.scene.mark(p, r.center(), 181. + 33. * ease);
                    let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
                    window::caption_drag(ui, box_at(6., 6., r.width() - 150., 50.), "intro-drag", max);
                    window::window_controls(ui, max);
                });
                ctx.request_repaint();
                return;
            }
        }
        if self.preview.is_none() && legal::Review::required(&self.session.cfg) {
            if self.review.draw(ctx, &mut self.session, &self.scene) {
                self.draft = self.session.cfg.clone();
                ctx.data_mut(|d| d.insert_temp(Id::new("brand-intro"), -1.0_f64));
                ctx.request_repaint();
            }
            return;
        }
        let was_signing_in = self.session.login.is_some();
        let was_refreshing = self.session.login.as_ref().is_some_and(|job| job.refreshing);
        if was_signing_in && self.page != Page::SignIn && self.preview.is_none() {
            self.go(Page::SignIn);
        }
        let was_preparing = self.session.setup.is_some();
        let was_playing = self.session.game.is_some();
        self.session.poll(ctx);
        if self.preview.is_none() {
            let login_finished = was_signing_in && self.session.login.is_none()
                && self.session.notice.as_ref().is_some_and(|(_, error, _)| !error);
            self.heads.poll(ctx, &self.session, login_finished);
        }
        if self.preview.is_none() && self.session.game.is_some() && self.session.cfg.share_online {
            if self.session.online.is_none() {
                self.session.online = counters::Online::start();
            }
        } else {
            self.session.online = None;
        }
        if self.review.open {
            self.review.draw(ctx, &mut self.session, &self.scene);
            ctx.request_repaint_after(Duration::from_millis(250));
            return;
        }
        if self.preview.is_none() && self.session.cfg.discord_rpc && self.session.game.is_none() {
            self.session.presence.get_or_insert_with(valkyria_launcher::presence::Presence::launcher);
        } else {
            self.session.presence = None;
        }
        #[cfg(windows)]
        if was_playing && self.session.game.is_none() {
            self.ram.refresh();
        }
        let dt = ctx.input(|i| i.stable_dt.min(0.05));
        if self.preview.is_none() {
            if was_signing_in && self.session.login.is_none() {
                if self
                    .session
                    .notice
                    .as_ref()
                    .is_some_and(|(_, error, _)| *error)
                {
                    self.go(Page::SignIn);
                } else if self.login_from == Page::Accounts && was_refreshing {
                    self.go(Page::Accounts);
                } else if self.session.active().is_some() {
                    self.go(Page::Play);
                }
            }
            if (self.session.setup.is_some() && !self.session.play_after_setup)
                || (was_preparing && self.session.setup_error.is_some())
            {
                self.go(Page::Setup);
            }
            if was_preparing && self.session.setup.is_none() && self.session.setup_error.is_none() {
                self.go(Page::Play);
            }
            if !was_playing && self.session.game.is_some() && self.session.cfg.open_logs_on_launch {
                self.go(Page::Logs);
            }
            if self.session.active().is_none() {
                let allowed = Self::signed_out_page(self.page, !self.session.profiles.is_empty());
                if allowed != self.page {
                    self.go(allowed);
                }
            }
        }
        let preview = self.preview.is_some();
        let plan = preview::Plan::get(preview);
        if preview && !self.capture(ctx, plan) {
            return;
        }
        self.session.cfg.theme.install(ctx);
        ctx.data_mut(|d| d.insert_temp(Id::new("reduce-motion"), !self.session.cfg.animate_background || (preview && !plan.recording)));
        if plan.legal_demo {
            if plan.pen_demo {
                self.review.pen_preview(self.frame,plan.recording);
            } else if plan.welcome_clip {
                let advance = plan.language_clip && self.frame>=60;
                self.review.preview(usize::from(advance));
                if advance { self.review.outgoing_hello=Some(2.); }
                self.review.demo_time = Some((self.frame-if advance {60}else{0}) as f32 / 30.);
            } else {
                self.review.preview(self.frame);
            }
            self.review.draw(ctx, &mut self.session, &self.scene);
            return;
        }
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        if esc && !ctx.memory(|m| m.any_popup_open()) {
            if self.confirm.is_some() {
                self.confirm = None;
            } else if self.page == Page::Browse && self.browse.escape() {
                ctx.request_repaint();
            } else if self.page == Page::Play && self.preview_26 {
                self.preview_26 = false;
            } else if self.page == Page::Wardrobe && !self.wardrobe.search.is_empty() {
                self.wardrobe.search.clear();
            } else if self.page == Page::Settings && !self.settings_query.is_empty() {
                self.settings_query.clear();
            } else if self.page == Page::Settings {
                self.go(self.settings_from);
            } else if self.page == Page::Logs && !self.query.is_empty() {
                self.query.clear();
            } else if self.session.login.is_some()
                || self.session.setup.is_some()
                || self.page == Page::SignIn
                || self.page == Page::Setup
            {
                self.cancel_flow();
            } else {
                self.go(if self.session.active().is_some() {
                    Page::Play
                } else {
                    Page::Welcome
                });
            }
        }
        // Simulate sign-in for the offline tour without creating a login job.
        if plan.tour {
            match self.frame {
                72 => { self.page = Page::SignIn; self.login_preview = Some("DeviceCode"); }
                156 => self.login_preview = Some("Checking"),
                195 => self.login_preview = None,
                241 => ctx.memory_mut(|m| m.open_popup(Id::new("account-menu"))),
                294 => ctx.memory_mut(|m| m.close_popup()),
                308 => self.go(Page::Settings),
                382 => self.settings_tab = settings::SettingsTab::General,
                _ => {}
            }
        }
        if plan.wardrobe_clip {
            self.page = Page::Wardrobe;
            self.wardrobe.demo_tabs(self.frame);
        }
        if plan.settings_clip {
            if self.frame == 100 { self.go(Page::Settings); }
            if self.frame == 210 { self.go(Page::Play); }
        }
        let landing_page = matches!(
            self.page,
            Page::Play | Page::Welcome | Page::SignIn | Page::Setup
        );
        let animate = self.session.cfg.animate_background
            && self.session.game.is_none()
            && ctx.input(|i| i.focused);
        if preview {
            self.phase = if plan.welcome_clip {
                (self.frame as f32 / (30. * 0.72)).min(1.)
            } else if plan.tour {
                let start = [0,72,195,308].into_iter().rev().find(|&at| at <= self.frame).unwrap_or(0);
                let seconds = if start == 0 {0.72} else {0.32};
                ((self.frame - start) as f32 / (30. * seconds)).min(1.)
            } else if plan.settings_clip && self.frame >= 100 {
                let start = if self.frame >= 210 { 210 } else { 100 };
                ((self.frame - start) as f32 / (30. * 0.32)).min(1.)
            } else { 1. };
            self.clock = if plan.wardrobe_clip {
                self.frame as f32 / 60.
            } else if plan.recording {
                self.frame as f32 / 30.
            } else {
                plan.pages[self.frame].2
            };
        } else {
            self.phase = if self.session.cfg.animate_background {
                let duration = if self.page == Page::Welcome {0.72} else {0.32};
                (self.phase + dt / duration).min(1.)
            } else {
                1.
            };
            if animate && landing_page {
                self.clock += dt;
            }
        }
        if plan.version_clip || plan.settings_clip {
            self.preview_26 = plan.version_clip && (100..210).contains(&self.frame);
            if self.frame == 32 {
                ctx.memory_mut(|m| m.open_popup(Id::new("account-menu")));
            } else if self.frame == 85 {
                ctx.memory_mut(|m| m.close_popup());
            }
        }
        CentralPanel::default()
            .frame(Frame::none())
            .show(ctx, |ui| {
                let pal = palette(ui);
                let r = ui.max_rect();
                let (w, h) = (r.width(), r.height());
                if self.page == Page::Setup {
                    ui.painter().rect_filled(r,0.,pal.bg);
                } else {
                    let running = self.session.cfg.animate_background && !preview && self.session.game.is_none();
                    let seconds = if preview { self.clock as f64 } else if running { ctx.input(|i| i.time) } else { 0. };
                    let glass = matches!(self.page, Page::Settings | Page::Statistics | Page::Logs | Page::Browse | Page::Wardrobe);
                    // Crossfade the two wallpaper layers before painting controls.
                    let mix = if animate || plan.settings_clip {
                        ctx.animate_bool_with_time(Id::new("workspace-glass"), glass, 0.26)
                    } else { if glass { 1. } else { 0. } };
                    if mix < 1. {
                        if self.page == Page::SignIn {
                            landscape::language_backdrop(ui.painter(), r, pal, seconds, running, 1.);
                        } else {
                            let background = if glass { self.settings_from } else { self.page };
                            landscape::backdrop(ui.painter(), r, pal, seconds, running, background);
                        }
                    }
                    if mix > 0. {
                        let mut frost = ui.painter().clone();
                        frost.multiply_opacity(mix);
                        landscape::reader_backdrop(&frost, r, pal, seconds, running);
                        frost.rect_filled(r, 0., pal.bg.gamma_multiply(if pal.light {0.25} else {0.30}));
                    }
                }
                if self.confirm.is_some() {
                    ui.disable();
                }
                self.header(ui, w);
                let reveal = (self.phase * 1.6).min(1.);
                ui.set_opacity(reveal * reveal * (3. - 2. * reveal));
                if landing_page {
                    self.landing(ui, w, h);
                } else {
                    self.page(ui, w, h);
                }
                self.account_dismiss_layer(ui);
                ui.set_opacity(1.);
                if self.confirm.is_none() {
                    window::resize(ctx, r);
                }
                if self.confirm.is_some() {
                    ui.painter()
                        .rect_filled(r, 0., Color32::from_black_alpha(155));
                }
                if let Some((s, error, at)) = &self.session.notice
                    && at.elapsed() < Duration::from_secs(5)
                    && self.confirm.is_none()
                    && !matches!(self.page, Page::SignIn | Page::Setup)
                    && (*error || s != "Signed in")
                {
                    let font = font(14.);
                    let col = if *error { pal.red } else { pal.green };
                    let galley = ui
                        .painter()
                        .layout(s.clone(), font, col, (w - 130.).min(520.));
                    let size = galley.size() + vec2(34., 22.);
                    let r = Rect::from_center_size(pos2(w * 0.5, if matches!(self.page, Page::Play | Page::Welcome) { 76. + size.y * 0.5 } else { h - 84. - size.y * 0.5 }), size);
                    ui.painter().rect_filled(r, 12., pal.panel);
                    ui.painter()
                        .rect_stroke(r, 12., Stroke::new(1_f32, col.gamma_multiply(0.6)));
                    ui.painter().galley(r.min + vec2(17., 11.), galley, col);
                }
            });
        if let Some(confirm) = &self.confirm {
            let active = self.session.active().is_some_and(|p| p.id == confirm.0);
            let title = if active {
                format!("Sign out of {}?", confirm.1)
            } else {
                format!("Remove account {}?", confirm.1)
            };
            let mut answer = None;
            Window::new("Remove")
                .title_bar(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.set_width(352.);
                    ui.add_space(8.);
                    label(ui, &title);
                    hint(ui, "This removes the saved sign-in from this device. You can sign in again with Microsoft.");
                    ui.add_space(6.);
                    ui.horizontal(|ui| {
                        if button(ui, "Cancel", false) {
                            answer = Some(false);
                        }
                        if danger(ui, if active {"Sign out"} else {"Remove"}) {
                            answer = Some(true);
                        }
                    });
                });
            if let Some(yes) = answer {
                let target = self.confirm.take().unwrap();
                if yes {
                    let s = &mut self.session;
                    let result = s.remove(&target.0);
                    if let Err(e) = result {
                        s.error(e);
                    }
                    if s.active().is_none() && (active || s.profiles.is_empty()) {
                        self.go(Page::Welcome);
                    }
                }
            }
        }
        if self.phase < 1. {
            ctx.request_repaint();
        }
        let ms = if animate && landing_page {
            16
        } else if self.page == Page::Logs && self.session.game.is_some() {
            80
        } else {
            260
        };
        ctx.request_repaint_after(Duration::from_millis(ms));
    }
}

#[cfg(test)]
mod entry_tests {
    use super::*;
    #[test]
    fn only_login_and_the_saved_account_picker_are_available_before_authentication() {
        for page in [
            Page::Play,
            Page::Statistics,
            Page::Browse,
            Page::Settings,
            Page::Logs,
            Page::Setup,
            Page::Accounts,
        ] {
            assert_eq!(Desktop::signed_out_page(page, false), Page::Welcome);
        }
        assert_eq!(
            Desktop::signed_out_page(Page::Accounts, true),
            Page::Accounts
        );
        assert_eq!(Desktop::signed_out_page(Page::SignIn, false), Page::SignIn);
    }
}
