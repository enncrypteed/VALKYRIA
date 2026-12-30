//! In-memory title world using the normal terrain, sky and entity passes.
mod appearance;
mod atelier;
mod castle;
mod cathedral;
mod mist;
mod model;
mod portrait;
mod seasons;
mod skin;
mod studio;
pub(crate) use studio::check_studio;
mod valley;
mod vanilla;
mod nightfall;
mod lighting;

use crate::app_controller::{AppController, effective_main_menu_splash};
use valkyria_assets::skins::SkinCache;
use valkyria_render::{FrameExtras, FrameInput, LightmapParams};
use valkyria_ui::menus::{MainMenuAction, MainMenuMotion, build_animated_main_menu, title_action_at};
use valkyria_ui::{ScaledResolution, ScreenTexture};
use valkyria_world::ClientWorld;

impl NightMenu {
    pub(crate) fn set_private_mode(&mut self, enabled: bool) {
        self.motion.private_mode = enabled;
    }
    pub(crate) fn preview_player(&self)->(Option<&[u8]>,bool,Option<&[u8]>) {
        (self.active_skin.as_deref(),self.slim,self.preview_cape.as_deref())
    }
    pub(crate) fn preview_guest()->(Vec<u8>,bool){skin::guest()}
    pub(crate) fn cinematic(&self) -> bool {
        self.scene == Scene::Studio && self.studio.stage.is_some()
    }
    // A seated player belongs to the background. Keep the saved title UI,
    // settings and hit tests on the same path as the other player scenes.
    pub(crate) fn uses_cinema_menu(&self) -> bool {
        self.cinematic() && self.studio.stage.as_ref().is_some_and(|s| !s.has_player())
    }
    pub(super) fn settings_hovered(&self, res: ScaledResolution, cursor: [f32; 2]) -> bool {
        if self.uses_cinema_menu() && !self.panel.open {
            valkyria_ui::menus::cinema_settings_at(res, cursor)
        } else {
            Scene::hovered(res, cursor)
        }
    }
    pub(crate) fn lightmap(&self) -> LightmapParams {
        if self.panel.settings.night && !self.cinematic() {
            return LightmapParams { sun_brightness: 0.27, gamma_setting: 0.32, ..Default::default() };
        }
        let (sun_brightness, gamma_setting) = match self.studio.sky.unwrap_or(self.scene) {
            Scene::Castle | Scene::Picture => (0.92, 0.22),
            Scene::Cathedral => (0.73, 0.30),
            Scene::Lake | Scene::Studio => (0.52, 0.48),
            Scene::Sakura => (0.93, 0.48),
            Scene::Frost => (0.31, 0.34),
            Scene::Dunes => (0.84, 0.42),
        };
        LightmapParams {
            sun_brightness,
            gamma_setting,
            ..Default::default()
        }
    }
}
/// Prepacked 768x432 scene stills, shared by title and live game overlays.
pub(crate) fn native_backdrop(index: usize) -> (u64, u32, u32, Vec<u8>) {
    const IMAGES: [&[u8; 768 * 432 * 4]; 4] = [
        include_bytes!("../../assets/native/0.rgba"),
        include_bytes!("../../assets/native/1.rgba"),
        include_bytes!("../../assets/native/2.rgba"),
        include_bytes!("../../assets/native/3.rgba"),
    ];
    (valkyria_ui::overlay_ui::NATIVE_SCENES[index], 768, 432, IMAGES[index].to_vec())
}
pub(crate) const PROFILE_ICON: u64 = valkyria_ui::quad::PROFILE_SKIN_KEY;
const PLAYER: u64 = u64::from_be_bytes(*b"nightAV1");
type Uploads = Vec<(u64, Vec<u8>)>;

#[derive(Default, Copy, Clone, PartialEq, Eq, Debug)]
enum Scene {
    #[default]
    Castle,
    Cathedral,
    Lake,
    Sakura,
    Frost,
    Dunes,
    Picture,
    Studio,
}
impl Scene {
    const FILE: &'static str = "menu_scene.txt";
    const ALL: [Self; 8] = [Self::Castle, Self::Cathedral, Self::Lake, Self::Sakura, Self::Frost, Self::Dunes, Self::Picture, Self::Studio];
    fn parse(name: &str) -> Self {
        Self::ALL.into_iter().find(|s| s.label() == name.trim()).unwrap_or_default()
    }
    fn label(self) -> &'static str {
        match self {
            Self::Castle => "Castle",
            Self::Cathedral => "Cologne",
            Self::Lake => "Lake",
            Self::Sakura => "Sakura",
            Self::Frost => "Frost",
            Self::Dunes => "Dunes",
            Self::Picture => "PNG",
            Self::Studio => "Studio",
        }
    }
    fn build(self) -> (ClientWorld, Vec<glam::Vec3>) {
        match self {
            Self::Castle => castle::Castle::build(),
            Self::Cathedral => cathedral::build(),
            Self::Lake => seasons::lake::build(),
            Self::Sakura => seasons::sakura::build(),
            Self::Frost => seasons::frost::build(),
            Self::Dunes => seasons::dunes::build(),
            // Both file-backed scenes load asynchronously.
            Self::Picture | Self::Studio => (ClientWorld::new(), Vec::new()),
        }
    }
    fn load() -> (Self, Option<studio::Exhibit>) {
        let label = std::fs::read_to_string(crate::paths().valk.join(Self::FILE))
            .unwrap_or_else(|_| "Frost".into());
        Self::saved_selection(label.trim())
    }
    fn saved_selection(label: &str) -> (Self, Option<studio::Exhibit>) {
        if label.trim() == "Studio" {
            return (Self::Frost, None);
        }
        if matches!(label.trim(), "Nightfall" | "Atelier") {
            return (Self::Lake, None);
        }
        match studio::Exhibit::parse(label) {
            Some(exhibit) => (Self::Studio, Some(exhibit)),
            None => (Self::parse(label), None),
        }
    }
    fn save(self) {
        Self::save_label(self.label());
    }
    fn save_label(label: &str) {
        if let Err(err) = std::fs::create_dir_all(&crate::paths().valk).and_then(|_| std::fs::write(crate::paths().valk.join(Self::FILE), label)) {
            eprintln!("Could not save menu scene: {err}");
        }
    }
    fn hovered(res: ScaledResolution, cursor: [f32; 2]) -> bool {
        let [x, y] = cursor.map(|v| v / res.scale_factor.max(1) as f32);
        (7.0..81.).contains(&x) && (7.0..25.).contains(&y)
    }
}

#[derive(Default)]
pub(crate) struct NightMenu {
    pub(crate) approach:f32,
    fitting_view:Option<[f32;3]>,
    fitting_scale:Option<[f32;3]>,

    pub(crate) returned_at:Option<f64>,
    outfit:valkyria_ui::overlay_ui::wardrobe::Outfit,
    worn:crate::session::Worn,
    portrait: portrait::Portrait,
    since: Option<f64>,
    scene: Scene,
    lights: Vec<glam::Vec3>,
    previous: Option<ClientWorld>,
    skin: Option<SkinCache>,
    skin_owner: Option<[u8; 16]>,
    online_owner: Option<String>,
    next_skin_refresh: f64,
    slim: bool,
    look: [f32; 2],
    last: f64,
    last_skin: Option<(Vec<u8>, bool)>,
    // The title can show a local override or guest while the account skin loads.
    active_skin: Option<Vec<u8>>,
    preview_cape: Option<Vec<u8>>,
    wave_started: f32,
    motion: MainMenuMotion,
    skip_glass_blur: bool,
    scene_hover: f32,
    reduce_motion: bool,
    panel: appearance::Panel,
    next_world: f64,
    studio: studio::Watch,
    accent: [f32; 4],
}
impl NightMenu {
    pub fn remember_player(&mut self, id: [u8; 16], cache: &SkinCache) {
        if self.skin_owner == Some(id)
            && let Some(skin) = cache.get(id).filter(|s| s.skin_rgba.len() == 64 * 64 * 4) {
            self.preview_cape=skin.cape_rgba.as_ref().map(|(rgba,_,_)|rgba.clone());
            self.last_skin = Some((skin.skin_rgba.clone(), skin.is_slim_alex));
        }
    }
    fn swap_world(world: &mut ClientWorld, mut incoming: ClientWorld) -> ClientWorld {
        incoming.unloaded_chunks.append(&mut world.unloaded_chunks);
        incoming.unloaded_chunks.extend(world.chunks.keys().copied());
        incoming.dirty_chunks.extend(incoming.chunks.keys().copied());
        incoming.content_version = world.content_version;
        incoming.bump_content_version();
        std::mem::replace(world, incoming)
    }
    pub fn leave(&mut self, world: &mut ClientWorld) {
        self.portrait.clear();
        self.since = None;
        self.worn=Default::default();
        self.active_skin = None;
        self.skin = None;
        self.next_world=0.;
        self.studio.stop();
        self.panel.open = false;
        self.motion = MainMenuMotion::default();
        self.scene_hover = 0.;
        if let Some(previous) = self.previous.take() {
            Self::swap_world(world, previous);
        }
    }
    /// The renderer clears the keyed skin cache before drawing the reload
    /// frame. Both the avatar and the procedural light mask use that cache.
    /// Keep a newer skin already queued by the asynchronous loader.
    pub(crate) fn prepare_pack_reload(&self, frame: &mut FrameExtras) {
        if frame.reload_resource_packs.is_none() || self.since.is_none() {
            return;
        }
        if let Some(skin) = &self.active_skin
            && !frame.keyed_ui_icon_uploads.iter().any(|(key, ..)| *key == PROFILE_ICON)
        {
            frame.keyed_ui_icon_uploads.push((PROFILE_ICON, 64, 64, skin.clone()));
        }
        let uploads = &mut frame.keyed_skin_uploads;
        if !uploads.iter().any(|(key, _)| *key == valley::GLOW) {
            uploads.push((valley::GLOW, valley::glow_texture()));
        }
        if let Some(skin) = &self.active_skin
            && !uploads.iter().any(|(key, _)| *key == PLAYER)
        {
            uploads.push((PLAYER, skin.clone()));
        }
    }

    fn install_scene(&mut self, world: &mut ClientWorld, scene: Scene, now: f64) {
        if scene == Scene::Studio {
            self.studio.request(self.since.is_some());
            if self.since.is_some() {
                // A failed new selection must not evict the existing title world.
                return;
            }
        } else {
            self.studio.stop();
        }
        let (set, lights) = scene.build();
        self.apply_scene(world, scene, now, set, lights);
    }
    fn apply_scene(
        &mut self,
        world: &mut ClientWorld,
        scene: Scene,
        now: f64,
        set: ClientWorld,
        lights: Vec<glam::Vec3>,
    ) {
        let outgoing = Self::swap_world(world, set);
        // Keep only the pre-menu world across consecutive background switches.
        if self.previous.is_none() {
            self.previous = Some(outgoing);
        }
        self.next_world=now+appearance::ROTATION_SECONDS;
        self.lights = lights;
        self.scene = scene;
        self.since = Some(now);
        self.wave_started = 0.;
        self.last = now;
    }
    fn enter(&mut self, world: &mut ClientWorld, now: f64, uuid: &str, online: bool, uploads: &mut Uploads) {
        let (selected,exhibit)=Scene::load();
        if selected == Scene::Picture && self.panel.photo.is_none() {
            self.begin_photo(false);
        }
        if let Some(exhibit) = exhibit {
            self.panel.design = false;
            self.studio.exhibit(exhibit, false);
            self.apply_scene(world, Scene::Studio, now, ClientWorld::new(), Vec::new());
        } else {
            self.install_scene(world, selected, now);
        }

        uploads.push((valley::GLOW, valley::glow_texture()));
        self.select_player(uuid, online, now, uploads);
    }

    fn select_player(&mut self, uuid: &str, online: bool, now: f64, uploads: &mut Uploads) {
        let owner = valkyria_auth::strip_uuid_dashes(uuid).ok()
            .and_then(|id| u128::from_str_radix(&id, 16).ok()).map(u128::to_be_bytes);
        if self.skin_owner != owner || self.online_owner.is_some() != online {
            self.last_skin = None;
            self.preview_cape = None;
        }
        self.online_owner = online.then(|| uuid.to_owned());
        self.skin_owner = owner;
        self.skin = None;
        self.next_skin_refresh = now + 180.;
        let custom = std::env::var_os("VALK_STUDIO_SKIN").map(std::path::PathBuf::from)
            .or_else(|| (!online).then(|| crate::paths().valk.join("menu_skin.png")))
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| skin::local(&bytes));
        let (rgba, slim) = if let Some(local) = custom {
            self.preview_cape = None;
            local
        } else if let Some(id) = owner {
            let dir = crate::paths().valk.join("skins");
            let mut cache = if online { SkinCache::new(dir) } else { SkinCache::new_offline(dir) };
            if online {
                cache.request_account_skin(id, None);
            } else {
                cache.request_skin(id);
            }
            if let Some((_, skin)) = cache.poll_ready().pop() {
                self.preview_cape = skin.cape_rgba.map(|(pixels, _, _)| pixels);
                self.last_skin = Some((skin.skin_rgba, skin.is_slim_alex));
            }
            if online { self.skin = Some(cache); }
            self.last_skin.clone().unwrap_or_else(skin::guest)
        } else {
            skin::guest()
        };
        self.slim = slim;
        uploads.push((PLAYER, rgba));
    }

    pub(crate) fn title_click(
        &mut self, res: ScaledResolution, input: &FrameInput, blocked: bool,
    ) -> Option<MainMenuAction> {
        let captured = self.motion.pressed.take();
        if blocked || self.panel.open {
            return None;
        }
        let (x, y) = (input.mouse_x_px, input.mouse_y_px);
        if self.uses_cinema_menu() {
            return if input.left_click_pressed {
                valkyria_ui::menus::cinema_action_at(res, x, y)
            } else {
                None
            };
        }
        if !input.left_click_pressed && captured.is_none() {
            return None;
        }
        let action = title_action_at(valkyria_ui::overlay_state::MenuStyle::Modern, res, x, y)?;
        // Clicks that begin and end in one frame have no held state.
        if input.left_click_pressed {
            if !input.left_mouse_down || input.left_click_released {
                return Some(action);
            }
        } else if captured != Some(action) {
            return None;
        } else if input.left_click_released {
            return Some(action);
        }
        if input.left_mouse_down {
            self.motion.pressed = Some(action);
        }
        None
    }

    fn title_buttons(
        &mut self,
        res: ScaledResolution,
        cursor: [f32; 2],
        now: f64,
        delta_secs: f32,
        splash: &str,
        minceraft: bool,
    ) -> valkyria_ui::ScreenDrawBatches {
        let cinema = self.uses_cinema_menu();
        self.motion.reduce_motion = self.reduce_motion;
        self.motion.button_style = self.button_style(self.accent);
        self.motion.reserved_left = self.reserved_width(res);
        if !cinema {
            self.motion.update(res, if self.panel.open { [-1., -1.] } else { cursor }, delta_secs);
        }
        let hovered = self.settings_hovered(res, cursor);
        self.scene_hover = if self.reduce_motion {
            hovered as u8 as f32
        } else {
            let duration = if hovered { 0.145 } else { -0.185 };
            (self.scene_hover + delta_secs / duration).clamp(0., 1.)
        };
        self.advance_panel(res, cursor, delta_secs);
        let room = (res.scaled_width as f32 * 0.5 - 100.) * res.scale_factor as f32;
        if self.panel.open && (cinema || self.reserved_width(res) > room) {
            return valkyria_ui::ScreenDrawBatches::new();
        }
        if cinema {
            return valkyria_ui::menus::cinema_menu(res, cursor, &mut self.motion, delta_secs);
        }
        let mut menu = build_animated_main_menu(res, splash, now, minceraft, &self.motion);
        // The live scene replaces the panorama and its opening tint gradients.
        if menu.batches.first().is_some_and(|(tex, q)| *tex == ScreenTexture::Solid && q.quad_count() == 2) {
            menu.batches.remove(0);
        }
        menu
    }

    pub(crate) fn persona_at(&self, x: f32, y: f32) -> bool {
        self.portrait.contains(x, y)
    }

    fn finish_actor(&mut self, frame: &mut FrameExtras, view: &model::View, res: ScaledResolution, now: f64) {
        let interactive = frame.screen_batches.is_some() && !self.panel.open && !self.panel.settings.hide_player;
        if !interactive && self.outfit == [None; 3] {
            return;
        }
        let Some(actor) = frame.lit_entity_batches.iter().rev().find(|batch| {
            matches!(batch.texture, valkyria_render::EntityBatchTexture::CachedPlayerSkin(PLAYER))
        }) else { return };
        if interactive {
            self.portrait.capture(actor, view, res);
        }
        if self.outfit == [None; 3] {
            return;
        }
        let anim = valkyria_models::PlayerAnimState {
            age_in_ticks: now as f32 * 20.,
            ..Default::default()
        };
        let cape = valkyria_models::armor_layers::CapePhysicsState::at_position([0.; 3], 0.);
        self.worn.sync(self.outfit, true, now, self.reduce_motion, false, &mut frame.keyed_skin_uploads);
        if let Some(mut layer) = self.worn.batch([0.; 3], &anim, &cape, 0., true, 0., [0.; 3], false, 14, 15)
            && model::fit_outfit(actor, &mut layer)
        {
            frame.lit_entity_batches.push(layer);
        }
    }

    fn compose(
        &mut self,
        res: ScaledResolution,
        now: f64,
        cursor: [f32; 2],
        parts: u8,
        splash: &str,
        minceraft: bool,
        uploads: &mut Uploads,
        show_controls: bool,
    ) -> FrameExtras {
        self.portrait.clear();
        if let (Some(cache), Some(id)) = (&mut self.skin, self.skin_owner) {
            cache.check_account_update(id);
            if now >= self.next_skin_refresh {
                cache.request_account_skin(id, None);
                self.next_skin_refresh = now + 180.;
            }
            if let Some((_, skin)) = cache.poll_ready().into_iter().rev().find(|(owner, _)| *owner == id) {
                self.preview_cape = skin.cape_rgba.map(|(pixels, _, _)| pixels);
                self.slim = skin.is_slim_alex;
                self.last_skin = Some((skin.skin_rgba.clone(), self.slim));
                uploads.push((PLAYER, skin.skin_rgba));
            }
        }
        let delta_secs = (now - self.last).clamp(0., 0.1) as f32;
        let elapsed_secs = (now - self.since.unwrap_or(now)) as f32;
        self.last = now;
        for (i, p) in cursor.into_iter().enumerate() {
            let target = if p.is_finite() { p } else { 0. };
            if elapsed_secs == 0. {
                self.look[i] = target;
            }
            self.look[i] += (target - self.look[i]) * (1. - (-delta_secs * 7.).exp());
        }
        let mut pose = model::Pose::new(res, elapsed_secs - self.wave_started, self.look, self.scene)
            .with_pitch(self.studio.pitch);
        if let Some(wings)=self.outfit[0] && self.studio.stage.is_none(){
            pose.fit_wings(res,wings.compact_wing());
        }
        let [yaw,pitch,zoom]=self.fitting_view.unwrap_or([-16.,7.,1.]);
        let wing=if self.outfit[0].is_some(){1.}else{0.};
        let mut turn=0.;
        let mut camera=[pitch,if self.outfit[0]==Some(valkyria_ui::overlay_ui::wardrobe::Item::Heaven){zoom*0.85}else if self.outfit[2].is_some(){zoom*0.91}else{zoom},wing];
        if self.approach>0.{
            let smooth=if self.reduce_motion{1.}else{1.-(-14.*delta_secs).exp()};
            if let Some(last)=self.fitting_scale{
                for i in 0..3{camera[i]=last[i]+(camera[i]-last[i])*smooth;}
            }
            self.fitting_scale=Some(camera);
            // Take the short route home even after several full revolutions.
            let angle=(yaw+16.+180.).rem_euclid(360.)-180.-16.;
            turn=(angle+16.)*self.approach;
            pose.approach_actor(res,self.approach,angle,camera[0],camera[1],camera[2]);
        }else{self.fitting_scale=None;}
        let view = if let Some(stage) = &self.studio.stage {
            let mut view=stage.view(res,elapsed_secs,self.look,self.studio.pitch.unwrap_or(9.),show_controls || self.fitting_view.is_some());
            stage.focus_actor(&mut view,res,self.approach,camera);
            view
        } else {
            pose.view(res, elapsed_secs)
        };
        // A custom inspection camera only affects the headless background shot.
        #[cfg(test)]
        let view = if !show_controls && self.panel.settings.hide_player {
            studio::preview_view(view)
        } else {
            view
        };
        let menu = if show_controls {
            let mut menu=self.title_buttons(res,cursor,now,delta_secs,splash,minceraft);
            // Bring the wordmark and controls in together without moving click targets.
            if self.motion.menu_style == valkyria_ui::overlay_state::MenuStyle::Modern && elapsed_secs < 0.26 {
                let t = (elapsed_secs / 0.26).clamp(0., 1.);
                let alpha = 0.35 + 0.65 * t * (2. - t);
                for (_, list) in &mut menu.batches {
                    for v in &mut list.vertices {
                        v.color[3] *= alpha;
                    }
                }
            }
            if self.panel.settings.rotate && !self.reduce_motion && !self.panel.open && self.next_world>now && self.next_world-now<0.32 {
                let mut fade=valkyria_ui::UiDrawList::new();
                fade.push_rect(0.,0.,res.display_width as f32,res.display_height as f32,[0.024,0.023,0.055,1.-((self.next_world-now)/0.32) as f32]);
                menu.batches.insert(0,(ScreenTexture::Solid,fade.into()));
            }
            // Cover the initial asynchronous mesh uploads.
            if elapsed_secs < 0.32 {
                let mut fade = valkyria_ui::UiDrawList::new();
                fade.push_rect(
                    0.,
                    0.,
                    res.display_width as f32,
                    res.display_height as f32,
                    [0.024, 0.023, 0.055, 1. - (elapsed_secs / 0.32).clamp(0., 1.)],
                );
                menu.batches.insert(0, (ScreenTexture::Solid, fade.into()));
            }
            if !self.uses_cinema_menu() || self.panel.open {
                self.selector(&mut menu, res, cursor);
            }
            Some(menu)
        } else {
            None
        };
        let mut frame_extras = FrameExtras {
            render_camera_override: Some((view.eye.as_dvec3().to_array(), view.yaw, view.pitch)),
            fov_override_deg: Some(model::FOV),
            // Preserve the distant tracery, cables and rooflines at native resolution.
            menu_focus: false,
            screen_open: true,
            screen_batches: menu,
            keyed_skin_uploads: std::mem::take(uploads),
            ..Default::default()
        };
        // Upload the avatar only when the title skin changes.
        if let Some((_, skin)) = frame_extras.keyed_skin_uploads.iter().rev().find(|(key, _)| *key == PLAYER) {
            self.active_skin = Some(skin.clone());
            frame_extras.keyed_ui_icon_uploads.push((PROFILE_ICON, 64, 64, skin.clone()));
        }
        if show_controls && self.panel.open {
            self.panel.upload_thumbnails(&mut frame_extras);
        }
        if show_controls && !self.uses_cinema_menu() && !self.skip_glass_blur {
            frame_extras.hud_blurs = self.motion.glass_regions(res);
            if !frame_extras.hud_blurs.is_empty() {
                frame_extras.world_blur = valkyria_render::post_process::gui_blur(0, 0);
            }
        }
        if let Some(stage) = &self.studio.stage {
            stage.draw(&mut frame_extras, elapsed_secs, &view, self.slim, parts,turn);
            self.finish_actor(&mut frame_extras, &view, res, now);
            return frame_extras;
        }
        let visible = !self.panel.settings.hide_player;
        let show_player = visible;
        if self.scene == Scene::Picture {
            if let Some(photo) = &self.panel.photo {
                appearance::background(&mut frame_extras, photo, &view, res);
            }
        } else if self.scene == Scene::Cathedral {
            cathedral::draw(&mut frame_extras, view.eye, elapsed_secs, &self.lights, show_player);
        } else if self.scene == Scene::Studio {
            seasons::draw_studio(&mut frame_extras, self.studio.sky.unwrap_or(Scene::Lake), view.eye, elapsed_secs, &self.lights, show_player);
        } else if matches!(self.scene, Scene::Sakura | Scene::Frost | Scene::Dunes | Scene::Lake) {
            seasons::draw(&mut frame_extras, self.scene, view.eye, elapsed_secs, &self.lights, show_player);
        } else {
            valley::castle_sky(
                &mut frame_extras,
                view.eye,
                elapsed_secs,
                &self.lights,
                show_player,
            );
            mist::draw(&mut frame_extras, elapsed_secs, true);
        }
        if self.panel.settings.night {
            if self.scene == Scene::Picture {
                for vertex in &mut frame_extras.end_sky_verts {
                    vertex.color = [0.26, 0.30, 0.42, 1.];
                }
            } else {
                // Keep the moon clear of the largest landmarks and the title logo.
                let moon = match (self.scene, self.studio.active) {
                    (Scene::Lake, _) => [1., 46.],
                    (Scene::Frost, _) => [3., 40.],
                    (Scene::Cathedral, _) => [26., 52.],
                    (Scene::Castle, _) => [23., 42.],
                    (Scene::Sakura, _) => [18., 45.],
                    (Scene::Dunes, _) => [17., 42.],
                    (Scene::Studio, Some(studio::Exhibit::Harbor)) => [55., 45.],
                    (Scene::Studio, Some(studio::Exhibit::Heartwood)) => [-4., 49.],
                    _ => [19., 41.],
                };
                valley::night(&mut frame_extras, view.eye, elapsed_secs, delta_secs, moon);
            }
        }
        if !show_player {
            return frame_extras;
        }
        let player = pose.draw(&view, self.slim, parts);
        frame_extras.lit_entity_batches.push(player);
        self.finish_actor(&mut frame_extras, &view, res, now);
        frame_extras
    }
}
impl AppController {
    pub(crate) fn night_title(
        &mut self,
        world: &mut ClientWorld,
        res: ScaledResolution,
        input: &FrameInput,
    ) -> FrameExtras {
        let mut frame=self.night_frame(world, res, input, true);
        if let Some(start)=self.night_menu.returned_at {
            let t=((self.elapsed_secs-start)/0.15).clamp(0.,1.) as f32;
            if t>=1. || self.night_menu.reduce_motion {
                self.night_menu.returned_at=None;
            }else if let Some(menu)=&mut frame.screen_batches{
                let opacity=1.-(1.-t).powi(3);
                for (_,list) in &mut menu.batches{
                    for vertex in &mut list.vertices{vertex.color[3]*=opacity;}
                }
            }
        }
        frame
    }

    pub(crate) fn night_frame(
        &mut self,
        world: &mut ClientWorld,
        res: ScaledResolution,
        input: &FrameInput,
        show_controls: bool,
    ) -> FrameExtras {
        let now = self.elapsed_secs;
        let mut uploads = Vec::new();
        if self.night_menu.since.is_none() {
            let uuid = self
                .online_session
                .as_ref()
                .map(|session| session.uuid.clone())
                .unwrap_or_else(|| valkyria_auth::offline_uuid(&self.username));
            self.night_menu
                .enter(world, now, &uuid, self.online_session.is_some(), &mut uploads);
        } else if self.night_menu.online_owner.as_deref() != self.online_session.as_ref().map(|s| s.uuid.as_str()) {
            let uuid = self.online_session.as_ref().map(|s| s.uuid.clone())
                .unwrap_or_else(|| valkyria_auth::offline_uuid(&self.username));
            self.night_menu.select_player(&uuid, self.online_session.is_some(), now, &mut uploads);
        }

        let prefs = &self.session_input.overlay.store.prefs;
        self.night_menu.reduce_motion = prefs.reduce_motion;
        let wardrobe=&self.session_input.overlay.wardrobe;
        let fitting=wardrobe.scene_view();
        self.night_menu.fitting_view=fitting.map(|(_,view)|view);
        self.night_menu.outfit=fitting.map_or_else(||wardrobe.equipped(),|(outfit,_)|outfit);

        self.night_menu.motion.menu_style = valkyria_ui::overlay_state::MenuStyle::Modern;
        self.night_menu.motion.minecraft_text = false;
        self.night_menu.motion.font.clone_from(&self.session_input.modern_font);
        self.night_menu.poll_photo(world,now);
        self.night_menu.poll_studio(world,now,!self.video_settings.fancy_graphics);
        if show_controls && self.night_menu.handle_panel(world,res,input,now) {
            self.menu_audio.play_ui_click();
        }
        self.night_menu.rotate_world(world,now,show_controls);
        if let Some(stage) = &mut self.night_menu.studio.stage {
            stage.prepare(!self.video_settings.fancy_graphics, self.night_menu.panel.settings.hide_player);
        }
        // A shader pack owns the final world pass. Fast keeps just the translucent tint.
        self.night_menu.skip_glass_blur = !self.video_settings.fancy_graphics || self.shaders.enabled();
        self.night_menu.compose(
            res,
            now,
            [input.mouse_x_px, input.mouse_y_px],
            self.skin_state.bitmask(),
            effective_main_menu_splash(&self.splash_text),
            self.minceraft_logo,
            &mut uploads,
            show_controls,
        )
    }
}
#[cfg(test)]
mod tests;
