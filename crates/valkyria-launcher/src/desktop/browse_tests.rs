use super::*;
use super::super::settings::SettingsTab;
#[cfg(windows)]
use super::super::settings::RamDraft;
use valkyria_ui::overlay_state::{KeybindSlot, ModCategory, OverlayRuntime, OverlayStore};

fn setup() -> (PathBuf, Context, Desktop) {
    let dir = std::env::temp_dir().join(format!(
        "valk-browser-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    let ctx = Context::default();
    fonts(&ctx);
    let mut session = Session::new(dir.clone(), true);
    session.cfg.theme.install(&ctx);
    session.can_save = true;
    session.game_root = dir.clone();
    let app = Desktop {
        browse: Browser::new(&ctx, dir.join("valk")),
        settings_query: String::new(),
        review: Default::default(),
        settings_tab: SettingsTab::General,
        gpu_picker: Default::default(),
        wardrobe: Default::default(),
        discord_icon: community::discord_icon(&ctx),
        preview_26: false,
        heads: Heads::default(),
        #[cfg(windows)]
        ram: RamDraft::load(&dir.join("valk")),
        draft: session.cfg.clone(),
        scene: landscape::Brand,
        session,
        query: String::new(),
        follow: true,
        log_level: None,
        page: Page::Browse,
        settings_from: Page::Play,
        login_from: Page::Welcome,
        login_preview: None,
        confirm: None,
        preview: None,
        frame: 0,
        settle: 0,
        phase: 1.,
        clock: 0.,
        stats: statistics::Chart::default(),
    };
    (dir, ctx, app)
}

fn frame(ctx: &Context, app: &mut Desktop, events: Vec<Event>) -> PlatformOutput {
    frame_at(ctx, app, events, 1180., 740.)
}

fn frame_at(ctx: &Context, app: &mut Desktop, events: Vec<Event>, w: f32, h: f32) -> PlatformOutput {
    let mut input = RawInput { screen_rect: Some(box_at(0., 0., w, h)), events, ..Default::default() };
    account_menu::menu_keys(ctx, &mut input);
    ctx.run(
        input,
        |ctx| {
            CentralPanel::default()
                .frame(Frame::none())
                .show(ctx, |ui| {
                    app.header(ui, w);
                    if matches!(app.page, Page::Play | Page::Welcome | Page::SignIn | Page::Setup) {
                        app.landing(ui, w, h);
                    } else {
                        app.page(ui, w, h);
                    }
                    app.account_dismiss_layer(ui);
                });
        },
    ).platform_output
}

fn click(ctx: &Context, app: &mut Desktop, x: f32, y: f32) -> PlatformOutput {
    let pos = pos2(x, y);
    frame(ctx, app, vec![Event::PointerMoved(pos)]);
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(ctx, app, vec![button(true)]);
    frame(ctx, app, vec![button(false)])
}

fn keystroke(key: Key, modifiers: Modifiers) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

#[test]
fn account_keys_wrap_inside_the_menu_and_escape_returns_focus() {
    let (root, ctx, mut app) = setup();
    app.session.profiles.push(Profile { id: "local".into(), name: "Player".into(), expired: false });
    app.session.cfg.active_account_id = Some("local".into());
    app.go(Page::Play);
    frame(&ctx, &mut app, vec![]);
    let key = |app: &mut Desktop, key, mods| {
        frame(&ctx, app, vec![keystroke(key, mods)]);
        frame(&ctx, app, vec![]);
        ctx.memory(|m| m.focused())
    };
    let trigger = key(&mut app, Key::Tab, Modifiers::NONE).unwrap();
    let menu = Id::new("account-menu");
    for (k, mods, index) in [
        (Key::Enter, Modifiers::NONE, 0usize),
        (Key::ArrowUp, Modifiers::NONE, 5),
        (Key::Tab, Modifiers::NONE, 0),
        (Key::Tab, Modifiers::SHIFT, 5),
        (Key::ArrowDown, Modifiers::NONE, 0),
    ] {
        assert_eq!(key(&mut app, k, mods), Some(menu.with(index)), "{k:?}");
        assert!(ctx.memory(|m| m.is_popup_open(menu)));
        assert_eq!(app.page, Page::Play);
    }
    assert_eq!(key(&mut app, Key::Escape, Modifiers::NONE), Some(trigger));
    assert!(!ctx.memory(|m| m.any_popup_open()));
    key(&mut app, Key::Enter, Modifiers::NONE);
    key(&mut app, Key::Enter, Modifiers::NONE);
    assert_eq!(app.page, Page::Accounts);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn tab_reaches_all_mod_cards_without_a_mouse_at_minimum_size() {
    let (root, ctx, mut app) = setup();
    let mut cards = std::collections::HashSet::new();
    assert!(matches!(app.browse.results(), Cow::Borrowed(_)));
    let count = app.browse.results().len();
    frame_at(&ctx, &mut app, vec![], 840., 540.);
    for _ in 0..count+24 {
        frame_at(&ctx, &mut app, vec![keystroke(Key::Tab, Modifiers::NONE)], 840., 540.);
        if let Some(id) = ctx.memory(|m| m.focused())
            && let Some(r) = ctx.read_response(id)
            && r.rect.width() > 385. && r.rect.height() >= 48.
        {
            cards.insert(id);
            if cards.len() == count {
                for _ in 0..40 { frame_at(&ctx, &mut app, vec![], 840., 540.); }
                let last = ctx.read_response(id).unwrap();
                assert!(last.rect.bottom() <= 540., "{:?}", last.rect);
                break;
            }
        }
    }
    assert_eq!(cards.len(), count);
    fs::remove_dir_all(&root).unwrap();
}


#[test]
fn log_toolbar_selects_searches_copies_and_toggles_follow() {
    let (root,ctx,mut app)=setup();
    app.go(Page::Logs);
    app.phase=1.;
    app.session.logs.clear();
    app.session.record(Level::Info,"Running".into());
    app.session.record(Level::Warn,"Audio offline".into());
    app.session.record(Level::Warn,"Resource pack".into());
    app.session.record(Level::Error,"Audio failure".into());
    frame(&ctx,&mut app,vec![]);
    click(&ctx,&mut app,212.,170.);
    assert_eq!(app.log_level,Some(Level::Warn));
    frame(&ctx,&mut app,vec![keystroke(Key::K,Modifiers::CTRL)]);
    frame(&ctx,&mut app,vec![Event::Text("audio".into())]);
    assert_eq!(app.query,"audio");
    assert_eq!(click(&ctx,&mut app,900.,115.).copied_text,"Audio offline");
    click(&ctx,&mut app,345.,170.);
    assert_eq!(app.log_level,Some(Level::Error));
    assert_eq!(click(&ctx,&mut app,900.,115.).copied_text,"Audio failure");
    click(&ctx,&mut app,83.,170.);
    assert_eq!(app.log_level,None);
    assert!(app.follow);
    click(&ctx,&mut app,1080.,170.);
    assert!(!app.follow);
    fs::remove_dir_all(&root).unwrap();
}
#[test]
fn wardrobe_query_previews_without_equipping_and_clears() {
    let (root, ctx, mut app)=setup();
    app.go(Page::Wardrobe);
    app.phase=1.;
    frame(&ctx,&mut app,vec![]);
    let before=app.wardrobe.summary();
    frame(&ctx,&mut app,vec![keystroke(Key::K,Modifiers::CTRL)]);
    frame(&ctx,&mut app,vec![Event::Text("rose".into())]);
    assert_eq!(app.wardrobe.search,"rose");
    assert_eq!(app.wardrobe.summary(),before);
    click(&ctx,&mut app,1013.,116.);
    assert!(app.wardrobe.search.is_empty());
    frame(&ctx,&mut app,vec![Event::Text("koi".into())]);
    assert_eq!(app.wardrobe.search,"koi");
    assert_eq!(app.wardrobe.summary(),before);
    fs::remove_dir_all(&root).unwrap();
}
#[test]
fn search_is_icon_only_until_typing_and_advanced_sign_in_is_still_available() {
    let (root, ctx, mut app) = setup();
    app.go(Page::Settings);
    let mut render = |query: &str| {
        app.settings_query = query.into();
        let input = RawInput { screen_rect: Some(box_at(0., 0., 1180., 740.)), ..Default::default() };
        let output = ctx.run(input, |ctx| {
            CentralPanel::default().frame(Frame::none()).show(ctx, |ui| {
                app.settings_page(ui, 1180., 740.);
            });
        });
        output.shapes.into_iter().filter_map(|s| match s.shape {
            Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        }).collect::<Vec<_>>()
    };
    let empty = render("");
    for name in ["Launcher", "Minecraft", "Storage"] {
        assert!(empty.iter().any(|label| label == name));
    }
    for name in ["Account", "Azure client ID", "Search settings", "Ctrl K"] {
        assert!(!empty.iter().any(|label| label == name));
    }
    let filled = render("azure");
    assert!(filled.iter().any(|label| label == "Azure client ID"));
    assert!(filled.iter().any(|label| label == "azure"));
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn search_shortcuts_work_in_mods_settings_and_logs() {
    let (root, ctx, mut app) = setup();
    for (page, key) in [(Page::Browse, Key::K), (Page::Settings, Key::F), (Page::Logs, Key::K)] {
        app.go(page);
        frame(&ctx, &mut app, vec![]);
        frame(&ctx, &mut app, vec![keystroke(key, Modifiers::CTRL)]);
        frame(&ctx, &mut app, vec![Event::Text("abc".into())]);
        let query = match page {
            Page::Settings => &app.settings_query,
            Page::Browse => &app.browse.query,
            _ => &app.query,
        };
        assert_eq!(query, "abc", "{page:?}");
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn tab_from_search_reaches_clear_and_enter_resumes_typing() {
    let (root, ctx, mut app) = setup();
    app.browse.query = "fps".into();
    frame(&ctx, &mut app, vec![]);
    frame(&ctx, &mut app, vec![keystroke(Key::F, Modifiers::CTRL)]);
    frame(&ctx, &mut app, vec![keystroke(Key::Tab, Modifiers::NONE)]);
    frame(&ctx, &mut app, vec![keystroke(Key::Enter, Modifiers::NONE)]);
    assert!(app.browse.query.is_empty());
    frame(&ctx, &mut app, vec![Event::Text("cps".into())]);
    assert_eq!(app.browse.query, "cps");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn wardrobe_free_wear_and_outfits_are_local() {
    let (root, ctx, mut app) = setup();
    app.session.profiles.push(Profile { id: "local".into(), name: "Player".into(), expired: false });
    app.session.cfg.active_account_id = Some("local".into());
    app.session.cfg.animate_background = false;
    app.go(Page::Play);
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 446., 35.);
    assert_eq!(app.page, Page::Wardrobe);
    click(&ctx, &mut app, 982., 695.);
    assert_eq!(app.wardrobe.summary(), (1200, 0, 1));
    click(&ctx, &mut app, 70., 166.);
    // All begins with capes. Switch to Wings to add Seraph.
    click(&ctx, &mut app, 335., 166.);
    click(&ctx, &mut app, 304., 245.);
    assert_eq!(app.wardrobe.summary(), (1200, 0, 1));
    click(&ctx, &mut app, 982., 695.);
    assert_eq!(app.wardrobe.summary(), (1200, 0, 2));
    let shared=valkyria_ui::overlay_ui::wardrobe::SavedWardrobe::load(&app.session.game_root.join("valk")).unwrap();
    use valkyria_ui::overlay_ui::wardrobe::Item::{Seraph,Mochi};
    assert_eq!(shared.slots[0],[Some(Seraph),Some(Mochi),None]);
    assert_eq!(shared.credits,1200);
    click(&ctx, &mut app, 1116., 166.);
    assert_eq!(app.wardrobe.summary(), (1200, 1, 0));
    click(&ctx, &mut app, 1078., 166.);
    assert_eq!(app.wardrobe.summary(), (1200, 0, 2));
    click(&ctx, &mut app, 1100., 112.);
    assert_eq!(app.wardrobe.summary(), (1200, 0, 0));
    assert!(app.session.setup.is_none() && !app.session.launch_pending);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn minimum_window_keeps_both_editions_and_mod_switches_reachable() {
    let (root, ctx, mut app) = setup();
    app.session.profiles.push(Profile {
        id: "local".into(), name: "Player".into(), expired: false,
    });
    app.session.cfg.active_account_id = Some("local".into());
    app.session.cfg.animate_background = false;
    app.go(Page::Play);
    app.phase = 1.;
    let tap = |app: &mut Desktop, x, y| {
        let pos = pos2(x, y);
        frame_at(&ctx, app, vec![Event::PointerMoved(pos)], 840., 540.);
        for pressed in [true, false] {
            frame_at(&ctx, app, vec![Event::PointerButton {
                pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE,
            }], 840., 540.);
        }
    };
    tap(&mut app, 305., 475.);
    assert!(app.preview_26);
    tap(&mut app, 112., 475.);
    assert!(!app.preview_26 && !app.session.launch_pending);
    // The mod count on Play is the entry point even in compact windows.
    tap(&mut app, 184., 260.);
    assert_eq!(app.page, Page::Browse);
    tap(&mut app, 765., 165.);
    assert!(!app.browse.library.includes(ModId::Keystrokes));
    tap(&mut app, 765., 165.);
    assert!(app.browse.library.includes(ModId::Keystrokes));
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn theme_switch_preserves_pending_game_and_window_edits() {
    let (root, ctx, mut app) = setup();
    app.go(Page::Settings);
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 175., 223.);
    assert!(app.draft.start_maximized);
    click(&ctx, &mut app, 475., 605.);
    assert_eq!(app.session.cfg.theme, Theme::Light);
    assert!(!app.session.cfg.start_maximized && app.draft.start_maximized);
    for (x, tab) in [(448., SettingsTab::Game), (712., SettingsTab::Storage),
                     (183., SettingsTab::General)] {
        click(&ctx, &mut app, x, 112.);
        assert_eq!(app.settings_tab, tab);
    }
    click(&ctx, &mut app, 248., 687.);
    assert!(!app.draft.start_maximized);
    assert_eq!(LauncherConfig::load(&root).unwrap().theme, Theme::Light);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn settings_tabs_stay_clickable_beside_search_at_each_layout_size() {
    let (root, ctx, mut app) = setup();
    app.go(Page::Settings);
    app.phase = 1.;
    for (w, h, first, step, y) in [
        (840., 540., 122., 191., 103.),
        (1180., 740., 183., 265., 113.),
        (1910., 940., 483., 309., 113.),
    ] {
        app.settings_query = "RAM".into();
        frame_at(&ctx, &mut app, vec![], w, h);
        for (i, tab) in [SettingsTab::General, SettingsTab::Game, SettingsTab::Storage]
            .into_iter().enumerate()
        {
            let pos = pos2(first + i as f32 * step, y);
            frame_at(&ctx, &mut app, vec![Event::PointerMoved(pos)], w, h);
            for pressed in [true, false] {
                let event = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
                frame_at(&ctx, &mut app, vec![event], w, h);
            }
            assert_eq!(app.settings_tab, tab);
            assert!(app.settings_query.is_empty());
        }
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn small_launcher_switches_theme_without_scrolling() {
    let (root,ctx,mut app)=setup();
    app.go(Page::Settings);
    app.phase=1.;
    let pos=pos2(312.,501.);
    frame_at(&ctx,&mut app,vec![],840.,540.);
    frame_at(&ctx,&mut app,vec![Event::PointerMoved(pos)],840.,540.);
    for pressed in [true,false] {
        frame_at(&ctx,&mut app,vec![Event::PointerButton{pos,button:PointerButton::Primary,pressed,modifiers:Modifiers::NONE}],840.,540.);
    }
    assert_eq!(app.session.cfg.theme,Theme::Light);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn settings_actions_only_save_pending_edits_and_clear_feedback_on_edit() {
    let (root, ctx, mut app) = setup();
    app.go(Page::Settings);
    app.settings_query = "maximized".into();
    let saved = || ctx.data(|d| d.get_temp::<f64>(Id::new("settings-last-saved"))).is_some();
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 118., 687.);
    assert!(!saved());
    click(&ctx, &mut app, 1070., 223.);
    click(&ctx, &mut app, 118., 687.);
    assert!(LauncherConfig::load(&root).unwrap().start_maximized);
    assert!(saved());
    click(&ctx, &mut app, 1070., 223.);
    assert!(!saved());
    click(&ctx, &mut app, 248., 687.);
    assert!(app.draft.start_maximized && !saved());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn community_links_open_in_the_browser_without_launching_or_signing_in() {
    let (root, ctx, mut app) = setup();
    app.go(Page::Welcome);
    assert!(frame(&ctx, &mut app, vec![]).open_url.is_none());
    let discord = click(&ctx, &mut app, 80., 700.).open_url.unwrap();
    assert_eq!(discord.url, "https://discord.gg/valkyria");
    assert!(discord.new_tab && app.session.login.is_none());

    app.session.profiles.push(Profile {
        id: "preview".into(), name: "Player".into(), expired: false,
    });
    app.session.cfg.active_account_id = Some("preview".into());
    app.session.cfg.animate_background = false;
    app.go(Page::Play);
    app.phase = 1.;
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 974., 36.);
    frame(&ctx, &mut app, vec![]);
    assert_eq!(click(&ctx, &mut app, 888., 341.).open_url.unwrap().url, discord.url);
    assert!(click(&ctx, &mut app, 250., 525.).open_url.is_none());
    let chat = click(&ctx, &mut app, 110., 486.).open_url.unwrap();
    let site = click(&ctx, &mut app, 247., 486.).open_url.unwrap();
    assert_eq!(chat.url, discord.url);
    assert_eq!(site.url, "https://valk.ing/");
    assert!(site.new_tab && chat.new_tab && app.session.login.is_none());
    click(&ctx, &mut app, 974., 36.);
    frame(&ctx, &mut app, vec![]);
    assert_eq!(click(&ctx, &mut app, 888., 375.).open_url.unwrap().url, "https://valkclient.com/");
    assert!(!ctx.memory(|m| m.any_popup_open()));
    assert!(app.session.setup.is_none() && !app.session.launch_pending);
    assert_eq!(app.page, Page::Play);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn compact_links_are_separate_from_launch_and_version_selection() {
    let (root, ctx, mut app) = setup();
    app.session.profiles.push(Profile { id: "preview".into(), name: "Player".into(), expired: false });
    app.session.cfg.active_account_id = Some("preview".into());
    app.session.cfg.animate_background = false;
    app.go(Page::Play);
    app.phase = 1.;
    let tap = |app: &mut Desktop, x, y| {
        let pos = pos2(x, y);
        let button = |pressed| Event::PointerButton {
            pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE,
        };
        frame_at(&ctx, app, vec![Event::PointerMoved(pos)], 840., 540.);
        frame_at(&ctx, app, vec![button(true)], 840., 540.);
        frame_at(&ctx, app, vec![button(false)], 840., 540.).open_url
    };
    assert_eq!(tap(&mut app, 95., 366.).unwrap().url, community::DISCORD);
    assert_eq!(tap(&mut app, 245., 366.).unwrap().url, "https://valk.ing/");
    assert!(tap(&mut app, 302., 470.).is_none());
    assert!(app.preview_26);
    assert!(tap(&mut app, 108., 470.).is_none());
    assert!(!app.preview_26 && app.session.setup.is_none() && !app.session.launch_pending);
    app.session.launch_pending = true;
    frame_at(&ctx, &mut app, vec![], 840., 540.);
    assert!(tap(&mut app, 289., 315.).is_none());
    assert!(!app.session.launch_pending);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn home_shortcuts_follow_user_settings_without_launching() {
    let (root, ctx, mut app) = setup();
    app.session.profiles.push(Profile { id: "preview".into(), name: "Player".into(), expired: false });
    app.session.cfg.active_account_id = Some("preview".into());
    app.settings_query = "old query".into();
    app.go(Page::Play);
    app.phase = 1.;
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 110., 355.);
    assert_eq!(app.page, Page::Settings);
    assert_eq!(app.settings_tab, SettingsTab::Game);
    assert!(app.settings_query.is_empty());
    app.go(Page::Play);
    app.phase = 1.;
    app.browse.query = "old query".into();
    app.browse.filter = Filter::Pvp;
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 224., 355.);
    assert_eq!(app.page, Page::Browse);
    assert!(app.browse.query.is_empty() && app.browse.filter == Filter::All);
    app.go(Page::Play);
    app.phase = 1.;
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 150., 603.);
    assert_eq!(app.page, Page::Play);
    let records = root.join(".local/playtime");
    fs::create_dir_all(&records).unwrap();
    fs::write(records.join("session.json"), format!(r#"{{"start":{},"seconds":125}}"#, jiff::Timestamp::now().as_second() - 150)).unwrap();
    app.session.history = history::History::new(&root, false).0;
    for _ in 0..66 { frame(&ctx, &mut app, vec![]); }
    click(&ctx, &mut app, 150., 603.);
    assert_eq!(app.page, Page::Statistics);
    assert!(app.session.setup.is_none() && !app.session.launch_pending);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn header_shows_five_destinations_in_compact_and_full_layouts() {
    let (root, ctx, mut app) = setup();
    app.session.profiles.push(Profile { id: "local".into(), name: "Player".into(), expired: false });
    app.session.cfg.active_account_id = Some("local".into());
    app.go(Page::Play);
    for width in [840., 1180., 1910.] {
        let input = RawInput { screen_rect: Some(box_at(0., 0., width, 740.)), ..Default::default() };
        let output = ctx.run(input, |ctx| {
            CentralPanel::default().frame(Frame::none()).show(ctx, |ui| app.header(ui, width));
        });
        let labels: Vec<_> = output.shapes.iter().filter_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() != "Player" => Some(t.galley.text()),
            _ => None,
        }).collect();
        assert_eq!(labels, ["Play", "Wardrobe", "Stats", "Settings", "Logs"]);
        let bars: Vec<_> = output.shapes.iter().filter_map(|s| match &s.shape {
            Shape::Rect(r) if r.rect.height() == 44. && r.rect.width() > 120. => Some(r),
            _ => None,
        }).collect();
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[0].rect.y_range(), bars[1].rect.y_range());
        assert_eq!(bars[0].fill, bars[1].fill);
        assert_eq!(bars[0].stroke, bars[1].stroke);
        assert_eq!(bars[0].rounding, bars[1].rounding);
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn tabs_editions_and_launch_controls_work_with_a_signed_in_profile() {
    let (root, ctx, mut app) = setup();
    app.session.profiles.push(Profile {
        id: "preview".into(), name: "Player".into(), expired: false,
    });
    app.session.cfg.active_account_id = Some("preview".into());
    app.session.ready = true;
    app.session.cfg.animate_background = false;
    app.go(Page::Play);
    frame(&ctx, &mut app, vec![]);
    frame(&ctx, &mut app, vec![]);
    // The entire bar height remains clickable above and below the inset highlight.
    click(&ctx, &mut app, 446., 15.);
    assert_eq!(app.page, Page::Wardrobe);
    click(&ctx, &mut app, 351., 55.);
    assert_eq!(app.page, Page::Play);
    // Centers of the visible tabs at 1180 points with the Player profile.
    for (x, page) in [(446., Page::Wardrobe), (545., Page::Statistics),
                      (729., Page::Logs), (639., Page::Settings), (351., Page::Play)] {
        click(&ctx, &mut app, x, 35.);
        assert_eq!(app.page, page);
    }
    click(&ctx, &mut app, 974., 36.);
    assert!(ctx.memory(|m| m.is_popup_open(Id::new("account-menu"))));
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 880., 106.);
    assert_eq!(app.page, Page::Accounts);
    assert!(!ctx.memory(|m| m.any_popup_open()));
    click(&ctx, &mut app, 351., 35.);
    assert_eq!(app.page, Page::Play);
    app.phase = 1.;
    click(&ctx, &mut app, 314., 667.);
    assert!(app.preview_26);
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 183., 424.);
    assert!(!app.preview_26, "the preview button returns to 1.8.9");
    assert!(app.session.setup.is_none() && !app.session.launch_pending && app.session.notice.is_none());
    click(&ctx, &mut app, 314., 667.);
    assert!(app.preview_26);
    click(&ctx, &mut app, 134., 667.);
    assert!(!app.preview_26);
    click(&ctx, &mut app, 974., 36.);
    assert!(ctx.memory(|m| m.is_popup_open(Id::new("account-menu"))));
    click(&ctx, &mut app, 183., 424.);
    assert!(!ctx.memory(|m| m.is_popup_open(Id::new("account-menu"))));
    assert!(app.session.notice.is_none() && app.session.setup.is_none());
    click(&ctx, &mut app, 639., 35.);
    assert_eq!(app.page, Page::Settings);
    click(&ctx, &mut app, 448., 112.);
    assert_eq!(app.settings_tab, SettingsTab::Game);
    click(&ctx, &mut app, 351., 35.);
    assert_eq!(app.page, Page::Play);
    app.go(Page::Statistics);
    app.go(Page::Settings);
    click(&ctx, &mut app, 545., 35.);
    assert_eq!(app.page, Page::Statistics);
    app.go(Page::Play);
    app.phase = 1.;
    app.session.launch_pending = true;
    frame(&ctx, &mut app, vec![]);
    // Cancel sits just past the right edge of the launch button.
    click(&ctx, &mut app, 371., 424.);
    assert!(!app.session.launch_pending);
    assert_eq!(app.page, Page::Play);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn browse_clicks_remove_restore_and_confirm_bulk_actions() {
    let (root, ctx, mut app) = setup();
    let profile = root.join("valk/overlay_profiles.json");
    let mut store = OverlayStore::default();
    store.prefs.favorites.insert(ModId::Keystrokes);
    store.profile_mut().get_mut(ModId::Keystrokes).scale = 1.75;
    store
        .keybinds
        .mod_toggles
        .insert(ModId::Keystrokes, "KeyB".into());
    store.save_atomic(&profile).unwrap();
    let bytes = fs::read(&profile).unwrap();
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 457., 231.);
    assert!(!app.browse.library.includes(ModId::Keystrokes));
    let mut game = OverlayRuntime::load(&profile);
    assert!(
        game.store
            .profiles
            .values()
            .all(|p| !p.get(ModId::Keystrokes).enabled)
    );
    assert!(!ModCategory::Favorites.matches(ModId::Keystrokes, &game, ""));
    assert!(!game.available_binding(KeybindSlot::ModToggle(ModId::Keystrokes)));
    game.handle_mod_shortcut("KeyB", "", 1.);
    assert!(!game.is_mod_active(ModId::Keystrokes, ""));
    click(&ctx, &mut app, 111., 234.);
    assert_eq!(app.browse.results(), vec![ModId::Keystrokes]);
    click(&ctx, &mut app, 650., 231.);
    assert!(app.browse.library.includes(ModId::Keystrokes));
    let restored = OverlayRuntime::load(&profile);
    assert_eq!(restored.store.profile().get(ModId::Keystrokes).scale, 1.75);
    assert!(restored.is_mod_active(ModId::Keystrokes, ""));
    click(&ctx, &mut app, 130., 685.);
    assert_eq!(app.browse.confirm, Some(true));
    assert_eq!(app.browse.library.included_count(), ModId::ALL.len());
    click(&ctx, &mut app, 98., 683.);
    assert_eq!(app.browse.confirm, None);
    click(&ctx, &mut app, 130., 685.);
    click(&ctx, &mut app, 186., 683.);
    assert_eq!(app.browse.library.included_count(), 0);
    let game = OverlayRuntime::load(&profile);
    assert!(ModId::ALL.iter().all(|id| !game.is_mod_active(*id, "")));
    click(&ctx, &mut app, 136., 645.);
    click(&ctx, &mut app, 186., 683.);
    assert_eq!(app.browse.library.included_count(), ModId::ALL.len());
    assert_eq!(fs::read(&profile).unwrap(), bytes);
    fs::remove_dir_all(&root).unwrap();
}
#[test]
fn search_padding_focuses_input_and_clear_preserves_focus() {
    let (root, ctx, mut app) = setup();
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 880., 120.);
    frame(&ctx, &mut app, vec![Event::Text("cps".into())]);
    assert_eq!(app.browse.query, "cps");
    click(&ctx, &mut app, 1114., 121.);
    assert!(app.browse.query.is_empty());
    frame(&ctx, &mut app, vec![Event::Text("fps".into())]);
    assert_eq!(app.browse.query, "fps");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn filters_and_search_and_theme_persistence() {
    let (root, ctx, mut app) = setup();
    for (f, n) in [
        (Filter::Hud, 26),
        (Filter::Pvp, 23),
        (Filter::Visuals, 26),
        (Filter::Qol, 25),
    ] {
        app.browse.filter = f;
        let results = app.browse.results();
        assert_eq!(results.len(), n);
        assert_eq!(results.contains(&ModId::KillEffects), matches!(f, Filter::Pvp | Filter::Visuals));
        assert_eq!(results.contains(&ModId::LookBack), matches!(f, Filter::Visuals | Filter::Qol));
        assert_eq!(results.contains(&ModId::NowPlaying), matches!(f, Filter::Hud | Filter::Qol));
        for id in ModId::ALL.into_iter().filter(|id| id.is_readout()) {
            let combat = matches!(id,ModId::HealthHud|ModId::Speed|ModId::Saturation);
            assert_eq!(results.contains(&id),matches!(f,Filter::Hud|Filter::Qol) || (combat && matches!(f,Filter::Pvp)));
        }
    }
    app.browse.filter = Filter::All;
    click(&ctx, &mut app, 975., 120.);
    frame(&ctx, &mut app, vec![Event::Text("ЯРКОСТЬ".into())]);
    assert!(app.browse.results().contains(&ModId::Fullbright));
    assert!(!app.browse.results().contains(&ModId::Fps));
    assert!(app.browse.escape());
    app.settings_tab = SettingsTab::General;
    app.go(Page::Settings);
    frame(&ctx, &mut app, vec![]);
    for (x, theme) in [((465., 605.), Theme::Light), ((178.,605.),Theme::Black)] {
        click(&ctx, &mut app, x.0, x.1);
        assert_eq!(app.session.cfg.theme, theme);
        assert_eq!(LauncherConfig::load(&root).unwrap().theme, theme);
        assert_eq!(theme::current(&ctx), theme);
    }
    fs::remove_dir_all(&root).unwrap();
}
#[cfg(windows)]
#[test]
fn ram_entry_save_revert_and_auto_use_the_game_directory() {
    use valkyria_launcher::ram::Limit;
    let (root, ctx, mut app) = setup();
    app.go(Page::Settings);
    app.settings_query = "RAM".into();
    frame(&ctx, &mut app, vec![]);
    let starter = Limit::parse("4").unwrap_or_default();
    assert_eq!(app.ram.edit_value().as_str(), starter.input());
    click(&ctx, &mut app, 960., 215.);
    frame(&ctx, &mut app, vec![keystroke(Key::A, Modifiers::COMMAND)]);
    frame(&ctx, &mut app, vec![Event::Text("1.5".into())]);
    assert_eq!(app.ram.edit_value().as_str(), "1.5");
    let dir = root.join("valk");
    assert_eq!(Limit::load(&dir).unwrap(), starter);
    click(&ctx, &mut app, 118., 687.);
    assert_eq!(Limit::load(&dir).unwrap().input(), "1.5");
    *app.ram.edit_value() = "0".into();
    click(&ctx, &mut app, 118., 687.);
    assert_eq!(Limit::load(&dir).unwrap().input(), "1.5");
    click(&ctx, &mut app, 248., 687.);
    assert_eq!(app.ram.edit_value().as_str(), "1.5");
    click(&ctx, &mut app, 1085., 215.);
    click(&ctx, &mut app, 118., 687.);
    assert_eq!(Limit::load(&dir).unwrap(), Limit::default());
    assert!(!app.session.cfg.low_memory_mode);
    Limit::parse("1.25").unwrap().save(&dir).unwrap();
    app.go(Page::Play);
    app.go(Page::Settings);
    assert_eq!(app.ram.edit_value().as_str(), "1.25");
    fs::remove_dir_all(&root).unwrap();
}
#[test]
fn sign_in_cancel_returns_to_the_account_picker_or_welcome() {
    let (root, ctx, mut app) = setup();
    app.session.profiles.push(Profile {
        id: "preview".into(), name: "Player".into(), expired: true,
    });
    for origin in [Page::Accounts, Page::Welcome] {
        app.go(origin);
        app.go(Page::SignIn);
        app.phase = 1.;
        app.login_preview = Some("DeviceCode");
        app.preview = Some(root.clone());
        app.session.launch_pending = true;
        frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, 873., 600.);
        assert_eq!(app.page, origin);
        assert!(!app.session.launch_pending);
        assert!(app.session.active().is_none());
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn startup_and_logs_preferences_save_and_discard_independently() {
    let (root, ctx, mut app) = setup();
    app.go(Page::Settings);
    for (query, key) in [("maximized", 0), ("open logs", 1)] {
        app.settings_query = query.into();
        frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, 1070., 223.);
        assert_eq!(app.draft.start_maximized, key == 0);
        assert_eq!(app.draft.open_logs_on_launch, key == 1);
        click(&ctx, &mut app, 248., 687.);
        assert!(!app.draft.start_maximized && !app.draft.open_logs_on_launch);
    }
    click(&ctx, &mut app, 1070., 223.);
    click(&ctx, &mut app, 118., 687.);
    let saved = LauncherConfig::load(&root).unwrap();
    assert!(saved.open_logs_on_launch && !saved.start_maximized && !saved.minimize_on_launch);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn discord_is_opt_in_and_hypixel_requires_separate_consent() {
    let (root, ctx, mut app) = setup();
    app.go(Page::Settings);
    app.settings_query = "discord".into();
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 1070., 286.);
    assert!(!app.draft.discord_hypixel && !app.draft.discord_rpc);
    click(&ctx, &mut app, 1070., 223.);
    assert!(app.draft.discord_rpc && !app.draft.discord_hypixel);
    click(&ctx, &mut app, 1070., 286.);
    assert!(app.draft.discord_hypixel && !app.session.cfg.discord_rpc);
    click(&ctx, &mut app, 118., 687.);
    let saved = LauncherConfig::load(&root).unwrap();
    assert!(saved.discord_rpc && saved.discord_hypixel);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn minimize_on_launch_is_opt_in_and_resettable() {
    let (root, ctx, mut app) = setup();
    app.go(Page::Settings);
    app.settings_query = "minimize".into();
    assert!(!app.session.cfg.minimize_on_launch);
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 1070., 223.);
    assert!(app.draft.minimize_on_launch);
    assert!(!app.session.cfg.minimize_on_launch);
    click(&ctx, &mut app, 118., 687.);
    assert!(LauncherConfig::load(&root).unwrap().minimize_on_launch);
    click(&ctx, &mut app, 1090., 230.);
    assert!(!app.draft.minimize_on_launch);
    click(&ctx, &mut app, 118., 687.);
    assert!(!LauncherConfig::load(&root).unwrap().minimize_on_launch);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn distant_terrain_is_opt_in_and_resettable() {
    let (root, ctx, mut app) = setup();
    app.go(Page::Settings);
    app.settings_query = "distant".into();
    frame(&ctx, &mut app, vec![]);
    assert!(!app.draft.distant_terrain);
    for enabled in [true, false] {
        click(&ctx, &mut app, 1070., 223.);
        assert_eq!(app.draft.distant_terrain, enabled);
        click(&ctx, &mut app, 118., 687.);
        let saved = LauncherConfig::load(&root).unwrap();
        assert_eq!(saved.distant_terrain, enabled);
        assert!(!saved.weak_gpu_mode && !saved.fast_block_filtering);
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn fast_filter_is_opt_in_and_independent_of_lightweight_mode() {
    let (root, ctx, mut app) = setup();
    app.go(Page::Settings);
    app.settings_query = "filtering".into();
    frame(&ctx, &mut app, vec![]);
    assert!(!app.draft.fast_block_filtering);
    for enabled in [true, false] {
        click(&ctx, &mut app, 1070., 223.);
        assert_eq!(app.draft.fast_block_filtering, enabled);
        click(&ctx, &mut app, 118., 687.);
        let saved = LauncherConfig::load(&root).unwrap();
        assert_eq!(saved.fast_block_filtering, enabled);
        assert!(!saved.weak_gpu_mode);
        assert_eq!(saved.fullscreen_world_height, 0);
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn fullscreen_resolution_can_be_saved_independently() {
    let (root, ctx, mut app) = setup();
    app.go(Page::Settings);
    app.settings_query = "F11".into();
    frame(&ctx, &mut app, vec![]);
    assert_eq!(app.draft.fullscreen_world_height, 0);
    app.draft.fullscreen_world_height = 900;
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 118., 687.);
    let saved = LauncherConfig::load(&root).unwrap();
    assert_eq!(saved.fullscreen_world_height, 900);
    assert!(saved.vulkan_gpu.is_empty() && !saved.weak_gpu_mode);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn weak_gpu_search_and_save_leave_adapter_and_memory_settings_alone() {
    let (root, ctx, mut app) = setup();
    app.go(Page::Settings);
    app.settings_query = "UMA".into();
    frame(&ctx, &mut app, vec![]);
    assert!(!app.draft.weak_gpu_mode);
    for enabled in [true, false] {
        click(&ctx, &mut app, 1070., 223.);
        assert_eq!(app.draft.weak_gpu_mode, enabled);
        assert_ne!(app.session.cfg.weak_gpu_mode, enabled);
        click(&ctx, &mut app, 118., 687.);
        let saved = LauncherConfig::load(&root).unwrap();
        assert_eq!(saved.weak_gpu_mode, enabled);
        assert!(!saved.low_memory_mode);
        assert!(saved.vulkan_gpu.is_empty());
    }
    fs::remove_dir_all(&root).unwrap();
}

#[cfg(windows)]
#[test]
fn renderer_picker_saves_directx_without_losing_vulkan_selection() {
    let (root, ctx, mut app) = setup();
    app.go(Page::Settings);
    app.settings_query = "renderer".into();
    app.draft.vulkan_gpu = "selected-card".into();
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 970., 230.);
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 950., 329.);
    assert_eq!(app.draft.game_renderer, GameRenderer::Dx12);
    assert_eq!(app.session.cfg.game_renderer, GameRenderer::VulkanFast);
    click(&ctx, &mut app, 118., 687.);
    let cfg = LauncherConfig::load(&root).unwrap();
    assert_eq!(cfg.game_renderer, GameRenderer::Dx12);
    assert_eq!(cfg.vulkan_gpu, "selected-card");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn gpu_picker_saves_the_adapter_and_can_return_to_auto() {
    let (root, ctx, mut app) = setup();
    app.go(Page::Settings);
    app.settings_tab = SettingsTab::Game;
    app.settings_query = "adapter".into();
    app.gpu_picker = gpu_picker::Picker::Ready(vec![
        valkyria_core::gpu::Adapter {
            id: "nvidia".into(), name: "NVIDIA GeForce RTX 5080".into(), integrated: false,
        },
        valkyria_core::gpu::Adapter {
            id: "amd".into(), name: "AMD Radeon(TM) Graphics".into(), integrated: true,
        },
    ]);
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 970., 230.);
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 950., 329.);
    assert_eq!(app.draft.vulkan_gpu, "amd");
    assert!(app.session.cfg.vulkan_gpu.is_empty());
    click(&ctx, &mut app, 118., 687.);
    assert_eq!(LauncherConfig::load(&root).unwrap().vulkan_gpu, "amd");
    click(&ctx, &mut app, 970., 230.);
    frame(&ctx, &mut app, vec![]);
    click(&ctx, &mut app, 950., 262.);
    assert!(app.draft.vulkan_gpu.is_empty());
    click(&ctx, &mut app, 118., 687.);
    assert!(LauncherConfig::load(&root).unwrap().vulkan_gpu.is_empty());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn simultaneous_windows_merge_edits_and_broken_files_are_not_overwritten() {
    let (root, _, mut app) = setup();
    let mut other = ModLibrary::default();
    other.update(&app.browse.dir, &[ModId::Zoom], true).unwrap();
    app.browse.change(&[ModId::Cps], true);
    assert_eq!(app.browse.library.included_count(), ModId::ALL.len() - 2);
    let file = app.browse.dir.join(ModLibrary::FILE);
    fs::write(&file, b"{broken").unwrap();
    app.browse.change(&ModId::ALL, false);
    assert!(app.browse.error.is_some());
    assert_eq!(fs::read(&file).unwrap(), b"{broken");
    fs::remove_dir_all(&root).unwrap();
}
