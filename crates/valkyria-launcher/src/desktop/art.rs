use eframe::egui::*;

pub const GREEN: Color32 = Color32::from_rgb(114, 234, 178);
pub const RED: Color32 = Color32::from_rgb(255, 144, 139);
pub fn box_at(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn font(size: f32) -> FontId {
    semibold(size)
}
pub fn text(p: &Painter, pos: Pos2, s: &str, size: f32, col: Color32) {
    p.text(pos, Align2::LEFT_CENTER, s, font(size), col);
}
pub fn sub(p: &Painter, pos: Pos2, s: &str, size: f32, col: Color32) {
    p.text(pos, Align2::LEFT_CENTER, s, medium(size), col);
}
pub fn fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    let mut family = defs.families[&FontFamily::Proportional].clone();
    let win_fonts =
        PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:/Windows".into()))
            .join("Fonts");
    let body_candidates = [
        win_fonts.join("segoeui.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/inter/Inter-Regular.ttf"),
        PathBuf::from("/usr/share/fonts/TTF/DejaVuSans.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
        PathBuf::from("/usr/share/fonts/noto/NotoSans-Regular.ttf"),
        PathBuf::from("/usr/share/fonts/google-noto/NotoSans-Regular.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf"),
        PathBuf::from("/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf"),
    ];
    let bold_candidates = [
        win_fonts.join("segoeuib.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/inter/Inter-SemiBold.ttf"),
        PathBuf::from("/usr/share/fonts/TTF/DejaVuSans-Bold.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"),
        PathBuf::from("/usr/share/fonts/noto/NotoSans-Bold.ttf"),
        PathBuf::from("/usr/share/fonts/google-noto/NotoSans-Bold.ttf"),
        PathBuf::from("/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf"),
        PathBuf::from("/usr/share/fonts/liberation-sans/LiberationSans-Bold.ttf"),
    ];
    if let Some(data) = body_candidates.iter().find_map(|p| std::fs::read(p).ok()) {
        defs.font_data
            .insert("body".into(), FontData::from_owned(data));
        defs.families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "body".into());
    }
    if let Some(data) = bold_candidates.iter().find_map(|p| std::fs::read(p).ok()) {
        defs.font_data
            .insert("bold".into(), FontData::from_owned(data));
        family.insert(0, "bold".into());
    }
    // OFL fonts pinned to static weights so all platforms see the same metrics.
    for (name, file) in [
        (
            "valk-title",
            include_bytes!("../../ui/fonts/Unbounded-750.ttf").as_slice(),
        ),
        (
            "valk-medium",
            include_bytes!("../../ui/fonts/Manrope-550.ttf").as_slice(),
        ),
        (
            "valk-semibold",
            include_bytes!("../../ui/fonts/Manrope-710.ttf").as_slice(),
        ),
    ] {
        defs.font_data
            .insert(name.into(), FontData::from_static(file));
        let mut fonts = family.clone();
        fonts.insert(0, name.into());
        defs.families.insert(FontFamily::Name(name.into()), fonts);
    }
    defs.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "valk-medium".into());
    defs.families
        .insert(FontFamily::Name("strong".into()), family);
    ctx.set_fonts(defs);
}
use std::path::PathBuf;

/// Keep a handle in the egui context so the masks are uploaded just once.
pub(super) fn menu_mask(ctx: &Context, key: &str, data: &[u8], height: u32) -> TextureId {
    // Prefilter at the physical display size so thin details survive on small icons.
    let h = height.clamp(1, 64);
    let id = Id::new(("menu-mask", key, h));
    if let Some(texture) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return texture.id();
    }
    let width = data.len() as u32 / 64;
    let source = image::GrayImage::from_raw(width, 64, data.to_vec()).expect("menu mask");
    let w = h * width / 64;
    let mask = image::imageops::resize(&source, w, h, image::imageops::FilterType::Lanczos3);
    let dims = [w as usize, h as usize];
    let pixels = mask.as_raw().iter().map(|&alpha| {
        // Remove the faint outer ringing of the downsampled wordmark on black.
        Color32::from_white_alpha(if key=="valkyria" && alpha<=6 {0} else {alpha})
    }).collect();
    let texture = ctx.load_texture(key, ColorImage { size: dims, pixels }, TextureOptions::LINEAR);
    let result = texture.id();
    ctx.data_mut(|d| d.insert_temp(id, texture));
    result
}

pub fn glyph(p: &Painter, kind: &str, c: Pos2, size: f32, col: Color32) {
    let key = match kind {
        "Cube" => "Box",
        "Scene" => "Photo",
        _ => kind,
    };
    if let Some(mask) = valkyria_ui::modern_font::menu_icon(key) {
        let scale = p.ctx().pixels_per_point();
        let pixels = (size * scale).round();
        let id = menu_mask(p.ctx(), key, mask, pixels as u32);
        let min = (c * scale - Vec2::splat(pixels * 0.5)).round() / scale;
        p.image(id, Rect::from_min_size(min, Vec2::splat(pixels / scale)), box_at(0., 0., 1., 1.), col);
        return;
    }
    let sc = size / 20.;
    let at = |x, y| c + vec2(x, y) * sc;
    let stroke = Stroke::new((1.7 * sc).max(1.35), col);
    let path = |points: &[(f32, f32)]| {
        p.add(Shape::line(
            points.iter().map(|(x, y)| at(*x, *y)).collect(),
            stroke,
        ));
    };
    let rect = |x, y, w, h| {
        p.rect_stroke(
            Rect::from_center_size(at(x, y), vec2(w, h) * sc),
            2. * sc,
            stroke,
        );
    };
    match kind {
        "Expand" => {
            for dx in [-1., 1.] {
                for dy in [-1., 1.] {
                    path(&[(3. * dx, 7. * dy), (7. * dx, 7. * dy), (7. * dx, 3. * dy)]);
                }
            }
        }
        "Motion" => {
            for x in [-5., 2.] {
                path(&[(x, -6.), (x + 5., 0.), (x, 6.)]);
            }
        }
        "Palette" => {
            for (x,y) in [(0.,-3.5), (-3.5,3.), (3.5,3.)] {
                p.circle_stroke(at(x,y), 5. * sc, stroke);
            }
        }
        "Sliders" => {
            for (x, y) in [(-3., -4.), (3., 4.)] {
                path(&[(-8., y), (x - 2.5, y)]);
                path(&[(x + 2.5, y), (8., y)]);
                p.circle_stroke(at(x, y), 2.5 * sc, stroke);
            }
        }
        "Graphics" | "Folder" | "Camera" => {
            super::home::outline(p, kind, c, col)
        }
        "Trash" => {
            path(&[(-8., -5.), (8., -5.)]);
            path(&[(-6., -5.), (-5., 8.), (5., 8.), (6., -5.)]);
            path(&[(-3., -5.), (-2., -8.), (2., -8.), (3., -5.)]);
            for x in [-2., 2.] {
                path(&[(x, -2.), (x, 5.)]);
            }
        }
        "Fir" => {
            path(&[
                (0., -9.),
                (-5., -2.),
                (-3., -2.),
                (-8., 5.),
                (8., 5.),
                (3., -2.),
                (5., -2.),
                (0., -9.),
            ]);
            path(&[(0., 5.), (0., 9.)]);
        }
        "Home" => {
            path(&[(-9., 0.), (0., -8.), (9., 0.)]);
            path(&[
                (-7., -1.),
                (-7., 7.),
                (-2., 7.),
                (-2., 2.),
                (2., 2.),
                (2., 7.),
                (7., 7.),
                (7., -1.),
            ]);
        }
        "Check" => path(&[(-7., 0.), (-2., 5.), (7., -5.)]),
        "Hanger" => {
            path(&[(-2.8,-5.5),(-2.,-7.),(0.,-8.),(2.,-7.),(2.8,-5.),(2.,-3.),(0.,-2.),(0.,0.)]);
            path(&[(0.,0.),(-9.,5.5),(-9.,7.),(9.,7.),(9.,5.5),(0.,0.)]);
        }
        "Forward" => {
            path(&[(-7.,0.), (7.,0.)]);
            path(&[(1.,-6.),(7.,0.),(1.,6.)]);
        }
        "Review" => {
            path(&[(-7.,-1.),(-7.,-7.),(-1.,-7.)]);
            let points = (0..=24).map(|i| {
                let t = -2.52 + i as f32 * 5.34 / 24.;
                at(8.*t.cos(),8.*t.sin())
            }).collect();
            p.add(Shape::line(points,stroke));
            path(&[(0.,-4.),(0.,0.),(3.,2.)]);
        }
        "Next" => path(&[(-2.,-5.),(3.,0.),(-2.,5.)]),
        "External" => {
            path(&[(-5.,5.),(5.,-5.)]);
            path(&[(-3.,-5.),(5.,-5.),(5.,3.)]);
        }
        "Down" => path(&[(-5., -2.), (0., 3.), (5., -2.)]),
        "Memory" => {
            rect(0., 0., 13., 13.);
            rect(0., 0., 6., 6.);
            for n in [-3., 3.] {
                for v in [-1., 1.] {
                    path(&[(n, v * 6.5), (n, v * 9.)]);
                    path(&[(v * 6.5, n), (v * 9., n)]);
                }
            }
        }
        "Copy" => {
            rect(2.5, 2.5, 11., 11.);
            path(&[(-6., 3.), (-7., 3.), (-8., 2.), (-8., -7.), (-7., -8.), (2., -8.), (3., -7.), (3., -6.)]);
        }
        "Statistics" => {
            for (x, h) in [(-6., 1.), (0., -4.), (6., -8.)] {
                p.rect_filled(Rect::from_min_max(at(x - 1.6, h), at(x + 1.6, 7.)), 1., col);
            }
        }
        "Play" => {
            p.add(Shape::convex_polygon(
                vec![at(-5., -7.), at(7., 0.), at(-5., 7.)],
                col,
                Stroke::NONE,
            ));
        }
        "Logs" => {
            rect(0., 0., 17., 15.);
            path(&[(-5., -3.), (-2., 0.), (-5., 3.)]);
            path(&[(0., 3.), (5., 3.)]);
        }
        "Trend" => {
            path(&[(-8., 5.), (-2., -1.), (1., 2.), (8., -6.)]);
            path(&[(2., -6.), (8., -6.), (8., 0.)]);
        }
        _ => {
            p.circle_stroke(c, 6. * sc, stroke);
            p.circle_stroke(c, 2. * sc, stroke);
            for i in 0..8 {
                let v = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([c + v * 6. * sc, c + v * 9. * sc], stroke);
            }
        }
    }
}
pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}
pub fn glass(a: u8) -> Color32 {
    rgba(255, 255, 255, a)
}
pub fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let [r, g, b, a] = std::array::from_fn(|i| lerp(a[i] as f32..=b[i] as f32, t) as u8);
    Color32::from_rgba_premultiplied(r, g, b, a)
}
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("valk-title".into()))
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("valk-medium".into()))
}
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("valk-semibold".into()))
}

type PlayerId = [u8; 16];

struct ProfileImage {
    pixels: Vec<u8>,
    slim: bool,
    texture: TextureHandle,
}

#[derive(Default)]
pub(super) struct Heads {
    profiles: std::collections::HashMap<PlayerId, ProfileImage>,
    missing: std::collections::HashMap<PlayerId, std::time::Instant>,
    guest: Option<TextureHandle>,
    preview: Option<TextureHandle>,
    cache: Option<valkyria_assets::skins::SkinCache>,
    active: Option<PlayerId>,
    refresh_at: Option<std::time::Instant>,
    pending: Option<(PlayerId, Option<(String, bool)>)>,
    revision: u64,
}

impl Heads {
    pub(super) fn install(&mut self, ctx: &Context, id: PlayerId, pixels: Vec<u8>, slim: bool) {
        if pixels.len() != 64 * 64 * 4 || self.profiles.get(&id)
            .is_some_and(|old| old.slim == slim && old.pixels == pixels)
        {
            return;
        }
        let texture = super::avatar3d::skin_texture(ctx, &pixels);
        self.missing.remove(&id);
        self.profiles.insert(id, ProfileImage { pixels, slim, texture });
        self.revision += 1;
    }

    pub(super) fn poll(&mut self, ctx: &Context, session: &super::Session, login_finished: bool) {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let active = session.active().and_then(|a| super::avatar3d::account_id(&a.id));
        if active != self.active || login_finished || self.refresh_at.is_some_and(|t| now >= t) {
            self.active = active;
            self.pending = active.map(|id| {
                let profile = session.active()
                    .filter(|_| login_finished)
                    .and_then(|a| session.accounts.as_ref()?.account_by_uuid(a.id.strip_prefix("ms:")?))
                    .and_then(|a| Some((a.skin_url.clone()?,
                        a.skin_variant.as_deref().is_some_and(|s| s.eq_ignore_ascii_case("slim")))));
                (id, profile)
            });
            self.refresh_at = active.map(|_| now + Duration::from_secs(180));
        }
        if session.profiles.is_empty() && self.cache.is_none() { return; }
        let cache = self.cache.get_or_insert_with(||
            valkyria_assets::skins::SkinCache::new(session.game_root.join("valk/skins")));
        if let Some(id) = active {
            cache.check_account_update(id);
            ctx.request_repaint_after(Duration::from_secs(2));
        }
        let mut ready = cache.poll_ready();
        if self.pending.as_ref().is_some_and(|(id, _)| !cache.is_fetching(*id))
            && let Some((id, hint)) = self.pending.take()
        {
            cache.request_account_skin(id, hint);
            ready.extend(cache.poll_ready());
        }
        if cache.in_flight_count() != 0 {
            ctx.request_repaint_after(Duration::from_millis(75));
        }
        for (uuid, skin) in ready {
            self.install(ctx, uuid, skin.skin_rgba, skin.is_slim_alex);
        }
    }

    pub(super) fn wardrobe_skin(&self, id: &str) -> Option<(u64, &[u8], bool)> {
        let image = self.profiles.get(&super::avatar3d::account_id(id)?)?;
        Some((self.revision, &image.pixels, image.slim))
    }

    pub(super) fn draw(&mut self, p: &Painter, game: &std::path::Path, id: &str, pos: Pos2) {
        let uuid = super::avatar3d::account_id(id);
        if let Some(uuid) = uuid && !self.profiles.contains_key(&uuid)
            && self.missing.get(&uuid).is_none_or(|t| t.elapsed().as_secs() >= 3)
        {
            if let Some(skin) = self.cache.as_ref().and_then(|cache| cache.load_account_skin(uuid)) {
                self.install(p.ctx(), uuid, skin.skin_rgba, skin.is_slim_alex);
            } else {
                self.missing.insert(uuid, std::time::Instant::now());
            }
        }
        let texture = if cfg!(debug_assertions) && id == "preview" {
            self.preview.get_or_insert_with(|| {
                let (rgba, _) = super::avatar3d::fitting_skin(game, id, true);
                super::avatar3d::skin_texture(p.ctx(), &rgba)
            }).id()
        } else if let Some(image) = uuid.and_then(|id| self.profiles.get(&id)) {
            image.texture.id()
        } else {
            self.guest.get_or_insert_with(|| super::avatar3d::guest_texture(p.ctx()).0).id()
        };
        for (u, padding) in [(8., 0.), (40., 1.5)] {
            let rect = Rect::from_min_size(pos, vec2(32., 32.)).expand(padding);
            p.image(texture, rect, box_at(u / 64., 8. / 64., 8. / 64., 8. / 64.), Color32::WHITE);
        }
    }
}
