//! Offline screenshot and animation capture. Preview options are read once per process.
use super::*;

type Shot = (Page, &'static str, f32);

#[derive(Default)]
pub(super) struct Plan {
    pub(super) pages: Vec<Shot>,
    pub(super) recording: bool,
    pub(super) tour: bool,
    pub(super) settings_clip: bool,
    pub(super) version_clip: bool,
    pub(super) wardrobe_clip: bool,
    pub(super) welcome_clip: bool,
    pub(super) legal_demo: bool,
    pub(super) pen_demo: bool,
    pub(super) language_clip: bool,
    workspace: bool,
    cards_demo: bool,
    fitting: bool,
    limit: usize,
}

impl Plan {
    pub(super) fn get(enabled: bool) -> &'static Self {
        static LIVE: std::sync::LazyLock<Plan> = std::sync::LazyLock::new(Plan::default);
        static PREVIEW: std::sync::LazyLock<Plan> = std::sync::LazyLock::new(Plan::from_env);
        if enabled { &PREVIEW } else { &LIVE }
    }

    fn from_env() -> Self {
        let flag = |name| std::env::var_os(name).is_some();
        let workspace = flag("VALK_PREVIEW_WORKSPACE");
        let cards_demo = flag("VALK_PREVIEW_CARDS");
        let fitting = flag("VALK_WARDROBE_PREVIEW");
        let legal_demo = flag("VALK_PREVIEW_LEGAL");
        let pen_demo = legal_demo && flag("VALK_PREVIEW_PEN");
        let language_clip = flag("VALK_LANGUAGE_CLIP");
        let wardrobe_clip = flag("VALK_WARDROBE_TABS_CLIP");
        let version_clip = flag("VALK_VERSIONS_CLIP");
        let settings_clip = flag("VALK_SETTINGS_CLIP");
        let tour = flag("VALK_SIGN_IN_TOUR");
        let snow_clip = version_clip || settings_clip || flag("VALK_WINTER_CLIP");
        let welcome_clip = flag("VALK_WELCOME_CLIP");
        let recording = tour || welcome_clip || wardrobe_clip || snow_clip || flag("VALK_GREETING_CLIP");
        let pages = if cards_demo {
            CARD_PAGES.to_vec()
        } else if workspace {
            WORKSPACE_PAGES.to_vec()
        } else if flag("VALK_WELCOME_ROTATION") {
            ROTATION_PREVIEW.to_vec()
        } else if flag("VALK_MONO_PREVIEW") {
            NEUTRAL.to_vec()
        } else if fitting {
            CLOSET.to_vec()
        } else if pen_demo {
            legal::GREETINGS
                .iter()
                .map(|&word| (Page::Welcome, word, 0.))
                .collect()
        } else if legal_demo {
            DOCS.to_vec()
        } else if flag("VALK_PREVIEW_MINIMAL") {
            MINIMAL.to_vec()
        } else if flag("VALK_PREVIEW_HOME_STATS") {
            REVIEW.to_vec()
        } else if flag("VALK_SITE_CATALOG") {
            SITE_PAGES.to_vec()
        } else {
            PAGES.to_vec()
        };
        let limit = if tour {
            420
        } else if wardrobe_clip {
            270
        } else if snow_clip {
            300
        } else if recording {
            180
        } else {
            pages.len()
        };
        Self {
            pages,
            recording,
            tour,
            settings_clip,
            version_clip,
            wardrobe_clip,
            welcome_clip,
            legal_demo,
            pen_demo,
            language_clip,
            workspace,
            cards_demo,
            fitting,
            limit,
        }
    }
}

fn preview_player(session: &mut Session) {
    session.profiles = vec![Profile {
        id: "preview".into(),
        name: "Player".into(),
        expired: false,
    }];
    session.cfg.active_account_id = Some("preview".into());
    session.ready = true;
}

impl Desktop {
    pub(super) fn capture(&mut self, ctx: &Context, plan: &Plan) -> bool {
        let Some(dir) = self.preview.as_deref() else {
            return true;
        };
        if plan.welcome_clip {
            self.session.cfg.theme = Theme::Black;
        }
        if (plan.recording && !plan.welcome_clip && !plan.tour && self.frame == 0)
            || (plan.tour && self.frame == 195)
        {
            self.page = Page::Play;
            preview_player(&mut self.session);
        }
        if self.frame >= plan.limit {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return false;
        }
        if let Some(image) = ctx.input(|i| {
            i.events.iter().find_map(|e| {
                if let Event::Screenshot { image, .. } = e {
                    Some(image.clone())
                } else {
                    None
                }
            })
        }) {
            let bytes: Vec<_> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
            let file = if plan.recording {
                dir.join(format!("frame-{:03}.png", self.frame))
            } else {
                dir.join(format!("{}.png", plan.pages[self.frame].1))
            };
            let _ = image::save_buffer(
                file,
                &bytes,
                image.width() as u32,
                image.height() as u32,
                image::ColorType::Rgba8,
            );
            self.frame += 1;
            if self.frame >= plan.limit {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                return false;
            }
            if !plan.recording {
                self.page = plan.pages[self.frame].0;
                let name = plan.pages[self.frame].1;
                if plan.fitting || plan.cards_demo {
                    self.wardrobe.sample(name);
                    if plan.cards_demo && name == "Groups" {
                        self.wardrobe.search = "rose".into();
                    }
                }
                if plan.workspace {
                    self.browse.preview_scrolled = name == "Scrolled";
                    if name == "SearchCosmetics" {
                        self.wardrobe.search = "rose".into();
                    }
                }
                self.login_preview = (self.page == Page::SignIn).then_some(name);
                if let Some(profile) = self.session.profiles.first_mut() {
                    profile.expired = name.ends_with("Expired");
                }
                self.session.launch_pending = name == "Launching";
                self.preview_26 = matches!(name, "ComingSoon" | "MatchHarborPreview");
                if plan.workspace && self.page == Page::Logs {
                    self.session.logs.clear();
                    self.session.log("Signed in".into());
                    self.log_level = (name == "Warnings").then_some(Level::Warn);
                    if name != "Quiet" {
                        self.session
                            .record(Level::Info, "Checking Minecraft 1.8.9 files".into());
                        self.session.record(
                            Level::Warn,
                            "Resource pack skipped because its metadata is missing.".into(),
                        );
                        self.session
                            .record(Level::Info, "Minecraft 1.8.9 files verified".into());
                        self.session
                            .record(Level::Info, "Starting VALKYRIA Muninn 1.8.9".into());
                        self.session.record(Level::Error, "Connection timed out".into());
                    }
                }
                if name.ends_with("AccountMenu") {
                    ctx.memory_mut(|m| m.open_popup(Id::new("account-menu")));
                } else {
                    ctx.memory_mut(|m| m.close_popup());
                }
                if self.page == Page::Settings {
                    self.settings_from = Page::Statistics;
                    self.settings_tab = if name.ends_with("GameSettings") {
                        settings::SettingsTab::Game
                    } else if name.ends_with("Storage") {
                        settings::SettingsTab::Storage
                    } else {
                        settings::SettingsTab::General
                    };
                }
                if self.page == Page::Statistics {
                    self.stats.select_range(match name {
                        "BlackWeek" => 7,
                        "BlackMonth" => 30,
                        "BlackQuarter" => 90,
                        _ => 14,
                    });
                }
                self.session.cfg.theme = if name.starts_with("Light") {
                    Theme::Light
                } else {
                    Theme::Black
                };
                if self.page == Page::Settings {
                    self.draft = self.session.cfg.clone();
                    if name == "BlackMintPending" {
                        self.draft.start_maximized = !self.session.cfg.start_maximized;
                    }
                }
                if name == "WinterBrowse" {
                    self.browse.filter_all();
                }
                if name == "LightRemoved" {
                    self.browse.preview_removed();
                }
            }
            if self.page == Page::Play || (!plan.recording && plan.pages[self.frame].1 == "Returning") {
                preview_player(&mut self.session);
            }
            self.settle = 0;
        }
        // Allow the device picker to settle before capturing the Settings page.
        if self.page == Page::Settings
            && !plan.recording
            && self.session.started.elapsed() < Duration::from_secs(8)
            && matches!(self.gpu_picker, gpu_picker::Picker::Loading(_))
        {
            self.settle = 0;
        }
        self.settle += 1;
        if self.settle == if plan.recording && self.frame > 0 { 2 } else { 8 } {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot);
        }
        ctx.request_repaint();
        true
    }
}

const PAGES: &[Shot] = &[
    (Page::Welcome, "Welcome", 0.92),
    (Page::Welcome, "BlackWelcome", 1.3),
    (Page::Welcome, "LightWelcome", 1.3),
    (Page::SignIn, "SignIn", 0.),
    (Page::Play, "Play", 1.20),
    (Page::Setup, "Setup", 0.),
    (Page::Accounts, "Accounts", 0.),
    (Page::Settings, "Settings", 0.),
    (Page::Logs, "Logs", 0.),
    (Page::Statistics, "Statistics", 0.),
    (Page::Play, "Standing", 4.835),
    (Page::Play, "Idle", 6.),
    (Page::Browse, "Browse", 0.),
    (Page::Browse, "BlackBrowse", 0.),
    (Page::Settings, "BlackSettings", 0.),
    (Page::Play, "BlackHome", 1.3),
    (Page::Browse, "LightBrowse", 0.),
    (Page::Play, "LightHome", 1.3),
    (Page::Settings, "LightSettings", 0.),
    (Page::Statistics, "LightStats", 0.),
    (Page::Logs, "LightLogs", 0.),
    (Page::Accounts, "LightAccounts", 0.),
    (Page::Browse, "LightRemoved", 0.),
    (Page::SignIn, "LightSignIn", 0.),
    (Page::Setup, "LightSetup", 0.),
    (Page::Play, "WinterHome", 1.2),
    (Page::Settings, "WinterSettings", 0.),
    (Page::Browse, "WinterBrowse", 0.),
    (Page::Play, "BlackHolidayDry", 1.2),
    (Page::Play, "LightHoliday", 1.2),
    (Page::Play, "BlackRooftopSnow", 1.2),
    (Page::Play, "RooftopDry", 1.2),
    (Page::Play, "MatchLakeNight", 5.),
    (Page::Play, "NightHome", 5.),
    (Page::Play, "RooftopNight", 5.),
    (Page::Settings, "NightSettings", 0.),
    (Page::Play, "MatchCastle", 5.),
    (Page::Play, "MatchLake", 5.),
    (Page::Play, "MatchSakura", 5.),
    (Page::Play, "MatchHarbor", 5.),
    (Page::Play, "MatchDunes", 5.),
    (Page::Play, "MatchFarm", 5.),
    (Page::Play, "MatchHeartwood", 5.),
];

const SITE_PAGES: &[Shot] = &[
    (Page::Welcome, "Welcome", 1.2),
    (Page::Play, "Play", 5.),
    (Page::Play, "LightPlay", 5.),
    (Page::Browse, "Browse", 0.),
    (Page::Browse, "LightBrowse", 0.),
    (Page::Settings, "Settings", 0.),
    (Page::Settings, "LightSettings", 0.),
    (Page::Statistics, "Statistics", 0.),
    (Page::Statistics, "LightStats", 0.),
];

const REVIEW: &[Shot] = &[
    (Page::Welcome, "Welcome", 1.2),
    (Page::Play, "BlackNightHome", 5.),
    (Page::Statistics, "BlackStatistics", 0.),
    (Page::Statistics, "BlackWeek", 0.),
    (Page::Statistics, "BlackMonth", 0.),
    (Page::Statistics, "BlackQuarter", 0.),
    (Page::Settings, "BlackGameSettings", 0.),
    (Page::Settings, "LightGameSettings", 0.),
    (Page::Play, "Play", 1.2),
    (Page::Statistics, "Statistics", 0.),
    (Page::Play, "LightHome", 5.),
    (Page::Statistics, "LightStats", 0.),
];

const MINIMAL: &[Shot] = &[
    (Page::Welcome, "Welcome", 1.2),
    (Page::Play, "BlackNightHome", 5.),
    (Page::Play, "Play", 1.2),
    (Page::Play, "BlackHome", 1.2),
    (Page::Play, "EndHome", 26.4),
    (Page::Play, "BlackMatchFarm", 2.3),
    (Page::Play, "LightMatchFarm", 2.3),
    (Page::Settings, "LightInkSettings", 1.2),
    (Page::Accounts, "LightAccounts", 1.2),
    (Page::Browse, "LightMods", 1.2),
    (Page::Logs, "LightLogs", 1.2),
    (Page::Statistics, "LightStats", 1.2),
    (Page::Play, "BlackOnBlack", 1.2),
    (Page::Browse, "BlackMods", 0.),
    (Page::Statistics, "BlackStats", 0.),
    (Page::Play, "LightHome", 1.2),
    (Page::Browse, "Browse", 0.),
    (Page::Statistics, "Statistics", 0.),
    (Page::Settings, "Settings", 0.),
    (Page::Settings, "BlackGameSettings", 0.),
    (Page::Logs, "Logs", 0.),
    (Page::Accounts, "Accounts", 0.),
    (Page::Play, "MatchSakura", 1.2),
    (Page::Play, "Standing", 4.835),
    (Page::Play, "MatchHarbor", 4.835),
    (Page::Play, "Launching", 1.2),
    (Page::Play, "ComingSoon", 1.2),
    (Page::Play, "AccountMenu", 1.2),
    (Page::Settings, "BlackMintStorage", 0.),
    (Page::Play, "MatchHarborPreview", 4.835),
    (Page::Play, "MatchFarm", 2.3),
    (Page::Play, "MatchFarmGlow", 1.65),
    (Page::Play, "AlpineAvatar", 5.),
    (Page::Play, "AlpineGreeting", 0.),
    (Page::Play, "AlpineWave", 1.2),
    (Page::Play, "BlackAlpineAvatar", 5.),
    (Page::Play, "LightAlpineAvatar", 5.),
    (Page::Settings, "BlackMintPending", 0.),
    (Page::Settings, "LightSkyStorage", 0.),
    (Page::Settings, "VioletStorage", 0.),
    (Page::Welcome, "BlackWelcome", 1.2),
    (Page::Welcome, "LightWelcome", 1.2),
    (Page::SignIn, "BlackDeviceCode", 1.2),
    (Page::SignIn, "BlackBrowser", 1.2),
    (Page::SignIn, "BlackRefresh", 1.2),
    (Page::SignIn, "BlackChecking", 1.2),
    (Page::SignIn, "BlackRelogin", 1.2),
    (Page::SignIn, "LightDeviceCode", 1.2),
    (Page::Accounts, "BlackExpired", 1.2),
    (Page::Play, "BlackHomeReturn", 1.2),
    (Page::Settings, "WorldSettings", 1.2),
    (Page::Settings, "BlackSettings", 1.2),
    (Page::Settings, "BlackStorage", 1.2),
    (Page::Settings, "LightSettings", 1.2),
    (Page::Play, "WorldNight", 1.2),
    (Page::Settings, "BlackAppearance", 1.2),
    (Page::Settings, "CustomAppearance", 1.2),
    (Page::Settings, "LightAppearance", 1.2),
];

const DOCS: &[Shot] = &[
    (Page::Welcome, "Hello", 0.),
    (Page::Welcome, "Language", 0.),
    (Page::Welcome, "LanguageRu", 0.),
    (Page::Welcome, "Terms", 0.),
    (Page::Welcome, "PrivacyRu", 0.),
    (Page::Welcome, "EULA", 0.),
    (Page::Welcome, "EULARu", 0.),
    (Page::Welcome, "LanguageEs", 0.),
    (Page::Welcome, "TermsEs", 0.),
    (Page::Welcome, "LightPrivacyFr", 0.),
    (Page::Welcome, "TermsDe", 0.),
    (Page::Welcome, "EulaPt", 0.),
    (Page::Welcome, "TermsIt", 0.),
    (Page::Welcome, "PrivacyPl", 0.),
    (Page::Welcome, "EulaUk", 0.),
    (Page::Welcome, "Reader", 0.),
    (Page::Welcome, "LargeText", 0.),
    (Page::Welcome, "Search", 0.),
    (Page::Welcome, "LightLanguage", 0.),
    (Page::Welcome, "ReaderRu", 0.),
    (Page::Welcome, "LightReaderRu", 0.),
];

const CLOSET: &[Shot] = &[
    (Page::Welcome, "Welcome", 0.),
    (Page::Play, "Home", 4.),
    (Page::Wardrobe, "Wardrobe", 1.3),
    (Page::Wardrobe, "BlackOutfit", 2.4),
    (Page::Wardrobe, "LightWardrobe", 3.),
    (Page::Wardrobe, "Back", 1.8),
    (Page::Wardrobe, "Koi", 2.7),
    (Page::Wardrobe, "Lotus", 2.3),
];

const NEUTRAL: &[Shot] = &[
    (Page::Welcome, "Welcome", 0.),
    (Page::Play, "Home", 1.3),
    (Page::Settings, "Appearance", 0.),
    (Page::Settings, "General", 0.),
    (Page::Play, "LightHome", 1.),
    (Page::Settings, "LightAppearance", 0.),
    (Page::Wardrobe, "Wardrobe", 1.3),
    (Page::Browse, "Browse", 0.),
    (Page::Accounts, "Accounts", 0.),
    (Page::Play, "ComingSoon", 0.6),
];

const ROTATION_PREVIEW: &[Shot] = &[
    (Page::Welcome, "Welcome", 0.),
    (Page::Welcome, "Fade", 11.3),
    (Page::Welcome, "Second", 12.),
    (Page::Welcome, "Third", 24.),
    (Page::Welcome, "Fourth", 36.),
    (Page::Welcome, "Fifth", 48.),
    (Page::Welcome, "Sixth", 60.),
    (Page::Welcome, "Seventh", 72.),
    (Page::Welcome, "LightWelcome", 84.),
    (Page::SignIn, "DeviceCode", 85.),
    (Page::Welcome, "Returning", 24.),
    (Page::SignIn, "LightDeviceCode", 24.),
    (Page::SignIn, "BlackDeviceCode", 24.),
    (Page::SignIn, "BlackBrowser", 12.),
    (Page::SignIn, "BlackChecking", 48.),
    (Page::SignIn, "BlackRelogin", 60.),
];

const WORKSPACE_PAGES: &[Shot] = &[
    (Page::Welcome, "Welcome", 0.),
    (Page::Play, "Play", 1.2),
    (Page::Play, "AccountMenu", 1.2),
    (Page::Accounts, "ProfileAccountMenu", 1.2),
    (Page::Settings, "Settings", 1.2),
    (Page::Settings, "EndSettings", 26.4),
    (Page::Statistics, "Stats", 1.2),
    (Page::Statistics, "EndStats", 26.4),
    (Page::Statistics, "LightStats", 1.2),
    (Page::Settings, "LightGameSettings", 1.2),
    (Page::Settings, "GameSettings", 1.2),
    (Page::Logs, "Quiet", 1.2),
    (Page::Logs, "Logs", 1.2),
    (Page::Logs, "Warnings", 1.2),
    (Page::Logs, "LightLogs", 1.2),
    (Page::Settings, "LightSettings", 1.2),
    (Page::Settings, "LightAccountMenu", 1.2),
    (Page::Browse, "Mods", 1.2),
    (Page::Browse, "LightMods", 1.2),
    (Page::Wardrobe, "Wardrobe", 1.2),
    (Page::Wardrobe, "LightWardrobe", 1.2),
    (Page::Browse, "Scrolled", 1.2),
    (Page::Wardrobe, "SearchCosmetics", 1.2),
];

const CARD_PAGES: &[Shot] = &[
    (Page::Welcome, "Welcome", 0.),
    (Page::Play, "Play", 1.),
    (Page::Wardrobe, "All", 1.25),
    (Page::Wardrobe, "Capes", 1.25),
    (Page::Wardrobe, "Wings", 1.25),
    (Page::Wardrobe, "Gear", 1.25),
    (Page::Wardrobe, "Hats", 1.25),
    (Page::Wardrobe, "LightWings", 1.25),
    (Page::Wardrobe, "Roses", 1.25),
    (Page::Wardrobe, "LightAll", 1.25),
    (Page::Wardrobe, "Groups", 1.25),
];
