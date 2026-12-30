//! Launcher preferences, edited as a draft until Save or Discard.
use super::*;
use theme::Palette;
use search::search_field_with_radius;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum SettingsTab {
    #[default]
    General,
    Game,
    Storage,
}

#[cfg(windows)]
#[derive(Default)]
pub(super) struct RamDraft {
    dir: PathBuf,
    value: String,
    saved: String,
    installed: Option<u64>,
    load_error: Option<String>,
}

#[cfg(windows)]
impl RamDraft {
    #[cfg(test)]
    pub(super) fn edit_value(&mut self) -> &mut String {
        &mut self.value
    }

    pub(super) fn load(dir: &std::path::Path) -> Self {
        let mut draft = Self {
            dir: dir.into(),
            installed: valkyria_launcher::ram::physical_bytes(),
            ..Self::default()
        };
        draft.refresh();
        draft
    }

    pub(super) fn refresh(&mut self) {
        if self.value != self.saved { return; }
        match valkyria_launcher::ram::Limit::load(&self.dir) {
            Ok(limit) => {
                self.saved = limit.input();
                self.value.clone_from(&self.saved);
                self.load_error = None;
            }
            Err(error) => self.load_error = Some(error),
        }
    }

    fn save(&mut self) -> Result<(), String> {
        if self.value == self.saved && self.load_error.is_none() { return Ok(()); }
        let limit = valkyria_launcher::ram::Limit::parse(&self.value)?;
        limit.save(&self.dir)?;
        self.saved = limit.input();
        self.value.clone_from(&self.saved);
        self.load_error = None;
        Ok(())
    }

    fn row(&mut self, ui: &mut Ui, small: bool) {
        // Saved values were validated on load. Only check edits while drawing.
        let invalid = if self.value == self.saved {
            None
        } else {
            valkyria_launcher::ram::Limit::parse(&self.value).err()
        };
        let info = match self.installed {
            Some(bytes) if small => format!("{:.1} GB installed", bytes as f64 / (1_u64<<30) as f64),
            Some(bytes) => format!("{:.1} GB installed · Next launch", bytes as f64 / (1_u64<<30) as f64),
            None => "Applies on next launch".into(),
        };
        let message = if self.value == self.saved && self.load_error.is_some() {
            "Cannot read limit. Set a value or choose Auto."
        } else {
            invalid.as_deref().unwrap_or(&info)
        };
        setting(ui, small, "Memory", "Game RAM limit", message, |ui| {
            if button(ui, "Reset", false) {
                self.value = if self.load_error.is_some() { "Auto".to_owned() } else { String::new() };
            }
            ui.label(RichText::new("GB").font(semibold(13.)));
            ui.add(TextEdit::singleline(&mut self.value)
                .hint_text(RichText::new("Auto").color(palette(ui).sub))
                .id_source("game-ram-gb")
                .font(semibold(14.))
                .margin(vec2(10., if small { 8. } else { 10. }))
                .desired_width(62.))
                .on_hover_text("Maximum game RAM in GB, e.g. 4 or 6.5. Low limits can cause stutter. Auto lets Windows manage memory.");
        });
    }
}

impl Desktop {
    pub(super) fn settings_page(&mut self, ui: &mut Ui, w: f32, h: f32) {
        use SettingsTab::*;
        let ui = &mut theme::settings_ui(ui);
        let c = palette(ui);
        let p = ui.painter().clone();
        let small = w < 1060. || h < 640.;
        let left = ((w - 1260.) * 0.5).max(if small { 24. } else { 48. });
        let width = w - left * 2.;
        let top = if small { 83. } else { 93. };
        let bottom = h - if small { 17. } else { 31. };
        let section = ui.id().with("settings-enter");
        let now = ui.input(|i| i.time);
        let tight = width < 1000.;
        let gutter = if small { 14. } else { 18. };
        let search_width = ((width - gutter) * 0.25).round().clamp(200., 308.);
        let search = box_at(left + width - search_width, top, search_width, 40.);
        let mut reset = search_field_with_radius(
            ui, search, &mut self.settings_query, "Search settings", buttons::PANEL_RADIUS,
        );
        let tabs = box_at(left, top, search.left() - gutter - left, search.height());
        p.rect(tabs, buttons::PANEL_RADIUS, buttons::surface(c), Stroke::new(1_f32, buttons::edge(c)));
        let options = [
            (General, "Launcher", "Layout", "settings-tab-Launcher"),
            (Game, "Minecraft", "Cube", "settings-tab-Minecraft"),
            (Storage, "Storage", "Folder", "settings-tab-Storage"),
        ];
        let tab_width = (tabs.width() - 6.) / options.len() as f32;
        let tab_rect = |i: f32| box_at(tabs.left() + 3. + i * tab_width, top + 3., tab_width, tabs.height() - 6.);
        let mut selected = 0;
        let controls = std::array::from_fn::<_, 3, _>(|index| {
            let (page, name, icon, key) = options[index];
            let rect = tab_rect(index as f32);
            let response = hit(ui, rect, key);
            if response.clicked() {
                if self.settings_tab != page || !self.settings_query.trim().is_empty() {
                    ui.ctx().data_mut(|d| d.insert_temp(section, now));
                }
                self.settings_tab = page;
                self.settings_query.clear();
                reset = true;
            }
            if self.settings_tab == page { selected = index; }
            (rect, response, name, icon)
        });
        let show_selection = self.settings_query.trim().is_empty();
        let animate = self.session.cfg.animate_background && self.preview.is_none();
        let position = ui.ctx().animate_value_with_time(
            ui.id().with("settings-tab-position"), selected as f32, if animate { 0.18 } else { 0. },
        );
        let radius = buttons::PANEL_RADIUS - 3.;
        if show_selection {
            buttons::segment_fill(ui, tab_rect(position), radius, 1.);
        }
        for (index, (rect, response, name, icon)) in controls.into_iter().enumerate() {
            let active = show_selection && selected == index;
            response.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, active, name));
            let amount = if show_selection { (1. - (position - index as f32).abs()).max(0.) } else { 0. };
            let ink = buttons::segment_label(ui, rect, &response, amount, radius);
            let text = p.layout_no_wrap(name.into(), semibold(if tight { 12.5 } else { 14. }), ink);
            let center = rect.center();
            glyph(&p, icon, center - vec2(text.size().x * 0.5 + 4., 0.), 16., ink);
            p.galley(center + vec2(12., 0.) - text.size() * 0.5, text, ink);
        }
        let x = left;
        let text = self.settings_query.trim().to_lowercase();
        let matches = |tab, terms: &str| {
            if text.is_empty() {
                self.settings_tab == tab
            } else {
                text.split_whitespace().all(|word| terms.contains(word))
            }
        };
        let colors = matches(General, "appearance launcher color theme light black dark white тема светлая темная чёрная черная");
        let legal = matches(General, "terms privacy policy eula agreement license data online launch counts stats usage условия конфиденциальность лицензия данные онлайн");
        let discord = matches(General, "discord rich presence rpc hypixel server game mode activity privacy дискорд статус активность сервер");
        let maximize = matches(General, "launcher general start maximized fullscreen window развернуть окно");
        let game_logs = matches(General, "system launcher open game logs on launch output logs логи при запуске");
        let minimize = matches(General, "system launcher while playing minimize on launch hide background taskbar свернуть запуск фон");
        let motion = matches(
            General,
            "launcher animation effects motion анимация",
        );
        let renderer = matches(Game, "minecraft settings graphics renderer rendering backend graphics api wgpu auto directx direct3d dx12 vulkan fast рендер рендерер графика вулкан директ икс");
        let gpu = matches(Game, "minecraft settings graphics video card adapter gpu vulkan amd radeon nvidia intel integrated discrete видеокарта графика встроенная");
        let fullscreen = self.draft.game_renderer == GameRenderer::VulkanFast
            && matches(Game, "minecraft fullscreen resolution render scale f11 fps 3d 720p 900p 1080p");
        let block_filter = matches(Game, "minecraft fast block filtering terrain textures fps anisotropic фильтрация блоков текстуры");
        let distant = matches(Game, "minecraft distant terrain beta far chunks fps дальний ландшафт чанки");
        let weak_gpu = matches(
            Game,
            "minecraft settings lightweight graphics weak gpu / uma mode integrated igpu graphics blur anti-aliasing fps lighter rendering performance слабая видеокарта графика встроенная производительность",
        );
        let ram = cfg!(windows) && matches(Game, "minecraft game settings ram memory limit gb gigabytes system physical оперативная память озу лимит гб");
        let mem = matches(
            Game,
            "minecraft settings save video memory low memory mode память",
        );
        let jar = matches(
            Game,
            "minecraft settings client jar custom archive game auto-detect игра",
        );
        let storage = matches(
            Storage,
            "storage files verify repair game folder shader packs resource packs screenshots папка скриншоты шейдеры ресурспак",
        );
        // The profile menu owns accounts. Keep the optional sign-in override searchable.
        let advanced_sign_in = !text.is_empty() && matches(
            General, "advanced microsoft sign-in azure client id redirect login вход",
        );
        let inset_id = Id::new("settings-footer-inset");
        let inset = ui.ctx().data(|d| d.get_temp::<f32>(inset_id)).unwrap_or(0.);
        let area = Rect::from_min_max(
            pos2(x, tabs.bottom() + if small { 8. } else { 14. }),
            pos2(x + width + 10., bottom - inset),
        );
        let elapsed = ui.ctx().data(|d| d.get_temp::<f64>(section)).map_or(1., |start| (now - start) as f32);
        let enter = if animate {
            1. - (1. - (elapsed / 0.18).clamp(0., 1.)).powi(3)
        } else { 1. };
        if enter < 1. {ui.ctx().request_repaint();}
        let mut content = ui.new_child(
            UiBuilder::new()
                .id_salt("launcher-preferences")
                .max_rect(area.translate(vec2(8. * (1.-enter),0.))),
        );
        content.set_opacity(0.55 + 0.45 * enter);
        content.set_clip_rect(content.clip_rect().intersect(area.expand2(vec2(3., 0.))));
        let mut scroll = ScrollArea::vertical()
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .id_salt(("settings-scroll", self.settings_tab as u8, &text))
            .auto_shrink([false, false]);
        if reset {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        let mut choice = self.session.cfg.theme;
        static DEFAULTS: std::sync::LazyLock<LauncherConfig> = std::sync::LazyLock::new(LauncherConfig::default);
        let defaults = &*DEFAULTS;
        let preview = self.preview.is_some();
        let session = &mut self.session;
        let draft = &mut self.draft;
        let mut open_logs = false;
        let scroll_end = scroll.show(&mut content, |ui| {
            ui.set_width(ui.available_width() - 10.);
            let split = text.is_empty();
            ui.spacing_mut().item_spacing = vec2(gutter, 6.);
            ui.columns(if split { 2 } else { 1 }, |columns| {
                let right = usize::from(split);
                let ui = &mut columns[0];
                if maximize || motion {
                    group_title(ui, "GENERAL", c);
                    settings_group(ui, |ui| {
                        if maximize {
                            setting(ui, small, "Layout", "Start maximized",
                                "Maximize the window on startup.",
                                |ui| setting_switch(ui, &mut draft.start_maximized, defaults.start_maximized));
                        }
                        if motion {
                            setting(ui, small, "Motion", "Motion effects",
                                "Animate menus and previews.",
                                |ui| setting_switch(ui, &mut draft.animate_background, defaults.animate_background));
                        }
                    });
                }
                if minimize || game_logs {
                    group_title(ui, "WHILE PLAYING", c);
                    settings_group(ui, |ui| {
                        if minimize {
                            setting(ui, small, "Graphics", "Minimize on launch",
                                "Minimize when Minecraft starts.",
                                |ui| setting_switch(ui, &mut draft.minimize_on_launch, defaults.minimize_on_launch));
                        }
                        if game_logs {
                            setting(ui, small, "Logs", "Open game logs",
                                "Switch to live logs when the game starts.",
                                |ui| setting_switch(ui, &mut draft.open_logs_on_launch, defaults.open_logs_on_launch));
                        }
                    });
                }
                let ui = &mut columns[right];
                if discord {
                    group_title(ui, "DISCORD", c);
                    settings_group(ui, |ui| {
                        setting(ui, small, "Chat", "Discord Rich Presence",
                            "Share your game status and playtime.",
                            |ui| setting_switch(ui, &mut draft.discord_rpc, defaults.discord_rpc));
                        setting(ui, small, "Eye", "Show Hypixel activity",
                            "Share your Hypixel mode on Discord.",
                            |ui| {
                                ui.add_enabled_ui(draft.discord_rpc, |ui| {
                                    setting_switch(ui, &mut draft.discord_hypixel, defaults.discord_hypixel);
                                });
                            });
                    });
                }
                if legal {
                    group_title(ui, "PRIVACY", c);
                    settings_group(ui, |ui| {
                        setting(ui, small, "Lock", "Terms & privacy", "Read the license, terms and privacy policy.", |ui| {
                            if button(ui, "Review", false) { self.review.open = true; }
                        });
                        setting(ui, small, "Statistics", "Share launch counts", "Share the app version and launch result.", |ui| {
                            setting_switch(ui, &mut draft.share_launch_counts, defaults.share_launch_counts);
                        });
                        setting(ui, small, "User", "Include me in the online count", "Send a signal each minute without a player ID.", |ui| {
                            setting_switch(ui, &mut draft.share_online, defaults.share_online);
                        });
                    });
                }
                let ui = &mut columns[0];
                if colors {
                    group_title(ui,"Theme",c);
                    let gap=12.;
                    let width=(ui.available_width()-gap)*0.5;
                    let height=if h<730. {42.}else{142.};
                    let (whole,_)=ui.allocate_exact_size(vec2(ui.available_width(),height),Sense::hover());
                    for (i,(theme,title)) in [(Theme::Black,"Dark"),(Theme::Light,"Light")].into_iter().enumerate(){
                        let r=box_at(whole.left()+i as f32*(width+gap),whole.top()+2.,width,height-4.);
                        if theme_tile(ui,r,title,theme,theme==choice){choice=theme;}
                    }
                }
                let ui = &mut columns[0];
                if renderer || gpu || fullscreen || weak_gpu || block_filter || distant {
                    group_title(ui, "Graphics", c);
                    settings_group(ui, |ui| {
                        if renderer {
                            setting(ui, small, "Cube", "Graphics renderer", if small { "Next game launch" } else { draft.game_renderer.description() }, |ui| {
                                gpu_picker::renderer(ui, &mut draft.game_renderer);
                            });
                        }
                        if gpu && draft.game_renderer.uses_vulkan_device() {
                            self.gpu_picker.update(&session.root, ui);
                            let detail = self.gpu_picker.description(&draft.vulkan_gpu);
                            setting(ui, small, "Graphics", "Graphics card", detail, |ui| {
                                self.gpu_picker.controls(ui, &mut draft.vulkan_gpu);
                            });
                        } else if gpu {
                            setting(ui, small, "Graphics", "Graphics card", "Manual selection requires Vulkan.", |ui| {
                                ui.label(RichText::new("Auto").font(medium(13.)).color(c.sub));
                            });
                        }
                        if fullscreen {
                            setting(ui, small, "Expand", "Fullscreen resolution",
                                "World detail in F11 mode.",
                                |ui| gpu_picker::fullscreen_height(ui, &mut draft.fullscreen_world_height));
                        }
                        if weak_gpu {
                            setting(
                                ui,
                                small,
                                "Sliders",
                                "Lightweight graphics",
                                "Turn off blur and anti-aliasing.",
                                |ui| setting_switch(ui, &mut draft.weak_gpu_mode, defaults.weak_gpu_mode),
                            );
                        }
                        if block_filter {
                            setting(ui, small, "Grid", "Fast block filtering",
                                "Distant textures may look softer.",
                                |ui| setting_switch(ui, &mut draft.fast_block_filtering, defaults.fast_block_filtering));
                        }
                        if distant {
                            let detail = if draft.fast_block_filtering {
                                "Paused while Fast block filtering is on."
                            } else {
                                "Uses extra memory. Far pixels may change."
                            };
                            setting(ui, small, "Cube", "Distant terrain (beta)", detail, |ui| {
                                setting_switch(ui, &mut draft.distant_terrain, defaults.distant_terrain);
                            });
                        }
                    });
                }
                let ui = &mut columns[right];
                if ram || mem {
                    group_title(ui, "Memory", c);
                    settings_group(ui, |ui| {
                        #[cfg(windows)]
                        if ram { self.ram.row(ui, small); }
                        if mem {
                            setting(
                                ui,
                                small,
                                "Graphics",
                                "Save video memory",
                                "Use smaller graphics buffers.",
                                |ui| setting_switch(ui, &mut draft.low_memory_mode, defaults.low_memory_mode),
                            );
                        }
                    });
                }
                if jar {
                    group_title(ui, "Game files", c);
                    settings_group(ui, |ui| {
                        setting(ui, small, "Cube", "Minecraft JAR", "", |ui| {
                            if button(ui, "Auto", false) { draft.client_jar.clear(); }
                            let available = (ui.available_width() - 56.).clamp(96., 216.);
                            input(ui, &mut draft.client_jar, "Automatic", available);
                        });
                        setting(ui, small, "Logs", "Game logs", "View launcher and game output.", |ui| {
                            if button(ui, "Open", false) { open_logs = true; }
                        });
                    });
                }
                let ui = &mut columns[0];
                if storage {
                    group_title(ui, "Folders", c);
                    settings_group(ui, |ui| {
                        for (dir, icon, title) in [
                            ("", "Folder", "Game folder"),
                            ("resourcepacks", "Cube", "Resource packs"),
                            ("shaderpacks", "Scene", "Shader packs"),
                            ("screenshots", "Camera", "Screenshots"),
                        ] {
                            let path = session.game_root.join(dir);
                            let count = if dir == "shaderpacks" && !preview {
                                format!("{} installed", count_shaderpacks(&session.game_root))
                            } else if dir.is_empty() {
                                "Minecraft 1.8.9".to_string()
                            } else {
                                format!(".minecraft/{dir}")
                            };
                            setting(ui, small, icon, title, &count, |ui| {
                                if button(ui, "Open", false) {
                                    if let Err(e) = fs::create_dir_all(&path) {
                                        session.error(e.to_string());
                                    } else {
                                        open_folder_in_explorer(&path);
                                    }
                                }
                            });
                        }
                    });
                }
                let ui = &mut columns[right];
                if storage {
                    group_title(ui, "Installation", c);
                    settings_group(ui, |ui| {
                        setting(ui, small, "Cube", "Minecraft 1.8.9", "Muninn", |ui| {
                            if button(ui, "Game logs", false) { open_logs = true; }
                        });
                        if session.active().is_some() && session.game.is_none() && session.login.is_none() {
                            setting(ui, small, "Check", "Repair installation", "Check for missing or damaged files.", |ui| {
                                if button(ui, "Verify files", false) { session.prepare(false); }
                            });
                        }
                    });
                }
                if advanced_sign_in {
                    let ui = &mut columns[right];
                    group_title(ui, "Advanced sign-in", c);
                    settings_group(ui, |ui| {
                        setting(
                            ui,
                            small,
                            "Lock",
                            "Azure client ID",
                            "Leave blank for device sign-in.",
                            |ui| {
                                input(
                                    ui,
                                    &mut draft.azure_client_id,
                                    "Default",
                                    if small { 152. } else { 220. },
                                );
                            },
                        );
                    });
                }
            });
            if !(advanced_sign_in
                || renderer
                || gpu
                || weak_gpu
                || block_filter
                || distant
                || fullscreen
                || mem
                || jar
                || colors
                || motion
                || minimize
                || legal
                || discord
                || maximize
                || game_logs
                || ram
                || storage)
            {
                ui.painter().text(
                    area.center(),
                    Align2::CENTER_CENTER,
                    "No matching settings",
                    medium(16.),
                    c.sub,
                );
            }
        });
        if open_logs {
            self.go(Page::Logs);
            return;
        }
        if scroll_end.inner_rect.height()
            < scroll_end.content_size.y - scroll_end.state.offset.y - 1.
        {
            let fade = Rect::from_min_max(
                pos2(area.left(), area.bottom() - 17.),
                area.right_bottom() + vec2(-10., 4.),
            );
            let mut mesh = Mesh::default();
            for point in [
                fade.left_top(),
                fade.right_top(),
                fade.left_bottom(),
                fade.right_bottom(),
            ] {
                mesh.colored_vertex(
                    point,
                    if point.y == fade.top() {
                        Color32::TRANSPARENT
                    } else {
                        c.bg
                    },
                );
            }
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(1, 2, 3);
            p.add(Shape::mesh(mesh));
        }
        #[cfg(windows)]
        let ram_dirty = self.ram.value != self.ram.saved;
        #[cfg(not(windows))]
        let ram_dirty = false;
        let dirty = ram_dirty || draft.game_renderer != session.cfg.game_renderer
            || draft.vulkan_gpu != session.cfg.vulkan_gpu
            || draft.weak_gpu_mode != session.cfg.weak_gpu_mode
            || draft.fast_block_filtering != session.cfg.fast_block_filtering
            || draft.distant_terrain != session.cfg.distant_terrain
            || draft.fullscreen_world_height != session.cfg.fullscreen_world_height
            || draft.low_memory_mode != session.cfg.low_memory_mode
            || draft.start_maximized != session.cfg.start_maximized
            || draft.open_logs_on_launch != session.cfg.open_logs_on_launch
            || draft.share_launch_counts != session.cfg.share_launch_counts
            || draft.share_online != session.cfg.share_online
            || draft.discord_rpc != session.cfg.discord_rpc
            || draft.discord_hypixel != session.cfg.discord_hypixel
            || draft.minimize_on_launch != session.cfg.minimize_on_launch
            || draft.animate_background != session.cfg.animate_background
            || draft.client_jar != session.cfg.client_jar
            || draft.azure_client_id != session.cfg.azure_client_id;
        let area = box_at(x, bottom - 40., width, 40.);
        let anim = if session.cfg.animate_background {
            transition(ui.ctx(), Id::new("settings-pending"), dirty, 0.18)
        } else {
            dirty as u8 as f32
        };
        let saved_id = Id::new("settings-last-saved");
        if dirty {
            ui.ctx().data_mut(|d| d.remove::<f64>(saved_id));
        }
        let mut bar = ui.new_child(
            UiBuilder::new()
                .id_salt("settings-actions")
                .max_rect(area.translate(vec2(0., 8. * (1. - anim)))),
        );
        bar.set_opacity(anim);
        if !dirty { bar.disable(); }
        if dirty || anim > 0. {
            bar.horizontal_centered(|ui| {
                if action(ui, "Save changes", true, Some("Check")) {
                    #[cfg(windows)]
                    if let Err(error) = valkyria_launcher::ram::Limit::parse(&self.ram.value) {
                        session.error(error);
                        return;
                    }
                    if !draft.client_jar.trim().is_empty()
                        && !session.root.join(draft.client_jar.trim()).is_file()
                    {
                        session.error("The selected game archive does not exist.".into());
                    } else {
                        let before = session.cfg.clone();
                        session.cfg.client_jar = draft.client_jar.trim().into();
                        session.cfg.azure_client_id = draft.azure_client_id.trim().into();
                        session.cfg.game_renderer = draft.game_renderer;
                        session.cfg.vulkan_gpu = draft.vulkan_gpu.clone();
                        session.cfg.weak_gpu_mode = draft.weak_gpu_mode;
                        session.cfg.fast_block_filtering = draft.fast_block_filtering;
                        session.cfg.distant_terrain = draft.distant_terrain;
                        session.cfg.fullscreen_world_height = draft.fullscreen_world_height;
                        session.cfg.low_memory_mode = draft.low_memory_mode;
                        session.cfg.start_maximized = draft.start_maximized;
                        session.cfg.open_logs_on_launch = draft.open_logs_on_launch;
                        session.cfg.share_launch_counts = draft.share_launch_counts;
                        session.cfg.share_online = draft.share_online;
                        session.cfg.discord_rpc = draft.discord_rpc;
                        session.cfg.discord_hypixel = draft.discord_hypixel;
                        session.cfg.minimize_on_launch = draft.minimize_on_launch;
                        session.cfg.animate_background = draft.animate_background;
                        if let Err(e) = session.save() {
                            session.cfg = before;
                            session.error(e);
                        } else {
                            if before.client_jar != session.cfg.client_jar {
                                session.ready = false;
                            }
                            *draft = session.cfg.clone();
                            #[cfg(windows)]
                            if ram_dirty {
                                if let Err(e) = self.ram.save() {
                                    session.error(e);
                                    return;
                                }
                            }
                            session.log("Settings saved".into());
                            ui.ctx().data_mut(|d| d.insert_temp(saved_id, now));
                            ui.ctx().request_repaint();
                        }
                    }
                }
                if button(ui, "Discard", false) {
                    *draft = session.cfg.clone();
                    #[cfg(windows)]
                    { self.ram.value.clone_from(&self.ram.saved); self.ram.refresh(); }
                }
                hint(ui, "Unsaved changes");
            });
        }
        if !dirty && let Some(at) = ui.ctx().data(|d| d.get_temp::<f64>(saved_id)) {
            let age = (now - at) as f32;
            if age < 1.45 {
                let fade = if session.cfg.animate_background {
                    (1. - anim) * ((1.45 - age) / 0.25).clamp(0., 1.)
                } else { 1. };
                let color = c.accent.gamma_multiply(fade);
                let pt = area.left_center() + vec2(12., 0.);
                glyph(&p, "Check", pt, 18., color);
                p.text(pt + vec2(17., 0.), Align2::LEFT_CENTER, "Changes saved", semibold(13.5), color);
                ui.ctx().request_repaint_after(Duration::from_millis(16));
            } else {
                ui.ctx().data_mut(|d| d.remove::<f64>(saved_id));
            }
        }
        // Reserve the footer only while actions or save feedback are visible.
        let saved = ui.ctx().data(|d| d.get_temp::<f64>(saved_id));
        let feedback = saved.map_or(0., |at| {
            if session.cfg.animate_background {
                ((1.45 - (now - at) as f32) / 0.25).clamp(0., 1.)
            } else { 1. }
        });
        let target = 58. * anim.max(feedback);
        if (target - inset).abs() > 0.01 {
            ui.ctx().data_mut(|d| d.insert_temp(inset_id, target));
            ui.ctx().request_repaint();
        }
        self.change_theme(ui.ctx(),choice);
    }
}

/// Reserve the reset slot even at default values to keep switches aligned.
fn setting_switch(ui: &mut Ui, value: &mut bool, default: bool) {
    let c = palette(ui);
    let changed = *value != default;
    let (reset, response) = ui.allocate_exact_size(Vec2::splat(25.), if changed {Sense::click()} else {Sense::hover()});
    let hot = transition(ui.ctx(), response.id, changed && (response.hovered() || response.has_focus()), 0.13);
    let ink = blend(c.sub, c.accent, hot);
    ui.painter().rect_filled(reset, 7., c.accent.gamma_multiply(hot*0.13));
    if changed {
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Reset setting"));
        if response.gained_focus() { response.scroll_to_me(None); }
        if response.has_focus() {
            ui.painter().rect_stroke(reset, 7., Stroke::new(1.5_f32, c.accent));
        }
        glyph(ui.painter(), "Reset", reset.center(), 16., ink);
    }
    if changed && response.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if default {"Reset to On"} else {"Reset to Off"}).clicked() {
        *value = default;
    }
    let (track, response) = ui.allocate_exact_size(vec2(44., 32.), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let bounds = ui.max_rect();
    let label = Rect::from_min_max(pos2(bounds.left() - 120., bounds.top() + 2.),
        pos2(track.left() - 3., bounds.bottom() - 2.));
    let label = ui.interact(label, response.id.with("label"), pointer_click()).on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() || label.clicked() { *value = !*value; }
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *value, "Toggle setting"));
    let r = Rect::from_center_size(track.center(), vec2(40., 22.));
    if response.gained_focus() { response.scroll_to_me(None); }
    paint_switch(ui, r, &(response | label), *value, true);
}

fn settings_group(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    let c = palette(ui);
    Frame::none()
        .rounding(buttons::PANEL_RADIUS)
        .fill(buttons::surface(c))
        .stroke(Stroke::new(1_f32,buttons::edge(c)))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            ui.set_width(ui.available_width());
            body(ui);
        });
    ui.add_space(5.);
}

fn setting(
    ui: &mut Ui,
    small: bool,
    icon: &str,
    name: &str,
    description: &str,
    controls: impl FnOnce(&mut Ui),
) {
    let c = palette(ui);
    let first = ui.min_rect().height() < 1.;
    let (r, row_response) = ui.allocate_exact_size(
        vec2(ui.available_width(), if small { 55. } else { 68. }), Sense::hover(),
    );
    let hot = transition(ui.ctx(), ui.id().with(("setting", name)), ui.rect_contains_pointer(r), 0.14);
    let p = ui.painter().clone();
    if !first {
        p.hline(r.left()+if small { 12. } else { 53. } ..=r.right()-18., r.top(), Stroke::new(1_f32, c.ink.gamma_multiply(0.065)));
    }
    p.rect_filled(r.shrink2(vec2(5., 3.)), buttons::CONTROL_RADIUS, c.ink.gamma_multiply(hot * 0.045));
    pointer_glow(&p,r.shrink(4.),buttons::CONTROL_RADIUS,&row_response,c.accent,hot*0.085);
    let left = r.left() + if small { 13. } else { 18. };
    let mid = r.center().y;
    let region = Rect::from_min_max(pos2(left + 120., r.top()), r.max - vec2(if small { 12. } else { 16. }, 0.));
    let mut child = ui.new_child(UiBuilder::new().id_salt(name).max_rect(region)
        .layout(Layout::right_to_left(Align::Center)));
    child.spacing_mut().item_spacing.x = if small { 5. } else { 8. };
    child.spacing_mut().button_padding = vec2(10., 7.);
    controls(&mut child);
    let room = child.min_rect().left() - left - 9.;
    let with_icon = room >= 140.;
    let left = if with_icon {
        let color = blend(c.ink, c.accent, 0.65 + 0.35 * hot);
        glyph(&p, icon, pos2(left + 10., mid), if small { 17. } else { 19. }, color);
        left + if small { 29. } else { 35. }
    } else { left };
    let width = (child.min_rect().left() - left - 9.).max(40.);
    let title = semibold(if small { 13. } else { 15. });
    let text = medium(if small { 11.5 } else { 12.5 });
    let layout = |value: &str, face: FontId, color, rows| {
        let mut job = egui::text::LayoutJob::simple(value.into(), face, color, width);
        job.wrap.max_rows = rows;
        p.layout_job(job)
    };
    let title = layout(name, title, c.ink, 1);
    let detail = layout(description, text, blend(c.sub,c.ink,0.17), 2);
    let has_detail = !description.is_empty();
    let extra = if has_detail { detail.size().y + 2. } else { 0. };
    let y = mid - (title.size().y + extra) * 0.5;
    let cut = title.elided || detail.elided;
    if has_detail { p.galley(pos2(left, y + title.size().y + 2.), detail, c.sub); }
    p.galley(pos2(left, y), title, c.ink);
    if cut && ui.rect_contains_pointer(Rect::from_min_size(r.min, vec2(width + 10.,r.height()))) {
        egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(), ui.id().with((name,icon)), |ui| {
            ui.label(name);
            if has_detail { ui.label(description); }
        });
    }
}

fn group_title(ui: &mut Ui, label: &str, c: Palette) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::hover());
    let name = if label == "GENERAL" { "Interface" } else { label };
    let mut job = egui::text::LayoutJob::simple_singleline(
        name.to_uppercase(), semibold(11.), blend(c.sub,c.ink,0.28));
    job.sections[0].format.extra_letter_spacing = 1.15;
    let text = ui.painter().layout_job(job);
    ui.painter().galley(r.left_center() + vec2(2., -text.size().y * 0.5), text, c.sub);
}

fn theme_tile(ui:&Ui,r:Rect,name:&str,theme:Theme,active:bool)->bool{
    let b=hit(ui,r,name);
    let p=ui.painter();
    let pal=palette(ui);
    let tile=theme.colors();
    let hot=transition(ui.ctx(),b.id.with("tile"),b.hovered()||b.has_focus(),0.14);
    p.rect(r,buttons::PANEL_RADIUS,buttons::surface(pal),Stroke::new(if active{1.6_f32}else{1_f32},
        if active||b.has_focus(){pal.accent}else{blend(buttons::edge(pal),pal.sub,hot)}));
    if r.height()<60. {
        let center=r.left_center()+vec2(21.,0.);
        p.circle_filled(center,9.,tile.bg);
        p.circle_stroke(center,9.,Stroke::new(1_f32,pal.sub));
        p.text(center+vec2(18.,0.),Align2::LEFT_CENTER,name,semibold(14.),pal.ink);
        if active {glyph(p,"Check",r.right_center()-vec2(20.,0.),15.,pal.ink);}
        b.widget_info(||WidgetInfo::selected(WidgetType::SelectableLabel,true,active,name));
        return b.clicked();
    }
    let inner=Rect::from_min_max(r.min+vec2(7.,7.),r.max-vec2(7.,40.));
    landscape::card(ui,inner,vec2(0.58,0.52),1.04+hot*0.05,buttons::CONTROL_RADIUS);
    p.rect_filled(inner,buttons::CONTROL_RADIUS,tile.bg.gamma_multiply(if tile.light{0.70}else{0.47}));
    let k=(inner.width()/240.).min(inner.height()/89.);
    let at=inner.left_center()+vec2(14.*k,0.);
    p.text(at-vec2(0.,8.*k),Align2::LEFT_CENTER,"Muninn",display(16.*k),tile.ink);
    let primary=box_at(at.x,at.y+7.*k,68.*k,17.*k);
    p.rect_filled(primary,4.,tile.primary);
    glyph(p,"Play",primary.center(),10.*k,tile.on_primary);
    p.text(r.left_bottom()+vec2(15.,-21.),Align2::LEFT_CENTER,name,semibold(14.),pal.ink);
    let badge=r.right_bottom()-vec2(21.,21.);
    if active {
        p.circle_filled(badge,9.,pal.primary);
        glyph(p,"Check",badge,13.,pal.on_primary);
    }else{p.circle_stroke(badge,8.,Stroke::new(1_f32,pal.line));}
    b.widget_info(||WidgetInfo::selected(WidgetType::SelectableLabel,true,active,name));
    b.clicked()
}
