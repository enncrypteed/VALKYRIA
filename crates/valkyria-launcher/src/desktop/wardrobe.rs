//! Local outfits are shared with the game through the selected game directory.
use super::*;
use valkyria_ui::overlay_ui::wardrobe::{GEAR, bundled};
use glam::{Vec3, vec3};
use valkyria_models::mobs::player::{self, PlayerAnimState};
use valkyria_ui::overlay_ui::wardrobe::{ITEMS, Item, Item::*, Outfit, SavedWardrobe};

// Share model geometry with the overlay but draw the large tiles on demand.
#[path = "wardrobe_tiles.rs"]
mod tiles;
const N: usize = 384;
const RASTER_SIDE: usize = 640;
const CAPES: usize = 5;
const REAR: f32 = 174.;
const WINGS: usize = 1;
const BACK: usize = 2;
const HATS: usize = 3;
const WING_VIEW: f32 = 159.;
use super::buttons::{CONTROL_RADIUS, PANEL_RADIUS as CARD_RADIUS};
const TILT: f32 = 0.12;
const MODEL_SCALE: f32 = 0.387;

fn model_center(zoom: f32) -> f32 {
    1.035 + (zoom - 1.).max(0.) * 0.34
}

// Size rows for a full 5:8 print, independent of the width needed for wings.
fn cape_grid(width: f32, height: f32, gap: f32, caption: f32, scale: f32) -> (usize, f32) {
    let target_height = (228. * scale).min(width * 0.46);
    let rows = ((height + gap) / (target_height + gap)).round().max(2.);
    let card_height = ((height + gap) / rows - gap).max(110.);
    let print_width = (card_height - caption - 10.) * 5. / 8.;
    let target = (print_width + 16.).max(96.);
    let cols = ((width + gap) / (target + gap)).round().max(2.) as usize;
    (cols, card_height)
}

type Upload = (u64, u32, u32, Vec<u8>);
#[path = "../../../valkyria-muninn/src/session/avatar_preview/wardrobe.rs"]
#[allow(dead_code)]
mod models;
#[path = "../../../valkyria-muninn/src/session/avatar_preview/headwear.rs"]
mod headwear;
#[path = "../../../valkyria-muninn/src/session/avatar_preview/inlay.rs"]
mod inlay;
#[path = "../../../valkyria-muninn/src/session/avatar_preview/feathers.rs"]
mod feathers;
#[path = "../../../valkyria-muninn/src/session/avatar_preview/compact.rs"]
mod compact;
#[path = "../../../valkyria-muninn/src/session/avatar_preview/dragon.rs"]
mod dragon;
#[path = "../../../valkyria-muninn/src/session/avatar_preview/studio_motion.rs"]
mod studio_motion;
#[path = "../../../valkyria-muninn/src/session/avatar_preview/prints.rs"]
#[allow(dead_code)]
mod prints;

const GROUPS: [&str;4]=["Capes","Wings","Back","Hats"];
fn category(item: Item) -> usize {
    if item.cape().is_some(){0}
    else if item.slot()==0{1}
    else if item.back_gear(){2}
    else {3}
}
fn sorted_catalog() -> &'static [Item] {
    static ALL:std::sync::OnceLock<Vec<Item>>=std::sync::OnceLock::new();
    ALL.get_or_init(||{
        let mut items:Vec<_>=catalog_items().collect();
        // Keep the catalogue order inside each category. Never renumber saved items.
        items.sort_by_key(|item|category(*item));
        items
    })
}

fn catalog_items() -> impl Iterator<Item=Item> {
    ITEMS.into_iter().chain(GEAR).chain(bundled()).filter(|item| !item.retired())
}


const START: u16 = 1200;
struct Closet {
    slots: [Outfit; 3],
    index: usize,
    credits: u16,
    selected: Item,
    trying: bool,
    filter: usize,
    yaw: f32,
    target: f32,
    zoom: f32,
}
impl Default for Closet {
    fn default() -> Self {
        Self {
            slots: [[None; 3]; 3],
            index: 0,
            credits: START,
            selected: Mochi,
            trying: true,
            filter: CAPES,
            yaw: REAR,
            target: REAR,
            zoom: 1.,
        }
    }
}
impl Closet {
    fn snapshot(&self) -> SavedWardrobe {
        SavedWardrobe {
            slots: self.slots,
            index: self.index,
            credits: self.credits,
            owned: [true; ITEMS.len()],
        }
    }
    fn restore(&mut self, saved: SavedWardrobe) {
        self.slots = saved.slots;
        self.credits = saved.credits;
        self.switch(saved.index);
        if let Some(item) = self.slots[self.index][1].or(self.slots[self.index][0]).or(self.slots[self.index][2]) {
            self.filter = match item.slot() { 0=>WINGS, 1 if item.cape().is_some()=>CAPES, _=>0 };
            self.select(item);
            self.trying = false;
        }
    }
    fn shown(&self, item: Item) -> bool {
        match self.filter {
            0 => true,
            CAPES => item.cape().is_some(),
            WINGS => item.slot() == 0,
            BACK => item.back_gear(),
            HATS => item.slot() == 2,
            _ => false,
        }
    }
    fn select(&mut self, item: Item) {
        self.selected = item;
        self.trying = true;
        self.zoom = 1.;
        let angle = match item.slot() { 0=>WING_VIEW, 1=>REAR, _=>-18. };
        self.target = self.yaw + (angle - self.yaw + 180.).rem_euclid(360.) - 180.;
    }
    fn filter(&mut self, n: usize) {
        self.filter = n;
        if !self.shown(self.selected) {
            if let Some(item) = catalog_items().find(|&it| self.shown(it)) {
                self.select(item);
            }
        }
    }
    fn worn(&self, item: Item) -> bool {
        self.slots[self.index][item.slot()] == Some(item)
    }
    fn stage_zoom(&self) -> f32 {
        // Leave extra space for the outermost feathers while the wings open.
        self.zoom
            * if self.preview()[0].is_some() {
                0.88
            } else {
                1.
            }
    }
    fn preview(&self) -> Outfit {
        let mut outfit = self.slots[self.index];
        if self.trying {
            outfit[self.selected.slot()] = Some(self.selected);
        }
        outfit
    }
    fn change(&mut self) {
        let item = self.selected;
        let piece = if self.worn(item) { None } else { Some(item) };
        self.slots[self.index][item.slot()] = piece;
        self.trying = false;
    }
    fn switch(&mut self, index: usize) {
        self.index = index;
        self.trying = false;
        self.zoom = 1.;
        let angle = if self.slots[index][1].is_some() {
            REAR
        } else if self.slots[index][0].is_some() {
            WING_VIEW
        } else {
            -18.
        };
        self.target = self.yaw + (angle - self.yaw + 180.).rem_euclid(360.) - 180.;
    }
}

// Positions are in tab units so resizing mid-slide keeps the highlight on its track.
struct TabSlide {
    from: f32,
    target: usize,
    start: f64,
}

impl TabSlide {
    const SECONDS: f64 = 0.18;

    fn settled(target: usize) -> Self {
        Self { from: target as f32, target, start: f64::NEG_INFINITY }
    }

    fn sample(&self, now: f64) -> (f32, f32) {
        let t = ((now - self.start) / Self::SECONDS).clamp(0., 1.) as f32;
        let remaining = (1. - t).powi(3);
        (self.target as f32 + (self.from - self.target as f32) * remaining, remaining)
    }

    fn advance(&mut self, target: usize, now: f64, animate: bool) -> (f32, f32) {
        if !animate {
            *self = Self::settled(target);
        } else if target != self.target {
            self.from = self.sample(now).0;
            self.target = target;
            self.start = now;
        }
        self.sample(now)
    }
}

#[derive(Default)]
pub(super) struct Room {
    tab_slide: Option<TabSlide>,
    demo_tabs: bool,
    pub(super) search: String,
    next_read: f64,
    save_error: bool,
    account: String,
    skin: Vec<u8>,
    skin_revision: u64,
    slim: bool,
    closet: Closet,
    texture: Option<TextureHandle>,
    tiles: tiles::Tiles,
    pixels: Vec<u8>,
    depth: Vec<f32>,
    last: Option<(Outfit, f32, f32, f32, bool)>,
    time: f32,
}
impl Room {
    #[cfg(test)]
    pub(super) fn summary(&self) -> (u16, usize, usize) {
        let c = &self.closet;
        (
            c.credits,
            c.index,
            c.slots[c.index].iter().flatten().count(),
        )
    }
    pub(super) fn demo_tabs(&mut self, frame: usize) {
        self.demo_tabs = true;
        let filter = match frame {
            36..84 => WINGS,
            84..132 => BACK,
            132..180 => HATS,
            180..228 => 0,
            _ => CAPES,
        };
        if self.closet.filter != filter {
            self.closet.filter(filter);
        }
    }

    pub(super) fn sample(&mut self, name: &str) {
        self.closet = Closet::default();
        let c = &mut self.closet;
        self.search.clear();
        match name {
            "All"|"LightAll"|"Groups"=>c.filter(0),
            "Wings"|"LightWings"=>c.filter(WINGS),
            "Gear"=>c.filter(BACK),
            "Hats"=>c.filter(HATS),
            "Roses"=>self.search="rose".into(),
            "Lotus" => c.select(Lotus),
            "BlackOutfit" => {
                c.filter(0);
                c.select(Aurora);
                c.change();
                c.select(Mochi);
                c.change();
            }
            "LightWardrobe" => {
                c.select(Summit);
            }
            "Koi" => {
                c.select(Koi);
            }
            "Back" => {
                c.filter(WINGS);
                c.select(Monarch);
                c.change();
            }
            _ => {}
        }
        c.yaw = c.target;
    }
    fn update(
        &mut self,
        ctx: &Context,
        game: &Path,
        id: &str,
        preview: Option<f32>,
        account_skin: Option<(u64, &[u8], bool)>,
        animate: bool,
    ) {
        let revision = account_skin.map_or(0, |v| v.0);
        if self.account != id || self.skin.is_empty() || self.skin_revision != revision {
            self.account = id.into();
            self.skin_revision = revision;
            (self.skin, self.slim) = account_skin.map(|(_, pixels, slim)| (pixels.to_vec(), slim))
                .unwrap_or_else(|| avatar3d::fitting_skin(game, id, preview.is_some()));
            self.last = None;
            crate::local_capes::load(&game.join("valk"));
        }
        let c = &mut self.closet;
        let dt = if self.demo_tabs {
            (preview.unwrap_or(self.time) - self.time).max(0.)
        } else {
            ctx.input(|i| i.stable_dt.min(0.06))
        };
        if let Some(t) = preview {
            self.time = t;
        } else if animate {
            self.time += dt;
            ctx.request_repaint_after(Duration::from_secs_f32(1. / 30.));
        }
        let delta = c.target - c.yaw;
        if animate && delta.abs() > 0.05 {
            c.yaw += delta * (1. - (-12. * dt).exp());
            ctx.request_repaint();
        } else {
            c.yaw = c.target;
        }
        let t = (self.time * 30.).floor() / 30.;
        let outfit = c.preview();
        let viewport=ctx.screen_rect().size()*ctx.pixels_per_point();
        let large=viewport.x>1650. && viewport.y>880.;
        let key = (outfit, c.yaw, c.zoom, t, large);
        if self.last == Some(key) {
            return;
        }
        self.last = Some(key);
        if large { self.render::<1024>(ctx,outfit,t); }
        else { self.render::<RASTER_SIDE>(ctx,outfit,t); }
    }

    fn render<const SIDE:usize>(&mut self,ctx:&Context,outfit:Outfit,t:f32){
        let c=&self.closet;
        let anim = PlayerAnimState {
            slim_arms: self.slim,
            age_in_ticks: t * 20.,
            head_yaw_deg: (1.1 * t).sin() * 5.,
            head_pitch_deg: (1.6 * t).sin() * 2.,
            ..Default::default()
        };
        let mut verts = Vec::new();
        let mut indices = Vec::new();
        player::build_player_mesh([0.; 3], &anim, &mut verts, &mut indices);
        let (sy, cy) = c.yaw.to_radians().sin_cos();
        let (sp, cp) = TILT.sin_cos();
        let zoom = c.stage_zoom();
        let scale = SIDE as f32 * MODEL_SCALE * zoom;
        let project = |[x, y, z]: [f32; 3]| {
            let u = x * cy + z * sy;
            let v = y - model_center(zoom);
            let w = z * cy - x * sy;
            vec3(
                SIDE as f32 * 0.5 + scale * u,
                SIDE as f32 * 0.5 + scale * (w * sp - v * cp),
                w * cp + v * sp,
            )
        };
        // Preserve the model's real depth while supersampling the screen axes.
        // Reuse the two full-size scratch planes for every frame.
        self.pixels.resize(4 * SIDE * SIDE, 0);
        self.depth
            .resize(SIDE * SIDE, f32::NEG_INFINITY);
        self.pixels.fill(0);
        self.depth.fill(f32::NEG_INFINITY);
        for q in indices.chunks_exact(3) {
            let face = [q[0], q[1], q[2]].map(|ix| verts[ix as usize]);
            let n = Vec3::from(face[0].normal);
            if !models::faces_camera(n, sy, cy, sp, cp) {
                continue;
            }
            let light = (0.80 + n.y * 0.18 + (n.z * cy - n.x * sy) * 0.15
                - (n.x * cy + n.z * sy) * 0.11)
                .clamp(0.52, 1.06);
            models::raster::<SIDE>(
                face.map(|v| project(v.pos)),
                face.map(|v| glam::Vec2::from(v.uv)),
                &self.skin,
                [light; 3],
                &mut self.pixels,
                &mut self.depth,
            );
        }
        models::equipped::<SIDE>(
            outfit,
            [anim.head_yaw_deg, anim.head_pitch_deg],
            t,
            0,
            0.,
            project,
            &mut self.pixels,
            &mut self.depth,
        );
        let image = ColorImage::from_rgba_unmultiplied([SIDE; 2], &self.pixels);
        if let Some(tex) = &mut self.texture {
            tex.set(image, TextureOptions::LINEAR);
        } else {
            self.texture = Some(ctx.load_texture("Wardrobe", image, TextureOptions::LINEAR));
        }
    }
}
fn tint(item: Item) -> Color32 {
    let [r, g, b] = item.details().1;
    Color32::from_rgb(r, g, b)
}
fn chip(ui: &Ui, r: Rect, id: &str, label: &str, selected: bool) -> bool {
    let pal = palette(ui);
    let response = hit(ui, r, id);
    let a = transition(
        ui.ctx(),
        response.id.with("hi"),
        response.hovered() || response.has_focus(),
        0.13,
    );
    let p = ui.painter();
    p.rect(
        r,
        CONTROL_RADIUS,
        if selected {
            pal.selected
        } else {
            pal.ink.gamma_multiply(0.038 + a * 0.06)
        },
        Stroke::new(
            1_f32,
            if selected || response.has_focus() {
                pal.primary.gamma_multiply(0.58)
            } else {
                pal.line.gamma_multiply(0.6)
            },
        ),
    );
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        semibold(if r.width() < 48. {
            11.
        } else if r.width() < 57. {
            12.
        } else {
            13.
        }),
        if selected {
            pal.ink
        } else {
            blend(pal.sub, pal.ink, 0.32 + a * 0.68)
        },
    );
    response.clicked()
}

impl Desktop {
    pub(super) fn wardrobe_page(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let pal = palette(ui);
        let p = ui.painter().clone();
        let id = self
            .session
            .active()
            .filter(|_| self.session.cfg.use_player_skin)
            .map_or("guest", |a| a.id.as_str());
        let room = &mut self.wardrobe;
        let local = self.preview.is_none() && self.session.can_save;
        let root = self.session.game_root.join("valk");
        let now = if room.demo_tabs { self.clock as f64 } else { ui.input(|i| i.time) };
        if local && (room.account != id || now >= room.next_read) {
            room.next_read = now + 1.;
            if room.account != id {
                room.closet = Closet::default();
            }
            match SavedWardrobe::load(&root) {
                Ok(saved) => {
                    if saved != room.closet.snapshot() {
                        room.closet.restore(saved);
                    }
                    room.save_error = false;
                }
                Err(_) => room.save_error = true,
            }
        }
        let before = room.closet.snapshot();
        let animate = room.demo_tabs || (self.session.cfg.animate_background && ui.input(|i| i.focused));
        room.update(
            ui.ctx(),
            &self.session.game_root,
            id,
            self.preview.as_ref().map(|_| self.clock),
            self.heads.wardrobe_skin(id),
            animate,
        );
        room.tiles.begin();
        let portrait = room.texture.as_ref().unwrap().id();
        // The portrait is batched before the buttons. Always paint the committed
        // state once more, including with background animation disabled.
        if ui.input(|i| {
            i.pointer.any_released() || i.key_pressed(Key::Enter) || i.key_pressed(Key::Space)
        }) {
            ui.ctx().request_repaint();
        }
        let t = room.time;
        let c = &mut room.closet;
        let small = h < 645. || w < 980.;
        let margin = if small { 21. } else { home::margin(w) };
        let top = if small { 83. } else { 97. };
        let bottom = h - if small { 8. } else { 10. };
        let scale = (w / 1460.).min(h / 860.).clamp(1.,1.24);
        let tabs_h = (36. * scale).round();
        let action_h = (42. * scale).round();
        let span = w - 2. * margin;
        let x = (w - span) * 0.5;
        let end = x + span;
        let right = (span * 0.345).clamp(280.,(h * 0.87).max(280.));
        let col = span - right - 16. * scale;
        let rx = end - right;
        let body = top + if small { 47. } else { 55. + 24.*(scale-1.) };
        let gap = if small { 5. } else { (7. * scale).round() };
        let title = pos2(x, top + 18.);
        p.text(
            title,
            Align2::LEFT_CENTER,
            "Wardrobe",
            semibold(if small { 24. } else { 29. * scale }),
            pal.ink,
        );
        let reset = box_at(end-90.,top,90.,38.);
        let restore = hit(ui,reset,"reset_outfits");
        let hot=transition(ui.ctx(),restore.id,restore.hovered()||restore.has_focus(),0.14);
        p.rect(reset,CONTROL_RADIUS,blend(buttons::surface(pal),pal.hover,hot*0.48),
            Stroke::new(1_f32,blend(buttons::edge(pal),pal.accent,hot*0.58)));
        glyph(&p,"Reset",reset.left_center()+vec2(20.,0.),16.,pal.accent);
        p.text(reset.center()+vec2(10.,0.),Align2::CENTER_CENTER,"Reset",semibold(13.),pal.ink);
        if restore.clicked() {
            *c = Closet::default();
            room.search.clear();
        }
        let width=(span*0.34).clamp(224.,284.*scale);
        let search = box_at(reset.left()-12.-width,top,width,38.);
        if room.save_error {
            p.text(pos2(search.left()-16.,top+18.),Align2::RIGHT_CENTER,"Local save failed",semibold(14.),pal.red);
        }
        let mut reset_scroll=search::search_field_with_radius(ui,search,&mut room.search,"Search cosmetics",CONTROL_RADIUS);
        let query = room.search.trim().to_ascii_lowercase();
        const FILTERS: [(usize, &str); 5] = [
            (0, "All"), (CAPES, "Capes"), (WINGS, "Wings"),
            (BACK, "Back"), (HATS, "Hats"),
        ];
        let tabs=box_at(x,body,col,tabs_h);
        p.rect(tabs, CARD_RADIUS, buttons::surface(pal), Stroke::new(1_f32, buttons::edge(pal)));
        let tab = (col - 6.) / FILTERS.len() as f32;
        let tab_rect = |i: f32| box_at(x + 3. + i * tab, body + 3., tab, tabs_h - 6.);
        let controls: [_; FILTERS.len()] = std::array::from_fn(|i| {
            let (category, label) = FILTERS[i];
            let r = tab_rect(i as f32);
            let btn = hit(ui, r, &format!("store-{category}"));
            if btn.clicked() {
                c.filter(category);
                reset_scroll = true;
            }
            (r, btn, label)
        });
        let index = FILTERS.iter().position(|&(id, _)| id == c.filter).unwrap_or(0);
        let slide = room.tab_slide.get_or_insert_with(|| TabSlide::settled(index));
        let changed = slide.target != index;
        let (position, remaining) = slide.advance(index, now, room.demo_tabs || (animate && self.preview.is_none()));
        if remaining > 0. { ui.ctx().request_repaint(); }
        if changed { reset_scroll = true; }
        let radius = CONTROL_RADIUS - 1.;
        buttons::segment_fill(ui, tab_rect(position), radius, 1.);
        for (i, (r, btn, label)) in controls.into_iter().enumerate() {
            btn.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, i == index, label));
            let amount = (1. - (position - i as f32).abs()).max(0.);
            let ink = buttons::segment_label(ui, r, &btn, amount, radius);
            p.text(r.center(), Align2::CENTER_CENTER, label, semibold(if small {12.} else {13.5 * scale}), ink);
        }
        let results: Vec<_> = sorted_catalog().iter().copied()
            .filter(|&item| c.shown(item) && item.details().0.to_ascii_lowercase().contains(&query))
            .collect();
        if !query.is_empty() && !results.contains(&c.selected)
            && let Some(&first) = results.first() {
            c.select(first);
            ui.ctx().request_repaint();
        }
        let count = results.len();
        if count == 0 {
            p.text(
                pos2(x + col * 0.5, body + 88.),
                Align2::CENTER_CENTER,
                "No matches in this category",
                medium(14.),
                pal.sub,
            );
        }
        let target_width = (w*0.088).clamp(164.,228.);
        let cols = ((col+gap)/target_width).floor().max(2.) as usize;
        let grid_y=body+tabs_h+gap;
        let cw=(col+gap)/cols as f32-gap;
        let slot_h=if small {52.}else{66.*scale};
        let grid_h=bottom-grid_y-slot_h-gap;
        let grouped=c.filter==0;
        let heading=if grouped {if small{25.}else{31.*scale}} else {0.};
        let aspect=if c.filter==WINGS {0.98} else {1.19};
        let visible_rows=((grid_h-heading+gap)/(cw*aspect+gap)).round().max(2.);
        let ch=((grid_h-heading+gap)/visible_rows-gap).max(110.);
        let caption = if small { 26. } else { 31. * scale };
        let prints = cape_grid(col, grid_h - heading, gap, caption, scale);
        // Force a new row at each category boundary, even when the previous row was short.
        let mut y=0.;
        let mut groups=Vec::new();
        let mut positions=Vec::with_capacity(count);
        for entries in results.chunk_by(|a,b|!grouped||category(*a)==category(*b)){
            if grouped{
                groups.push((y,GROUPS[category(entries[0])],entries.len()));
                y+=heading;
            }
            let (columns, ch) = if entries[0].cape().is_some() { prints } else { (cols, ch) };
            let pitch = (col + gap) / columns as f32;
            for (i, &item) in entries.iter().enumerate() {
                let offset = vec2((i % columns) as f32 * pitch, y + (i / columns) as f32 * (ch + gap));
                positions.push((item, offset, pitch - gap, ch));
            }
            y += entries.len().div_ceil(columns) as f32 * (ch + gap);
        }
        let grid = box_at(x, grid_y, col + 8., grid_h);
        let mut shop = ui.new_child(UiBuilder::new().id_salt(("shop", c.filter)).max_rect(grid));
        let mut scroll=ScrollArea::vertical().id_salt("inventory").auto_shrink([false,false]);
        if reset_scroll { scroll=scroll.vertical_scroll_offset(0.); }
        scroll.show(&mut shop,|ui| {
                let direction = (index as f32 - slide.from).signum();
                let base = ui.cursor().min + vec2((direction * 12. * scale * remaining).round(), 0.);
                ui.set_min_size(vec2(col,(y-gap).max(0.)));
                ui.set_clip_rect(ui.clip_rect().intersect(box_at(x, grid_y, col, grid_h)));
                ui.multiply_opacity(1. - 0.55 * remaining);
                for (offset,title,total) in groups {
                    let point=base+vec2(4.,offset+heading*0.46);
                    let text=ui.painter().text(point,Align2::LEFT_CENTER,title,semibold(13.5*scale),pal.ink);
                    let count=ui.painter().text(text.right_center()+vec2(9.,0.),Align2::LEFT_CENTER,
                        total.to_string(),medium(12.*scale),pal.sub);
                    ui.painter().hline(count.right()+12. ..=base.x+col-3.,point.y,Stroke::new(1_f32,buttons::edge(pal)));
                }
                for (item, offset, cw, ch) in positions {
                    let pos = base + offset;
                    let r = Rect::from_min_size(pos, vec2(cw, ch));
                    if !ui.is_rect_visible(r) { continue; }
                    let b = hit(ui, r, &format!("piece-{item:?}"));
                    let over = transition(
                        ui.ctx(),
                        b.id.with("over"),
                        b.hovered() || b.has_focus(),
                        0.15,
                    );
                    if b.clicked() {
                        c.select(item);
                    }
                    let on = c.selected == item;
                    let (name, _) = item.details();
                    let ink = tint(item);
                    let paint = &buttons::scrolling(ui,r);
                    let accent = if pal.light {
                        blend(ink, Color32::BLACK, 0.43)
                    } else {
                        ink
                    };
                    let base = blend(buttons::surface(pal), ink, if on {0.15} else {0.018 + over * 0.075});
                    paint.rect(
                        r.shrink(1.),
                        CARD_RADIUS,
                        base,
                        Stroke::new(
                            if on { 1.8_f32 } else { 1_f32 },
                            if on {
                                accent
                            } else if b.has_focus() {
                                pal.primary
                            } else {
                                blend(buttons::edge(pal), ink, over * 0.5)
                            },
                        ),
                    );
                    pointer_glow(paint, r.shrink(2.), CARD_RADIUS - 1., &b, accent, over * 0.11);
                    let cape = item.cape().is_some();
                    let worn = c.worn(item);
                    let footer = if worn { caption + 14. } else { caption };
                    let art = ch - footer;
                    let center = pos + vec2(cw * 0.5, art * 0.5);
                    if !pal.light {
                        let [red, g, b, _] = ink.to_array();
                        rooftop::glow(
                            &paint.with_clip_rect(paint.clip_rect().intersect(r.shrink(5.))),
                            center,
                            vec2(cw * 0.6, art * 0.6),
                            [red / 6, g / 6, b / 6],
                        );
                    }
                    let media = if cape {
                        vec2(cw - 10., art - 10.)
                    } else {
                        vec2(cw - 16., art - 12.) * (0.94 + 0.06 * over)
                    };
                    room.tiles.draw(paint, item, Rect::from_center_size(center, media));
                    let mid = r.center().x;
                    let size = if small { 12. } else { 13. * scale };
                    let measured = paint.layout_no_wrap(name.into(), semibold(size), pal.ink).size().x;
                    let size = (size * ((cw - 10.) / measured.max(1.)).min(1.)).max(11.);
                    let mut job = egui::text::LayoutJob::simple(name.into(), semibold(size), pal.ink, cw - 10.);
                    job.wrap.max_rows = 1;
                    job.wrap.break_anywhere = true;
                    let text = paint.layout_job(job);
                    if text.elided {
                        b.on_hover_text(name);
                    }
                    let label = pos2(mid, r.top() + art + caption * 0.5);
                    paint.galley(label - text.size() * 0.5, text, pal.ink);
                    if worn {
                        paint.text(label + vec2(0., 14.), Align2::CENTER_CENTER, "Wearing", medium(11.), pal.green);
                    }
                }
            });

        let item = c.selected;
        let color = tint(item);
        let center = rx + right * 0.5;
        let room_width = right - 8.;
        let pad = if small { 10. } else { 14. };
        let action_y = bottom - pad - action_h;
        let stage_top = grid_y + 4.;
        p.rect(
            box_at(rx, grid_y, right, bottom - grid_y),
            CARD_RADIUS,
            blend(buttons::surface(pal), color, 0.047),
            Stroke::new(1_f32, buttons::edge(pal)),
        );
        p.rect(box_at(rx, body, right - 75.*scale, tabs_h), CONTROL_RADIUS, buttons::surface(pal),Stroke::new(1_f32,buttons::edge(pal)));
        p.text(
            pos2(rx + (right - 75.*scale) * 0.5, body + tabs_h*0.5),
            Align2::CENTER_CENTER,
            format!("Outfit {}", c.index + 1),
            semibold(14.*scale),
            pal.ink,
        );
        for (label, offset, step) in [("<", 2., 2), (">", 1., 1)] {
            if chip(
                ui,
                box_at(end - offset * 37.*scale + 5.*scale, body, 32.*scale, tabs_h),
                label,
                label,
                false,
            ) {
                c.switch((c.index + step) % 3);
            }
        }
        let stage = box_at(
            center - room_width * 0.5,
            stage_top,
            room_width,
            action_y - stage_top - 12.,
        );
        let orbit = ui
            .interact(stage, ui.id().with("portrait"), Sense::drag())
            .on_hover_cursor(CursorIcon::Grab);
        if orbit.dragged() {
            c.yaw += orbit.drag_delta().x * 0.76;
            c.target = c.yaw;
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
        if orbit.hovered() {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            c.zoom = (c.zoom + wheel * 0.0025).clamp(0.7, 1.42);
            if wheel != 0. {
                ui.ctx().request_repaint();
            }
        }
        let side = (stage.height() * 0.99)
            .min(room_width * if c.preview()[0].is_some() { 1. } else { 1.19 });
        let mid = pos2(center, stage.center().y);
        let actor = p.with_clip_rect(stage);
        let [red, g, b, _] = color.to_array();
        if !pal.light {
            rooftop::glow(
                &p.with_clip_rect(stage.expand2(vec2(7., 0.))),
                mid,
                vec2(room_width * 0.65, stage.height() * 0.72),
                [red / 4, g / 4, b / 4],
            );
        }
        for i in 0..32 {
            let u = ((i * 43) % 97) as f32 / 97.;
            let phase = (i as f32 + t * 0.8).sin();
            let v = ((i * 23) % 101) as f32 / 101.;
            let pt = mid
                + vec2(
                    (u - 0.5) * room_width * 0.94,
                    (v - 0.5) * side * 0.95 + phase * 6.,
                );
            actor.circle_filled(
                pt,
                1.05 + 0.38 * phase,
                blend(pal.ink, color, 0.42).gamma_multiply(0.43 + 0.2 * phase),
            );
        }
        {
            let zoom = c.stage_zoom();
            let projected = side * MODEL_SCALE * zoom;
            let foot = mid + vec2(0., projected * model_center(zoom) * TILT.cos());
            let portrait_rect = Rect::from_center_size(mid, Vec2::splat(side));
            // The stand and the feet leave the frame together when zooming in.
            rooftop::platform(&actor.with_clip_rect(stage.intersect(portrait_rect)), foot, projected / 16.);
            actor.image(
                portrait,
                portrait_rect,
                box_at(0., 0., 1., 1.),
                Color32::WHITE,
            );
        }
        let slots = box_at(x, bottom - slot_h, col, slot_h);
        p.rect(slots, CARD_RADIUS, buttons::surface(pal), Stroke::new(1_f32, buttons::edge(pal)));
        let slot_w = slots.width() / 3.;
        for (slot, title) in ["Wings", "Back", "Head"].into_iter().enumerate() {
            let card = box_at(x + slot as f32 * slot_w, slots.top(), slot_w, slot_h);
            if slot > 0 {
                p.vline(card.left().round(), card.top() + 8. ..=card.bottom() - 8.,
                    Stroke::new(1_f32, buttons::edge(pal)));
            }
            let r = card.shrink2(vec2(9., 3.));
            let piece = c.slots[c.index][slot];
            let side = (slot_h - 15.).min(if small { 53. } else { 74. });
            let thumb = Rect::from_center_size(
                pos2(r.left() + side * 0.5, r.center().y),
                Vec2::splat(side),
            );
            let select = hit(
                ui,
                box_at(card.left(), card.top(), slot_w - if piece.is_some() { 40. } else { 0. }, slot_h),
                &format!("slot-{slot}"),
            );
            let over = transition(ui.ctx(), select.id.with("over"), select.hovered() || select.has_focus(), 0.12);
            p.rect_filled(card.shrink(2.), CONTROL_RADIUS, pal.accent.gamma_multiply(0.08 * over));
            p.rect(
                thumb,
                CONTROL_RADIUS,
                blend(pal.ink.gamma_multiply(0.055), pal.selected, over),
                Stroke::new(1_f32, buttons::edge(pal)),
            );
            if let Some(piece) = piece {
                room.tiles.draw(&p,piece,thumb.shrink(3.));
                let del =
                    Rect::from_center_size(r.right_center() - vec2(14., 0.), Vec2::splat(27.));
                let remove = hit(ui, del, &format!("clear-{slot}")).on_hover_text("Remove");
                glyph(
                    &p,
                    "Trash",
                    del.center(),
                    15.,
                    if remove.hovered() { pal.red } else { pal.sub },
                );
                if remove.clicked() {
                    c.slots[c.index][slot] = None;
                    c.trying = false;
                }
            } else {
                p.text(
                    thumb.center(),
                    Align2::CENTER_CENTER,
                    "+",
                    medium(22.),
                    blend(pal.sub, pal.accent, over),
                );
            }
            let at = thumb.right_center() + vec2(10., 0.);
            p.text(
                at - vec2(0., 9.),
                Align2::LEFT_CENTER,
                title,
                medium(12.),
                pal.sub,
            );
            let label=piece.map_or("Empty", |v| v.details().0);
            let limit=(r.right()-at.x-if piece.is_some(){28.}else{0.}).max(14.);
            let mut job=egui::text::LayoutJob::simple(label.into(),semibold(if small{12.}else{14.}),pal.ink,limit);
            job.wrap.max_rows=1;
            job.wrap.break_anywhere=true;
            let layout=p.layout_job(job);
            p.galley(at+vec2(0.,9.-layout.size().y*0.5),layout,pal.ink);
            let select=select.on_hover_text(label);
            if select.clicked() {
                room.search.clear();
                c.filter(match slot { 0=>WINGS, 1 if piece.is_some_and(Item::back_gear)=>BACK,1=>CAPES,_=>HATS });
                if let Some(piece) = piece {
                    c.select(piece);
                }
            }
        }
        let (name, _) = item.details();
        let action = if c.worn(item) { format!("Remove {name}") } else { format!("Wear {name}") };
        let button = box_at(rx + pad, action_y, right - pad * 2., action_h);
        let b=hit(ui,button,"wear");
        if b.clicked() { c.change(); }
        let (button,_)=buttons::primary_with_radius(ui,button,&b,CONTROL_RADIUS);
        p.text(button.center(),Align2::CENTER_CENTER,action,semibold(14.*scale),pal.on_primary);
        if local && c.snapshot() != before {
            room.save_error = c.snapshot().save(&root).is_err();
            room.next_read = now + 1.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn head_front_stays_opaque_without_reverse_hat_pixels() {
        let ctx = Context::default();
        let mut room = Room::default();
        room.closet.trying = false;
        let mut pixels = vec![0; 64*64*4];
        for y in 0..16 {
            for x in 0..32 {
                pixels[(y*64+x)*4..(y*64+x+1)*4].copy_from_slice(&[200, 30, 10, 255]);
            }
        }
        // Only the back of the hat is blue. It must not peek through the front.
        for y in 8..16 {
            for x in 56..64 {
                pixels[(y*64+x)*4..(y*64+x+1)*4].copy_from_slice(&[0, 0, 240, 255]);
            }
        }
        room.skin = pixels;
        let _ = ctx.run(Default::default(), |ctx| {
            for angle in [0., 90., 180., 270., 360.] {
                room.closet.yaw = angle;
                room.render::<384>(ctx, Default::default(), 0.);
                let head = room.pixels.chunks_exact(4);
                let blue = head.clone().filter(|p| p[2] > 100).count();
                assert!(head.filter(|p| p[3] == 255).count() > 4000);
                if angle == 180. { assert!(blue > 2000); }
                if angle == 0. || angle == 360. { assert_eq!(blue, 0); }
            }
        });
    }

    #[test]
    fn stationary_wardrobe_repaints_on_relogin_and_account_switch() {
        let ctx = Context::default();
        let mut room = Room::default();
        room.closet.trying = false;
        let mut heads = Heads::default();
        let a = "ms:00000000-0000-4000-8000-000000000001";
        let b = "ms:00000000-0000-4000-8000-000000000002";
        let _ = ctx.run(Default::default(), |ctx| {
            let paint = |room: &mut Room, heads: &Heads, id| {
                room.update(ctx, Path::new("."), id, Some(0.), heads.wardrobe_skin(id), false);
            };
            assert!(heads.wardrobe_skin(a).is_none());
            paint(&mut room, &heads, a);
            for (id, rgb, slim) in [(a, [211, 2, 4], false), (b, [3, 5, 194], true),
                (a, [206, 3, 2], true), (a, [6, 198, 8], false)] {
                let pixels = [rgb[0], rgb[1], rgb[2], 255].repeat(64*64);
                heads.install(ctx, avatar3d::account_id(id).unwrap(), pixels.clone(), slim);
                paint(&mut room, &heads, id);
                assert_eq!(room.skin, pixels);
                assert_eq!(room.slim, slim);
                let [w, h] = room.texture.as_ref().unwrap().size();
                let center = 4 * ((h / 2) * w + w / 2);
                let ch = rgb.iter().position(|v| *v > 100).unwrap();
                assert!(room.pixels[center+ch] > 60, "{id} {w}x{h} {:?}", &room.pixels[center..center+4]);
            }
            paint(&mut room, &heads, b);
            assert!(room.slim);
            assert_eq!(room.skin[2], 194);
        });
    }

    #[test]
    fn tab_slide_retargets_from_current_position_and_respects_reduced_motion() {
        let mut slide = TabSlide::settled(1);
        assert_eq!(slide.advance(1, 0., true), (1., 0.));
        assert_eq!(slide.advance(4, 0., true), (1., 1.));
        let mid = TabSlide::SECONDS * 0.5;
        let (position, remaining) = slide.advance(4, mid, true);
        assert!(position > 1. && position < 4. && remaining > 0. && remaining < 1.);
        assert_eq!(slide.advance(0, mid, true).0, position);
        assert_eq!(slide.advance(0, 0.3, true), (0., 0.));
        assert_eq!(slide.advance(3, 0.4, false), (3., 0.));
        assert_eq!(slide.advance(3, 0.41, true), (3., 0.));
    }

    #[test]
    fn cape_grid_fills_the_card_without_cropping_the_print() {
        for (width, height, gap, caption, scale) in [
            (506., 292., 6., 26., 1.),
            (688., 429., 10., 31., 1.),
            (1124., 612., 12., 34., 1.09),
            (1500., 1010., 16., 38., 1.24),
        ] {
            let (cols, h) = cape_grid(width, height, gap, caption, scale);
            let w = (width + gap) / cols as f32 - gap;
            let print_h = (h - caption - 10.).min((w - 10.) * 8. / 5.);
            assert!(print_h * 5. / 8. >= w * 0.65);
            assert!(print_h >= h * 0.70);
            if width == 688. {
                assert_eq!(cols, 5);
                assert!(print_h >= 168.);
            }
        }
    }

    #[test]
    fn garden_prints_stay_in_capes_and_all() {
        let mut c = Closet::default();
        for filter in [CAPES, 0] {
            c.filter(filter);
            let visible: Vec<_> = catalog_items().filter(|&item| item.garden() && c.shown(item)).collect();
            assert_eq!(visible, [Poppy, Solstice, Lotus, Bells]);
            assert!(Wisteria.retired() && Hanami.retired());
        }
    }

    #[test]
    fn category_selection_and_preview_preserve_the_other_slot() {
        let mut c = Closet::default();
        let shown = |c: &Closet| {
            catalog_items()
                .filter(|&item| c.shown(item))
                .collect::<Vec<_>>()
        };
        assert_eq!(shown(&c).len(), 179);
        assert!(!shown(&c).contains(&Ivory));
        assert_eq!(c.preview(), [None, Some(Mochi), None]);
        assert_eq!(c.yaw, REAR);
        c.change();
        c.filter(WINGS);
        assert_eq!(shown(&c).len(), 33);
        assert!(shown(&c).contains(&Aurora));
        assert_eq!(c.preview(), [Some(Aurora), Some(Mochi), None]);
        assert!(c.target > 145.);
        c.change();
        c.select(Summit);
        assert_eq!(c.preview(), [Some(Aurora), Some(Summit), None]);
        assert!(c.worn(Mochi));
        c.change();
        assert!(c.worn(Summit) && !c.worn(Mochi));
    }

    #[test]
    fn all_groups_preserve_item_identity_and_order() {
        let items=sorted_catalog();
        assert_eq!(items.len(),catalog_items().count());
        assert!(items.windows(2).all(|p| category(p[0])<=category(p[1])));
        for n in 0..GROUPS.len(){
            let expected:Vec<_>=catalog_items().filter(|&i|category(i)==n).collect();
            let shown:Vec<_>=items.iter().copied().filter(|&i|category(i)==n).collect();
            assert!(!shown.is_empty());
            assert_eq!(shown,expected);
        }
    }

    #[test]
    fn gear_filters_are_disjoint_and_complete() {
        let mut c = Closet::default();
        for (category,count) in [(CAPES,179),(BACK,15),(HATS,28),(WINGS,33)] {
            c.filter(category);
            assert_eq!(catalog_items().filter(|&item|c.shown(item)).count(),count);
        }
    }

    #[test]
    fn all_items_are_free_and_outfits_are_independent() {
        let mut c = Closet::default();
        for item in ITEMS {
            c.select(item);
            assert_eq!(c.preview()[item.slot()], Some(item));
        }
        assert_eq!(c.credits, START);
        assert_eq!(c.slots[0], [None; 3]);
        c.select(Mochi);
        c.change();
        c.select(Seraph);
        c.change();
        c.select(Koi);
        c.change();
        assert_eq!(c.credits, START);
        assert!(c.worn(Koi));
        c.switch(1);
        assert_eq!(c.preview(), [None; 3]);
        c.select(Seraph);
        c.change();
        assert_eq!(c.credits, START);
        c.change();
        assert!(!c.worn(Seraph));
        c.switch(0);
        assert_eq!(c.preview(), [Some(Seraph), Some(Koi), None]);
        c.filter(0);
        assert!(c.shown(Koi));
        assert!(c.shown(Monarch) && c.shown(Summit));
    }
}

#[test]
#[ignore]
fn profile_wardrobe_orbit() {
    let ctx = Context::default();
    let mut room = Room::default();
    room.closet.select(Seraph);
    let mut times = Vec::new();
    for frame in 0..41 {
        room.closet.yaw = frame as f32 * 7.;
        let start = std::time::Instant::now();
        let _ = ctx.run(Default::default(), |ctx| {
            room.update(
                ctx,
                Path::new("."),
                "fixture",
                Some(frame as f32 / 30.),
                None,
                false,
            );
        });
        if frame > 0 {
            times.push(start.elapsed().as_micros());
        }
    }
    times.sort();
    println!("wardrobe orbit, us: median {} p95 {}", times[20], times[37]);
}
