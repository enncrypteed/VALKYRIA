//! Manrope and Lucide share one pinned, linearly sampled overlay texture.
//! Overlay labels use pixel-sized masks. The lower shelves hold the native icon sizes.

mod symbol;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont, VariableFont};
use std::collections::HashMap;
pub(crate) use symbol::Symbol;

use crate::quad::UiDrawList;

/// Pinned `ScreenTexture::DynamicUiIcon` sentinel key (`"HIL_FONT"`) sampled with
/// `LinearClamp` in both `wgpu` and `VkFast` so scaled UI text stays razor-smooth.
pub const PINNED_MODERN_FONT_ATLAS_KEY: u64 = 0x4849_4C5F_464F_4E54;

// Keep half-pixel spacing through the desktop search and toolbar sizes.
const ATLAS_DIM: u32 = 2688;
const RASTER_PX: f32 = 32.0;
const TILE: u32 = 64;
const SYMBOL_Y: u32 = ATLAS_DIM - 3 * TILE;
const LARGE_Y: u32 = SYMBOL_Y - 656;
const TEXT_BOTTOM: u32 = LARGE_Y - 2 * TILE;
const LARGE_SIZES: [u32;9] = [28,32,36,40,44,48,52,56,60];
const NATIVE: &[u8] = include_bytes!("../assets/lucide-sizes.a8");
const SYMBOL_COUNT: u32 = (MASKS.len()/4096) as u32;

fn shelf_height(side:u32)->u32 {
    SYMBOL_COUNT.div_ceil(ATLAS_DIM/side)*side
}
fn shelf_position(index:u32,side:u32,top:u32)->(u32,u32) {
    let columns=ATLAS_DIM/side;
    (index%columns*side,top+index/columns*side)
}
pub(crate) fn symbol_size(size:f32)->f32 {
    if !(11.0..=66.).contains(&size) {return size.round().max(1.);}
    if size<=25. { return ((size/2.).round()*2.).clamp(12.,24.); }
    ((size/4.).round()*4.).clamp(28.,64.)
}
const ICON_SIZES: [u32; 7] = [12, 14, 16, 18, 20, 22, 24];
const MASKS: &[u8] = include_bytes!("../assets/lucide.a8");
const MARK_WIDTH: u32 = TILE * 5;
const MARK: &[u8; (MARK_WIDTH * TILE) as usize] = include_bytes!("../assets/valkyria.a8");
/// The same 320 x 64 alpha mask used by the game menu and HUD.
pub fn menu_wordmark() -> &'static [u8] {
    MARK
}

/// Shared 64 x 64 menu symbols, independent of the game's GPU atlas layout.
pub fn menu_icon(name: &str) -> Option<&'static [u8]> {
    Some(menu_symbol(name)?.mask())
}

pub fn menu_icon_uv(name:&str,size:f32)->Option<[f32;4]> {
    Some(menu_symbol(name)?.at_size(size))
}

fn menu_symbol(name:&str)->Option<Symbol> {
    let symbol = match name {
        "Night" => Symbol::TimeChanger,
        "Theme" => Symbol::ColorCorrection,
        "Enabled" => Symbol::Enabled,
        "Grid" => Symbol::Grid,
        "Layout" => Symbol::Layout,
        "Sword" => Symbol::Sword,
        "Eye" => Symbol::Eye,
        "User" => Symbol::User,
        "Lock" => Symbol::Lock,
        "Plus" => Symbol::Plus,
        "Gear" => Symbol::Gear,
        "Back" => Symbol::Back,
        "Reset" => Symbol::Reset,
        "Search" => Symbol::Search,
        "Clock" => Symbol::Clock,
        "Star" => Symbol::Star,
        "Close" => Symbol::Close,
        "Box" => Symbol::ItemPhysics,
        "Chat" => Symbol::ChatTweaks,
        "Photo" => Symbol::Picture,
        "Snow" => Symbol::WeatherChanger,
        _ => return None,
    };
    Some(symbol)
}

/// A fixed abstract mask in place of the wing and lettering. No text or
/// identifying texture is submitted for the masked lockup.
pub(crate) fn private_mark(d: &mut UiDrawList, center: [f32;2], height: f32, ink: [f32;4]) {
    let unit = height / 10.;
    for (i, bits) in [5, 3, 6, 5, 7, 2, 5, 6].into_iter().enumerate() {
        let x = center[0] + (i as f32 - 3.5) * 4.3 * unit;
        for row in 0..3 {
            let y = center[1] + (row as f32 - 1.) * 3.5 * unit;
            let mut color = ink;
            if bits & (1 << row) == 0 { color[3] *= 0.19; }
            d.push_circle(x.round(), y.round(), (1.28 * unit).max(0.65), color);
        }
    }
}

// The first tile on the final atlas row is reserved for the full-color wing.
pub(crate) fn wing_uv() -> [f32;4] {
    [0, ATLAS_DIM - TILE, TILE, ATLAS_DIM].map(|v| v as f32 / ATLAS_DIM as f32)
}
pub(crate) fn wordmark_uv() -> [f32; 4] {
    [ATLAS_DIM - MARK_WIDTH, ATLAS_DIM - TILE, ATLAS_DIM, ATLAS_DIM].map(|v| v as f32 / ATLAS_DIM as f32)
}
// Area-filter the 320x64 wordmark for common menu sizes. The empty
// right end of the small-symbol rows holds all levels in the same texture.
const LOGO_LEVELS: [(u32, u32, u32); 11] = [
    (1540, 0, 14), (1616, 0, 16), (1702, 0, 18), (1798, 0, 20), (1904, 0, 22),
    (1540, 26, 24), (1666, 26, 26), (1802, 26, 28),
    (1540, 61, 30), (1696, 61, 32), (1862, 61, 36),
];
const _: () = assert!(MASKS.len() / (TILE * TILE) as usize * 24 < 1540);
pub(crate) fn logo_at_height(height: f32) -> ([f32; 4], f32) {
    if height > 48. {
        return (wordmark_uv(), height.round());
    }
    let &(x, y, h) = LOGO_LEVELS.iter().min_by_key(|(_, _, h)| h.abs_diff(height.round() as u32)).unwrap();
    let top = y + TEXT_BOTTOM;
    ([x, top, x + 5 * h, top + h].map(|p| p as f32 / ATLAS_DIM as f32), h as f32)
}
const _: () = assert!(MASKS.len() + MARK.len() <= ((ATLAS_DIM - SYMBOL_Y) * ATLAS_DIM) as usize);

fn tile_origin(n: u32) -> (u32, u32) {
    let columns = ATLAS_DIM / TILE;
    (n % columns * TILE, SYMBOL_Y + n / columns * TILE)
}

impl Symbol {
    pub(crate) fn mask(self) -> &'static [u8] {
        let start = self as usize * (TILE * TILE) as usize;
        &MASKS[start..start + (TILE * TILE) as usize]
    }

    pub(crate) fn at_size(self, size: f32) -> [f32; 4] {
        let target=symbol_size(size) as u32;
        for (start,levels) in [(TEXT_BOTTOM,ICON_SIZES.as_slice()),(LARGE_Y,LARGE_SIZES.as_slice())] {
            let mut y=start;
            for &side in levels {
                if target==side {
                    let (x,top)=shelf_position(self as u32,side,y);
                    return [x,top,x+side,top+side].map(|n|n as f32/ATLAS_DIM as f32);
                }
                y+=shelf_height(side);
            }
        }
        self.uv()
    }

    pub(crate) fn uv(self) -> [f32; 4] {
        let (x, y) = tile_origin(self as u32);
        [x, y, x + TILE, y + TILE].map(|v| v as f32 / ATLAS_DIM as f32)
    }
}

// The unused strip to the right of the wordmarks fits three rows of
// small transport masks. Previous uses the mirrored skip UVs.
#[derive(Clone, Copy)]
pub(crate) enum PlaybackMark { Play, Pause, Skip }
const PLAYBACK_SIZES: [u32; 11] = [12,14,16,18,20,22,24,28,32,36,40];
impl PlaybackMark {
    fn origin(self, side: u32) -> (u32,u32) {
        let x = 2080 + PLAYBACK_SIZES.iter().take_while(|&&n| n < side).sum::<u32>();
        (x, TEXT_BOTTOM + self as u32 * 40)
    }

    pub(crate) fn uv(self, size: f32, mirror: bool) -> (f32, [f32;4]) {
        let side = symbol_size(size).clamp(12.,40.) as u32;
        let (x,y) = self.origin(side);
        let mut uv = [x,y,x+side,y+side];
        if mirror { uv.swap(0,2); }
        (if (11. ..=41.).contains(&size) { side as f32 } else { size.round().max(1.) }, uv.map(|v| v as f32 / ATLAS_DIM as f32))
    }

    // Distance from the inner triangle or bar, expanded by a round stroke.
    fn distance(self, x: f32, y: f32) -> f32 {
        let bar = |dx: f32| dx.hypot((y - 5.2).max(0.)) - 1.85;
        let triangle = |x: f32, half: f32| {
            let t = ((x * 10. + (half-y)*half)/(100.+half*half)).clamp(0.,1.);
            let slope = (x-10.*t).hypot(y-half*(1.-t));
            let left = x.hypot((y-half).max(0.));
            if x >= 0. && y <= half*(1.-x/10.) { -1.6 }
            else { slope.min(left)-1.6 }
        };
        match self {
            Self::Pause => bar(x.abs()-3.55),
            Self::Play => triangle(x+4.0,6.1),
            Self::Skip => triangle(x+7.0,5.6).min(bar(x-6.9)),
        }
    }
}

fn install_symbols(rgba: &mut [u8]) {
    let mut blit = |x: u32, y: u32, width: u32, mask: &[u8]| {
        for (row, line) in mask.chunks_exact(width as usize).enumerate() {
            let start = 4 * ((y as usize + row) * ATLAS_DIM as usize + x as usize);
            for (pixel, &alpha) in rgba[start..].chunks_exact_mut(4).zip(line) {
                pixel.copy_from_slice(&[255, 255, 255, alpha]);
            }
        }
    };
    for (n, mask) in MASKS.chunks_exact((TILE * TILE) as usize).enumerate() {
        let (x, y) = tile_origin(n as u32);
        blit(x, y, TILE, mask);
    }
    for mark in [PlaybackMark::Play, PlaybackMark::Pause, PlaybackMark::Skip] {
        for side in PLAYBACK_SIZES {
            let (x,y) = mark.origin(side);
            let scale = side as f32 / 24.;
            let mask = (0..side*side).map(|i| {
                let coord = |n: u32| (n as f32+0.5)/scale - 12.;
                let dist = mark.distance(coord(i%side),coord(i/side).abs());
                ((0.5-dist*scale).clamp(0.,1.)*255.).round() as u8
            }).collect::<Vec<_>>();
            blit(x,y,side,&mask);
        }
    }
    blit(ATLAS_DIM - MARK_WIDTH, ATLAS_DIM - TILE, MARK_WIDTH, MARK);
    for (x, y, h) in LOGO_LEVELS {
        let w = h * 5;
        let mut mask = vec![0u8; (w * h) as usize];
        for (i, dest) in mask.iter_mut().enumerate() {
            let ox = i as u32 % w * TILE;
            let oy = i as u32 / w * TILE;
            let mut sum = 0u32;
            for sy in oy / h..(oy + TILE).div_ceil(h) {
                let wy = ((sy + 1) * h).min(oy + TILE) - (sy * h).max(oy);
                for sx in ox / h..(ox + TILE).div_ceil(h) {
                    let wx = ((sx + 1) * h).min(ox + TILE) - (sx * h).max(ox);
                    sum += MARK[(sy * MARK_WIDTH + sx) as usize] as u32 * wx * wy;
                }
            }
            *dest = ((sum + TILE * TILE / 2) / (TILE * TILE)) as u8;
        }
        blit(x, TEXT_BOTTOM + y, w, &mask);
    }
    let mut native=NATIVE;
    for (start,levels) in [(TEXT_BOTTOM,ICON_SIZES.as_slice()),(LARGE_Y,LARGE_SIZES.as_slice())] {
        let mut y=start;
        for &side in levels {
            for n in 0..SYMBOL_COUNT {
                let (x,top)=shelf_position(n,side,y);
                let (mask,rest)=native.split_at((side*side) as usize);
                blit(x,top,side,mask);
                native=rest;
            }
            y+=shelf_height(side);
        }
    }
    assert!(native.is_empty());
    const WING: &[u8; 64*64*4] = include_bytes!("../../../branding/wing.rgba");
    const _: () = assert!(MASKS.len() <= (2*TILE*ATLAS_DIM) as usize);
    for (row, line) in WING.chunks_exact(64*4).enumerate() {
        let start = 4*((ATLAS_DIM - TILE) as usize+row)*ATLAS_DIM as usize;
        rgba[start..start+line.len()].copy_from_slice(line);
    }
}

const GLYPH_PAD: u32 = 1;
// Manrope cap height and full line height in font units.
const CAP_RATIO: f32 = 1440. / 2732.;
const CAP_SCALE: f32 = 0.53;
const SIZES: &[u32] = &[
    10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 32, 34, 36, 38, 40, 44, 48, 54,
];

/// Extra Unicode symbols included alongside printable ASCII `32..=126`.
const EXTRA_SYMBOLS: &[char] = &['×', '·', '…', '—', '•', '°'];

#[derive(Clone, Copy, Debug, Default)]
struct GlyphInfo {
    uv: [f32; 4],
    offset_x: f32,
    offset_y: f32,
    width: f32,
    height: f32,
    advance: f32,
}

/// Printable ASCII is packed first, in code point order. Keep the remaining
/// glyphs keyed by character so new scripts do not need a sparse Unicode table.
#[derive(Clone, Debug)]
struct GlyphFace {
    ascii: Box<[GlyphInfo]>,
    extra: HashMap<char, GlyphInfo>,
}

impl GlyphFace {
    #[inline]
    fn get(&self, ch: char) -> Option<&GlyphInfo> {
        if ch.is_ascii() { self.ascii.get((ch as usize).wrapping_sub(32)) } else { self.extra.get(&ch) }
    }

    #[inline]
    fn glyph(&self, ch: char) -> &GlyphInfo {
        self.get(ch).unwrap_or_else(|| &self.ascii[b'?' as usize - 32])
    }
}

/// Manrope faces used only by the Right Shift controls. Text measurement
/// stays on the original advances, including while a result is highlighted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LabelRole {
    Title,
    Section,
    Label,
    Selected,
    Description,
    Value,
}

impl LabelRole {
    const ALL: [Self; 6] = [
        Self::Title,
        Self::Section,
        Self::Label,
        Self::Selected,
        Self::Description,
        Self::Value,
    ];

    fn weight(self) -> f32 {
        match self {
            Self::Title => 740.,
            Self::Section => 660.,
            Self::Label => 570.,
            Self::Selected => 630.,
            Self::Description => 450.,
            Self::Value => 520.,
        }
    }

    pub(crate) fn bold_metrics(self) -> bool {
        !matches!(self, Self::Description | Self::Value)
    }

    // Only bake the tiers each control uses. Less common symbols and sizes
    // use the existing subpixel masks, which also cover Cyrillic.
    fn used_at(self, px: f32) -> bool {
        match self {
            Self::Title => px >= 18.,
            Self::Section => (12. ..=44.).contains(&px),
            Self::Label | Self::Selected => px <= 36.,
            Self::Description => px <= 30.,
            Self::Value => true,
        }
    }

    fn includes(self, ch: char) -> bool {
        match self {
            Self::Value => ch.is_ascii_digit() || "%.-+xpmstikc".contains(ch),
            Self::Title => ch.is_ascii_alphabetic(),
            _ => ch.is_ascii_alphanumeric(),
        }
    }
}

// This bundled Manrope file maps GSUB 'tnum' to zero.tf through nine.tf.
// The normal, proportional figures are left in place for prose and the HUD.
fn tabular_id(ch: char) -> ab_glyph::GlyphId {
    debug_assert!(ch.is_ascii_digit());
    ab_glyph::GlyphId(551 + (ch as u8 - b'0') as u16)
}

#[derive(Clone, Debug)]
struct LabelSize {
    px: f32,
    cap: f32,
    phases: Vec<[GlyphFace; 2]>,
    bright: Vec<[GlyphFace; 2]>,
    roles: [Vec<GlyphFace>; LabelRole::ALL.len()],
}

/// Pack tallest first so short letters cannot consume the rows reserved for
/// tall glyphs. The insertion index breaks ties independently of hash order.
fn pack_masks(packed: HashMap<(u32, Vec<u8>), usize>, rgba: &mut [u8]) -> Vec<[f32; 4]> {
    let mut tiles: Vec<_> = packed
        .into_iter()
        .map(|((w, mask), slot)| (mask.len() as u32 / w, slot, w, mask))
        .collect();
    tiles.sort_unstable_by_key(|&(h, slot, ..)| (std::cmp::Reverse(h), slot));
    let mut coords = vec![[0.; 4]; tiles.len()];
    let (mut x, mut y, mut row_height) = (GLYPH_PAD, GLYPH_PAD, 0);
    for (h, slot, w, mask) in tiles {
        if x + w + GLYPH_PAD > ATLAS_DIM {
            x = GLYPH_PAD;
            y += row_height + GLYPH_PAD;
            row_height = 0;
        }
        row_height = row_height.max(h);
        assert!(y + h + GLYPH_PAD <= TEXT_BOTTOM, "Menu font atlas overflow");
        for (dy, line) in mask.chunks_exact(w as usize).enumerate() {
            let start = 4 * ((y as usize + dy) * ATLAS_DIM as usize + x as usize);
            for (dst, &a) in rgba[start..].chunks_exact_mut(4).zip(line) {
                dst.copy_from_slice(&[255, 255, 255, a]);
            }
        }
        coords[slot] = [x, y, x + w, y + h].map(|n| n as f32 / ATLAS_DIM as f32);
        x += w + GLYPH_PAD;
    }
    coords
}

/// Native menu type, shared text and symbols in one GPU texture.
#[derive(Clone, Debug)]
pub struct ModernFontAtlas {
    width: u32,
    height: u32,
    rgba: std::sync::Arc<[u8]>,
    labels: std::sync::Arc<[LabelSize]>,
    digit_advance: f32,
    regular: GlyphFace,
    bold: GlyphFace,
    ascent: f32,
    line_height: f32,
}

impl ModernFontAtlas {
    /// Use the same weights on every platform, including machines without desktop fonts.
    pub fn try_load_bundled() -> Option<Self> {
        let face = |weight| {
            let mut font = FontRef::try_from_slice(include_bytes!("../assets/Manrope.ttf")).ok()?;
            font.set_variation(b"wght", weight).then_some(font)
        };
        static CACHE: std::sync::OnceLock<Option<ModernFontAtlas>> = std::sync::OnceLock::new();
        CACHE
            .get_or_init(|| {
                let roles: Vec<_> = LabelRole::ALL
                    .iter()
                    .map(|role| face(role.weight()))
                    .collect::<Option<_>>()?;
                Some(Self::from_fonts(
                    &face(458.)?,
                    &face(635.)?,
                    &face(505.)?,
                    &face(695.)?,
                    &roles,
                ))
            })
            .clone()
    }

    // Preserve the original advances for layout, clipping and keyboard navigation.
    // Manrope uses fuller masks for pixel-sized menu text.
    fn from_fonts(
        reg_font: &FontRef<'_>,
        bold_font: &FontRef<'_>,
        label_font: &FontRef<'_>,
        title_font: &FontRef<'_>,
        role_fonts: &[FontRef<'_>],
    ) -> Self {
        let scale = PxScale {
            x: RASTER_PX,
            y: RASTER_PX * CAP_SCALE / CAP_RATIO,
        };
        let scaled_reg = reg_font.as_scaled(scale);
        let ascent = scaled_reg.ascent();
        let line_height = (scaled_reg.height()).max(RASTER_PX);

        let digit_advance = role_fonts[LabelRole::Value as usize]
            .as_scaled(scale)
            .h_advance(tabular_id('0'));
        let mut rgba = vec![0u8; (ATLAS_DIM * ATLAS_DIM * 4) as usize];
        // Latin and Cyrillic share many outlines. Reuse identical byte masks
        // while keeping the individual bearings and advances for each glyph.
        let mut packed = HashMap::<(u32, Vec<u8>), usize>::new();

        let mut chars: Vec<char> = (32u8..=126u8).map(char::from).collect();
        chars.extend_from_slice(EXTRA_SYMBOLS);
        chars.extend('А'..='я');
        chars.extend(['Ё', 'ё']);

        let mut pack_face = |font: &FontRef,
                             metrics: &FontRef,
                             scale: PxScale,
                             phase: f32,
                             baseline: f32,
                             gamma: f32,
                             role: Option<LabelRole>| {
            let mut map = Vec::with_capacity(chars.len());
            let scaled = metrics.as_scaled(scale);
            for &ch in &chars {
                if role.is_some_and(|r| !r.includes(ch)) {
                    continue;
                }
                let gid = if role == Some(LabelRole::Value) && ch.is_ascii_digit() {
                    tabular_id(ch)
                } else {
                    font.glyph_id(ch)
                };
                let advance = scaled.h_advance(gid);
                // Render the original outline at 3x, then integrate coverage once
                // into a native-size mask. No GPU resizing of normal labels.
                let k = 3.;
                let glyph = gid.with_scale_and_position(
                    PxScale {
                        x: scale.x * k,
                        y: scale.y * k,
                    },
                    ab_glyph::point(phase * k, baseline * k),
                );
                if let Some(outlined) = font.outline_glyph(glyph) {
                    let high = outlined.px_bounds();
                    let mut bounds = high;
                    bounds.min.x = (high.min.x / k).floor();
                    bounds.min.y = (high.min.y / k).floor();
                    bounds.max.x = (high.max.x / k).ceil();
                    bounds.max.y = (high.max.y / k).ceil();
                    let gw = (bounds.width().ceil() as u32).max(1);
                    let gh = (bounds.height().ceil() as u32).max(1);
                    let ox = (high.min.x - bounds.min.x * k) as u32;
                    let oy = (high.min.y - bounds.min.y * k) as u32;
                    let mut coverage = vec![0f32; (gw * gh) as usize];
                    outlined.draw(|gx, gy, cov| {
                        let ix = (gx + ox) / 3;
                        let iy = (gy + oy) / 3;
                        coverage[(iy * gw + ix) as usize] += cov.clamp(0., 1.) / 9.;
                    });
                    let sharp = if scale.y < 17. { 0.14 } else { 0.42 };
                    let mask: Vec<u8> = coverage
                        .into_iter()
                        .map(|cov| {
                            let a = cov.clamp(0., 1.).powf(gamma);
                            let contrast = a + sharp * a * (1. - a) * (2. * a - 1.);
                            (contrast * 255.).round() as u8
                        })
                        .collect();
                    let next = packed.len();
                    let slot = *packed.entry((gw, mask)).or_insert(next);
                    map.push((
                        ch,
                        Some(slot),
                        GlyphInfo {
                            uv: [0.; 4],
                            offset_x: bounds.min.x,
                            offset_y: bounds.min.y,
                            width: gw as f32,
                            height: gh as f32,
                            advance,
                        },
                    ));
                } else {
                    map.push((
                        ch,
                        None,
                        GlyphInfo {
                            advance,
                            ..GlyphInfo::default()
                        },
                    ));
                }
            }
            map
        };

        let regular = pack_face(reg_font, reg_font, scale, 0., ascent, 0.99, None);
        let bold = pack_face(bold_font, bold_font, scale, 0., ascent, 0.99, None);
        let tiers = SIZES
            .iter()
            .rev()
            .map(|&px| {
                let px = px as f32;
                let cap = (px * CAP_SCALE).round();
                // Fit the cap line and baseline independently of the horizontal advance.
                let scale = PxScale {
                    x: px,
                    y: cap / CAP_RATIO,
                };
                let mut masks = |count, gamma| {
                    (0..count)
                        .map(|p| {
                            let phase = p as f32 / count as f32;
                            [
                                pack_face(label_font, reg_font, scale, phase, 0., gamma, None),
                                pack_face(title_font, bold_font, scale, phase, 0., gamma, None),
                            ]
                        })
                        .collect::<Vec<_>>()
                };
                // Give pale, small type a little extra edge coverage without
                // thickening dark lettering or changing any layout advances.
                let phases = if px <= 16. {
                    masks(2, 0.99)
                } else if px <= 28. {
                    masks(2, 0.91)
                } else {
                    masks(1, 0.99)
                };
                let bright = if (12.0..=16.).contains(&px) {
                    masks(4, 0.86)
                } else {
                    Vec::new()
                };
                let roles = LabelRole::ALL.map(|role| {
                    let font = &role_fonts[role as usize];
                    let metrics = if role.bold_metrics() { bold_font } else { reg_font };
                    let gamma = if px <= 16. { 0.85 } else { 0.95 };
                    let count = if !role.used_at(px) {
                        0
                    } else if px <= 26. {
                        2
                    } else {
                        1
                    };
                    (0..count)
                        .map(|p| pack_face(font, metrics, scale, p as f32 / count as f32, 0., gamma, Some(role)))
                        .collect::<Vec<_>>()
                });
                (px, cap, phases, bright, roles)
            })
            .collect::<Vec<_>>();

        let coords = pack_masks(packed, &mut rgba);
        let resolve = |glyphs: Vec<(char, Option<usize>, GlyphInfo)>| {
            let mut ascii = vec![GlyphInfo::default(); 95].into_boxed_slice();
            let mut extra = HashMap::new();
            for (ch, slot, mut g) in glyphs {
                if let Some(slot) = slot {
                    g.uv = coords[slot];
                }
                if ch.is_ascii() {
                    ascii[ch as usize - 32] = g;
                } else {
                    extra.insert(ch, g);
                }
            }
            GlyphFace { ascii, extra }
        };
        let regular = resolve(regular);
        let bold = resolve(bold);
        let labels = tiers
            .into_iter()
            .rev()
            .map(|(px, cap, phases, bright, roles)| LabelSize {
                px,
                cap,
                phases: phases.into_iter().map(|pair| pair.map(resolve)).collect(),
                bright: bright.into_iter().map(|pair| pair.map(resolve)).collect(),
                roles: roles.map(|set| set.into_iter().map(resolve).collect()),
            })
            .collect::<Vec<_>>();
        install_symbols(&mut rgba);

        Self {
            width: ATLAS_DIM,
            height: ATLAS_DIM,
            rgba: rgba.into(),
            labels: labels.into(),
            digit_advance,
            regular,
            bold,
            ascent,
            line_height,
        }
    }

    #[inline]
    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn supports(&self, text: &str) -> bool {
        text.chars().all(|ch| self.regular.get(ch).is_some())
    }

    #[inline]
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    #[inline]
    pub fn ascent_px(&self, px_size: f32) -> f32 {
        self.ascent * (px_size / RASTER_PX)
    }

    #[inline]
    pub fn line_height_px(&self, px_size: f32) -> f32 {
        self.line_height * (px_size / RASTER_PX)
    }

    /// Measures horizontal advance width of `text` at `px_size` pixels.
    pub fn measure_text(&self, px_size: f32, bold: bool, text: &str) -> f32 {
        let map = if bold { &self.bold } else { &self.regular };
        let s = px_size / RASTER_PX;
        let mut w = 0.0f32;
        for ch in text.chars() {
            w += map.glyph(ch).advance * s;
        }
        w
    }

    pub(crate) fn measure_value(&self, px: f32, text: &str) -> f32 {
        let scale = px / RASTER_PX;
        text.chars()
            .map(|ch| {
                let width = if ch.is_ascii_digit() {
                    self.digit_advance
                } else {
                    self.regular.glyph(ch).advance
                };
                width * scale
            })
            .sum()
    }

    /// Keep a fractional pen for spacing but sample each mask on whole device pixels.
    /// The baseline is shared by capitals, numbers and lowercase text in the same row.
    #[allow(clippy::too_many_arguments)]
    pub fn push_label(
        &self,
        draw: &mut UiDrawList,
        x: f32,
        center: f32,
        px: f32,
        bold: bool,
        text: &str,
        color: [f32; 4],
    ) -> f32 {
        self.draw_label(draw, x, center, px, bold, text, color, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_label(
        &self,
        draw: &mut UiDrawList,
        x: f32,
        center: f32,
        px: f32,
        bold: bool,
        text: &str,
        color: [f32; 4],
        role: Option<LabelRole>,
    ) -> f32 {
        if !px.is_finite() || px <= 0. {
            return 0.;
        }
        let i = self
            .labels
            .partition_point(|tier| tier.px < px)
            .min(self.labels.len() - 1);
        let prev = i.saturating_sub(1);
        let tier = &self.labels[if px - self.labels[prev].px < self.labels[i].px - px {
            prev
        } else {
            i
        }];
        let unit = px / tier.px;
        // Outside the native range, scale the closest available face.
        let scale = if (9.5..=57.).contains(&px) { 1. } else { unit };
        let baseline = (center + tier.cap * scale * 0.5).round();
        let mut advance = 0.;
        let color = UiDrawList::sanitize_textured_color(color);
        let luma = 0.213 * color[0] + 0.715 * color[1] + 0.072 * color[2];
        let phases = if luma >= 0.60 && !tier.bright.is_empty() {
            &tier.bright
        } else {
            &tier.phases
        };
        let count = phases.len() as f32;
        let styled = role.map(|r| &tier.roles[r as usize]).filter(|set| !set.is_empty());
        for ch in text.chars() {
            let pen = x + advance;
            let styled_mask = styled.and_then(|set| {
                let n = set.len() as f32;
                let tick = (pen * n).round();
                let g = set[tick.rem_euclid(n) as usize].get(ch)?;
                (g.width > 0.).then_some(((tick / n).floor(), g))
            });
            let (origin, g) = styled_mask.unwrap_or_else(|| {
                let tick = (pen * count).round();
                let face = &phases[tick.rem_euclid(count) as usize][bold as usize];
                ((tick / count).floor(), face.glyph(ch))
            });
            if g.width > 0. {
                // Native masks have integral offsets and extents. Only scaled
                // labels need to snap their four bounds to the pixel grid.
                let rect = if scale == 1. {
                    [origin + g.offset_x, baseline + g.offset_y, g.width, g.height]
                } else {
                    [
                        (origin + g.offset_x * scale).round(),
                        (baseline + g.offset_y * scale).round(),
                        (g.width * scale).round().max(1.),
                        (g.height * scale).round().max(1.),
                    ]
                };
                draw.push_atlas_rect(rect, g.uv, color);
            }
            advance += if role == Some(LabelRole::Value) && ch.is_ascii_digit() {
                self.digit_advance * (px / RASTER_PX)
            } else {
                g.advance * unit
            };
        }
        advance
    }

    /// Draw both passes with the same pixel-aligned masks as the overlay.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn push_menu_label(
        &self, draw: &mut UiDrawList, x: f32, center: f32, px: f32, bold: bool,
        text: &str, color: [f32; 4], shadow: bool,
    ) {
        if shadow {
            let offset = (px * 0.065).round().clamp(1., 2.);
            self.push_label(draw, x + offset, center + offset, px, bold, text, [0., 0., 0., color[3] * 0.48]);
        }
        self.push_label(draw, x, center, px, bold, text, color);
    }

    /// Emits smooth anti-aliased sans-serif glyph quads into `draw` (bound to
    /// `ScreenTexture::DynamicUiIcon(PINNED_MODERN_FONT_ATLAS_KEY)`).
    ///
    /// `y` is the top of the line box. Returns total horizontal advance width in pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn push_text(
        &self,
        draw: &mut UiDrawList,
        x: f32,
        y: f32,
        px_size: f32,
        bold: bool,
        text: &str,
        color: [f32; 4],
        shadow: bool,
    ) -> f32 {
        let map = if bold { &self.bold } else { &self.regular };
        let s = px_size / RASTER_PX;
        let mut pen_x = x;
        let shadow_col = [0.0, 0.0, 0.0, (color[3] * 0.65).clamp(0.0, 1.0)];
        let sh_off = (px_size * 0.075).clamp(1.0, 2.0);
        for ch in text.chars() {
            let info = map.glyph(ch);
            if info.width > 0.0 && info.height > 0.0 {
                let gx = pen_x + info.offset_x * s;
                let gy = y + info.offset_y * s;
                let gw = info.width * s;
                let gh = info.height * s;
                if shadow {
                    draw.push_textured_rect(gx + sh_off, gy + sh_off, gw, gh, info.uv, shadow_col);
                }
                draw.push_textured_rect(gx, gy, gw, gh, info.uv, color);
            }
            pen_x += info.advance * s;
        }
        pen_x - x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_masks_fit_beside_wordmarks_and_keep_rounded_edges() {
        let atlas = ModernFontAtlas::try_load_bundled().unwrap();
        for mark in [PlaybackMark::Play, PlaybackMark::Pause, PlaybackMark::Skip] {
            for side in PLAYBACK_SIZES {
                let (x,y) = mark.origin(side);
                assert!(LOGO_LEVELS.iter().all(|&(left,_,h)| left+5*h <= x));
                assert!(x+side <= ATLAS_DIM && y+side <= LARGE_Y);
                let mut solid = false;
                let mut partial = false;
                for row in y..y+side {
                    for col in x..x+side {
                        let a = atlas.rgba()[((row*ATLAS_DIM+col)*4+3) as usize];
                        solid |= a == 255;
                        partial |= a > 0 && a < 255;
                    }
                }
                assert!(solid && partial);
            }
        }
    }

    #[test]
    fn bundled_faces_and_icon_masks_share_the_atlas_without_overlap() {
        let atlas = ModernFontAtlas::try_load_bundled().unwrap();
        for face in [&atlas.regular, &atlas.bold] {
            for ch in ('!'..='~').chain('А'..='я').chain(['Ё', 'ё']) {
                let info = face.get(ch).unwrap();
                assert!(info.advance > 0. && info.height > 0., "Missing {ch}");
                assert!(info.uv[3] * ATLAS_DIM as f32 <= SYMBOL_Y as f32);
            }
        }
        let tile_size = (TILE * TILE) as usize;
        assert_eq!(MASKS.len(), (Symbol::Enabled as usize + 1) * tile_size);
        for (i, tile) in MASKS.chunks_exact(tile_size).enumerate() {
            assert!(tile.iter().any(|&a| a > 0));
            let (x, y) = tile_origin(i as u32);
            for (row, line) in tile.chunks_exact(TILE as usize).enumerate() {
                let start = ((y as usize + row) * ATLAS_DIM as usize + x as usize) * 4;
                let pixels = &atlas.rgba()[start..start + TILE as usize * 4];
                assert!(pixels.chunks_exact(4).zip(line).all(|(p, &a)| p[3] == a));
            }
        }
    }

    #[test]
    fn tabular_figures_have_a_constant_advance_and_distinct_masks() {
        let atlas = ModernFontAtlas::try_load_bundled().unwrap();
        assert_ne!(
            atlas.measure_text(20., false, "11%"),
            atlas.measure_text(20., false, "88%")
        );
        let face = FontRef::try_from_slice(include_bytes!("../assets/Manrope.ttf")).unwrap();
        for digit in '0'..='9' {
            assert_eq!(face.h_advance_unscaled(tabular_id(digit)), 1240.);
        }
        for px in [10., 13.25, 18., 24., 32., 48., 66.] {
            let width = atlas.measure_value(px, "11%");
            let mut locations = Vec::new();
            for text in ["11%", "88%", "04%", "72%"] {
                let mut d = UiDrawList::new();
                let w = atlas.draw_label(&mut d, 19.5, 33., px, false, text, [1.; 4], Some(LabelRole::Value));
                assert!((w - width).abs() < 0.001);
                assert_eq!(d.quad_count(), 3);
                locations.push(d.vertices[8].pos);
            }
            assert!(locations.windows(2).all(|pair| pair[0] == pair[1]));
        }
        for size in atlas.labels.iter() {
            for face in &size.roles[LabelRole::Value as usize] {
                let mut origins = std::collections::BTreeSet::new();
                for digit in '0'..='9' {
                    let g = face.glyph(digit);
                    assert!(g.width > 0. && g.height > 0.);
                    assert!(origins.insert((g.uv[0].to_bits(), g.uv[1].to_bits())));
                }
            }
        }
    }

    #[test]
    fn role_text_keeps_its_metrics_and_does_not_enter_the_symbol_shelves() {
        let atlas = ModernFontAtlas::try_load_bundled().unwrap();
        for role in LabelRole::ALL {
            for tier in atlas.labels.iter() {
                for face in &tier.roles[role as usize] {
                    for g in face.ascii.iter().chain(face.extra.values()) {
                        assert!(g.uv[3] * ATLAS_DIM as f32 <= TEXT_BOTTOM as f32);
                    }
                }
                let mut d = UiDrawList::new();
                let label = "Player 0123 · Настройки";
                let bold = role.bold_metrics();
                let text_width = if role == LabelRole::Value {
                    atlas.measure_value(tier.px, label)
                } else {
                    atlas.measure_text(tier.px, bold, label)
                };
                let actual = atlas.draw_label(&mut d, 10.2, 44., tier.px, bold, label, [1.; 4], Some(role));
                assert!((text_width - actual).abs() < 0.002, "{role:?} {}", tier.px);
                assert!(d.vertices.iter().all(|v| v.pos.iter().all(|n| n.fract() == 0.)));
            }
        }
    }

    #[test]
    fn label_mask_phase_matches_fractional_pen_on_both_sides_of_zero() {
        let atlas = ModernFontAtlas::try_load_bundled().unwrap();
        let tier = atlas.labels.iter().find(|t| t.bright.len() == 4).unwrap();
        let color = [0.2, 0.8, 1.3, 0.7];
        for i in -64..=64 {
            let pen = i as f32 / 16.;
            let mut draw = UiDrawList::new();
            atlas.push_label(&mut draw, pen, 30., tier.px, false, "W", color);
            let snapped = (pen * 4.).round() as i32;
            let face = &tier.bright[snapped.rem_euclid(4) as usize][0];
            let x = snapped.div_euclid(4) as f32;
            let g = face.glyph('W');
            let mut reference = UiDrawList::new();
            reference.push_textured_rect(
                (x + g.offset_x).round(),
                ((30. + tier.cap * 0.5).round() + g.offset_y).round(),
                g.width.round(), g.height.round(), g.uv, color,
            );
            assert_eq!(draw.vertex_bytes(), reference.vertex_bytes(), "pen {pen}");
        }
    }

    #[test]
    fn label_masks_fit_the_atlas_and_match_advances_at_fractional_positions() {
        let atlas = ModernFontAtlas::try_load_bundled().unwrap();
        for tier in atlas.labels.iter() {
            for pair in tier.phases.iter().chain(&tier.bright) {
                for face in pair {
                    for ch in (' '..='~').chain(face.extra.keys().copied()) {
                        let g = face.get(ch).unwrap();
                        if ch == ' ' {
                            continue;
                        }
                        assert!(g.width > 0. && g.height > 0., "Missing {ch} at {}", tier.px);
                        assert!([g.offset_x, g.offset_y, g.width, g.height].iter().all(|v| v.fract() == 0.));
                        assert!(g.uv.iter().all(|v| v.is_finite()));
                        assert!(g.uv[3] * ATLAS_DIM as f32 <= TEXT_BOTTOM as f32);
                    }
                }
            }
        }
        let text = "Controls 85% · Прицел Ёж 123";
        for px in [9.25, 12., 13.4, 17.85, 24.7, 31.6, 43., 54., 69.] {
            for bold in [false, true] {
                let mut draw = UiDrawList::new();
                let advance = atlas.push_label(&mut draw, 17.31, 51.62, px, bold, text, [1.; 4]);
                assert!((advance - atlas.measure_text(px, bold, text)).abs() < 0.01);
                for q in draw.vertices.chunks_exact(4) {
                    assert!(q.iter().all(|v| v.pos.iter().all(|p| p.fract() == 0.)));
                    if (10.0..=54.0).contains(&px) {
                        for i in 0..2 {
                            // Resolve each UV endpoint independently. Normalized UVs for a
                            // non-power-of-two atlas cannot all be represented exactly.
                            let texel = |uv: f32| {
                                let coord = uv * ATLAS_DIM as f32;
                                assert!((coord-coord.round()).abs() <= 2. * f32::EPSILON * ATLAS_DIM as f32);
                                coord.round()
                            };
                            let texels = texel(q[2].uv[i]) - texel(q[0].uv[i]);
                            assert_eq!(q[2].pos[i] - q[0].pos[i], texels, "resampling at {px}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn native_icons_are_pixel_aligned_and_do_not_overlap() {
        let atlas=ModernFontAtlas::try_load_bundled().unwrap();
        for px in 11..=66 {
            let size=symbol_size(px as f32);
            let uv=Symbol::Keys.at_size(size);
            assert!(((uv[2]-uv[0])*ATLAS_DIM as f32-size).abs()<0.001);
        }
        let mut offset=0;
        for side in ICON_SIZES.into_iter().chain(LARGE_SIZES) {
            for n in 0..SYMBOL_COUNT {
                let (x,y)=shelf_position(n,side,if side<=24 {
                    TEXT_BOTTOM+ICON_SIZES.iter().take_while(|&&s|s<side).sum::<u32>()
                } else {
                    LARGE_Y+LARGE_SIZES.iter().copied().take_while(|&s|s<side).map(shelf_height).sum::<u32>()
                });
                for dy in 0..side {
                    for dx in 0..side {
                        assert_eq!(atlas.rgba()[(((y+dy)*ATLAS_DIM+x+dx)*4+3) as usize], NATIVE[offset]);
                        offset+=1;
                    }
                }
            }
        }
        assert_eq!(offset,NATIVE.len());
    }

    #[test]
    fn small_icon_masks_and_wordmark_have_separate_storage() {
        for &(x, y, h) in &LOGO_LEVELS {
            assert!(x + 5 * h <= ATLAS_DIM && TEXT_BOTTOM + y + h <= SYMBOL_Y);
            assert!(x >= (Symbol::Enabled as u32 + 1) * 24);
            for &(u, v, k) in &LOGO_LEVELS {
                if h == k {
                    continue;
                }
                assert!(x + 5 * h <= u || u + 5 * k <= x || y + h <= v || v + k <= y);
            }
        }
        let total: u32 = ICON_SIZES.iter().sum();
        assert!(TEXT_BOTTOM + total <= LARGE_Y);
        assert_eq!(LARGE_Y+LARGE_SIZES.iter().copied().map(shelf_height).sum::<u32>(),SYMBOL_Y);
        let count = Symbol::Enabled as u32 + 1;
        assert!(count * ICON_SIZES.last().unwrap() <= ATLAS_DIM);
        let (x, y) = tile_origin(count - 1);
        assert!(y < ATLAS_DIM - TILE || x + TILE <= ATLAS_DIM - MARK_WIDTH);
    }
}
