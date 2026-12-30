mod shapes;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use bytemuck::{Pod, Zeroable};

/// Global animated tick salt for vanilla `§k` obfuscated text (`FontRenderer.java:403-411`).
static OBFUSCATION_SALT: AtomicU32 = AtomicU32::new(0);

/// Sets the animated tick/frame salt used to scramble `§k` obfuscated glyphs.
#[inline]
pub fn set_obfuscation_tick(tick: u32) {
    OBFUSCATION_SALT.store(tick, Ordering::Relaxed);
}

/// Returns the current animated tick/frame salt used to scramble `§k` obfuscated glyphs.
#[inline]
pub fn obfuscation_tick() -> u32 {
    OBFUSCATION_SALT.load(Ordering::Relaxed)
}

/// Advances the animated `§k` obfuscation salt by 1 and returns the new value.
#[inline]
pub fn advance_obfuscation_tick() -> u32 {
    OBFUSCATION_SALT.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
}

/// Sentinel UV coordinate indicating a solid-colored quad in `ui.wgsl` (`uv.x < 0.0`).
pub const SOLID_UV: [f32; 2] = [-1.0, -1.0];

/// Exact alpha-masked enchantment glint sentinel color coordinated with `ui.wgsl` (`color.a < 0.0`).
///
/// Use the same atlas and UVs as the item sprite. `ui.wgsl` discards texels
/// with alpha below 0.1 before compositing the animated glint.
pub const ITEM_GLINT_MASKED_COLOR: [f32; 4] = [0.502, 0.251, 0.800, -1.0];

/// Base pixel height/width of a single glyph cell in Minecraft's `ascii.png`.
pub const GLYPH_CELL_PX: f32 = 8.0;

/// Number of columns and rows in vanilla Minecraft's `ascii.png` 16x16 bitmap grid.
pub const FONT_GRID_DIM: f32 = 16.0;

/// Uniform buffer layout matching `UiUniforms` in `ui.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct UiUniforms {
    pub screen_size: [f32; 2],
    pub _pad: [f32; 2],
}

impl UiUniforms {
    #[inline]
    pub const fn new(screen_width: f32, screen_height: f32) -> Self {
        Self {
            screen_size: [screen_width, screen_height],
            _pad: [0.0, 0.0],
        }
    }
}

/// GPU-ready 2D UI vertex (`32` bytes tightly packed, `wgpu` compatible).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct UiVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// Embedded 8x8 ASCII glyph advance widths (in pixels at `scale = 1.0`),
/// matching vanilla Minecraft 1.8.9 `ascii.png` character spacing.
pub const ASCII_GLYPH_ADVANCES: [u8; 128] = [
    // 0x00..0x0F (control chars -> default 6)
    6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6,
    // 0x10..0x1F (control chars -> default 6)
    6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6,
    // 0x20..0x2F: ' ' '!' '"' '#' '$' '%' '&' ''' '(' ')' '*' '+' ',' '-' '.' '/'
    4, 2, 5, 6, 6, 6, 6, 3, 5, 5, 5, 6, 2, 6, 2, 6,
    // 0x30..0x3F: '0'..'9' ':' ';' '<' '=' '>' '?'
    6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 2, 2, 5, 6, 5, 6,
    // 0x40..0x4F: '@' 'A'..'O' ('I' = 4)
    7, 6, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6,
    // 0x50..0x5F: 'P'..'Z' '[' '\' ']' '^' '_'
    6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 4, 6, 4, 6, 6,
    // 0x60..0x6F: '`' 'a'..'o' ('f' = 5, 'i' = 2, 'k' = 5, 'l' = 3)
    3, 6, 6, 6, 6, 6, 5, 6, 6, 2, 6, 5, 3, 6, 6, 6,
    // 0x70..0x7F: 'p'..'z' '{' '|' '}' '~' DEL ('t' = 4)
    6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 5, 2, 5, 7, 6,
];

/// Exact vanilla Minecraft 1.8.9 256-character `ascii.png` CP437 mapping (`FontRenderer.java:303`).
///
/// Indices `0..=24` hold accented Latin letters, `32..=126` hold standard printable ASCII,
/// and `128..=254` hold IBM Code Page 437 box-drawing, accented, and math symbols.
pub const CP437_ASCII_TABLE: [char; 256] = [
    // 0x00..0x0F
    'À', 'Á', 'Â', 'È', 'Ê', 'Ë', 'Í', 'Ó', 'Ô', 'Õ', 'Ú', 'ß', 'ã', 'õ', 'ğ', 'İ',
    // 0x10..0x1F
    'ı', 'Œ', 'œ', 'Ş', 'ş', 'Ŵ', 'ŵ', 'ž', 'ȇ', '\0', '\0', '\0', '\0', '\0', '\0', '\0',
    // 0x20..0x2F
    ' ', '!', '"', '#', '$', '%', '&', '\'', '(', ')', '*', '+', ',', '-', '.', '/',
    // 0x30..0x3F
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', ':', ';', '<', '=', '>', '?',
    // 0x40..0x4F
    '@', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O',
    // 0x50..0x5F
    'P', 'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', '[', '\\', ']', '^', '_',
    // 0x60..0x6F
    '`', 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o',
    // 0x70..0x7F
    'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z', '{', '|', '}', '~', '\0',
    // 0x80..0x8F
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å',
    // 0x90..0x9F
    'É', 'æ', 'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', 'ø', '£', 'Ø', '×', 'ƒ',
    // 0xA0..0xAF
    'á', 'í', 'ó', 'ú', 'ñ', 'Ñ', 'ª', 'º', '¿', '®', '¬', '½', '¼', '¡', '«', '»',
    // 0xB0..0xBF
    '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐',
    // 0xC0..0xCF
    '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧',
    // 0xD0..0xDF
    '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐', '▀',
    // 0xE0..0xEF
    'α', 'β', 'Γ', 'π', 'Σ', 'σ', 'μ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', '∅', '∈', '∩',
    // 0xF0..0xFF
    '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', '\0',
];

struct FontMetricsStore {
    colors: [std::sync::atomic::AtomicU32; 34],
    ascii_loaded: AtomicBool,
    ascii_tenths: [AtomicU8; 256],
    sga_loaded: AtomicBool,
    sga_tenths: [AtomicU8; 256],
    glyph_sizes_loaded: AtomicBool,
    glyph_sizes: [AtomicU8; 65_536],
    force_unicode_font: AtomicBool,
}

impl FontMetricsStore {
    const fn new() -> Self {
        const ZERO: AtomicU8 = AtomicU8::new(0);
        Self {
            colors: [const { std::sync::atomic::AtomicU32::new(0) }; 34],
            ascii_loaded: AtomicBool::new(false),
            ascii_tenths: [ZERO; 256],
            sga_loaded: AtomicBool::new(false),
            sga_tenths: [ZERO; 256],
            glyph_sizes_loaded: AtomicBool::new(false),
            glyph_sizes: [ZERO; 65_536],
            force_unicode_font: AtomicBool::new(false),
        }
    }

    fn set_ascii(&self, widths: &[f32; 256]) {
        for (dst, &w) in self.ascii_tenths.iter().zip(widths.iter()) {
            let encoded = (w.clamp(0.0, 25.5) * 10.0).round() as u8;
            dst.store(encoded, Ordering::Relaxed);
        }
        self.ascii_loaded.store(true, Ordering::Release);
    }

    fn clear_ascii(&self) {
        self.ascii_loaded.store(false, Ordering::Release);
    }

    #[inline]
    fn get_ascii(&self, byte: u8) -> Option<f32> {
        if self.ascii_loaded.load(Ordering::Acquire) {
            let tenths = self.ascii_tenths[byte as usize].load(Ordering::Relaxed);
            if tenths > 0 {
                return Some((tenths as f32) * 0.1);
            }
        }
        None
    }

    fn set_sga(&self, widths: &[f32; 256]) {
        for (dst, &w) in self.sga_tenths.iter().zip(widths.iter()) {
            let encoded = (w.clamp(0.0, 25.5) * 10.0).round() as u8;
            dst.store(encoded, Ordering::Relaxed);
        }
        self.sga_loaded.store(true, Ordering::Release);
    }

    #[cfg(test)]
    fn clear_sga(&self) {
        self.sga_loaded.store(false, Ordering::Release);
    }

    #[inline]
    fn get_sga(&self, byte: u8) -> Option<f32> {
        if self.sga_loaded.load(Ordering::Acquire) {
            let tenths = self.sga_tenths[byte as usize].load(Ordering::Relaxed);
            if tenths > 0 {
                return Some((tenths as f32) * 0.1);
            }
        }
        None
    }

    fn set_glyph_sizes(&self, table: &[u8]) {
        let len = table.len().min(self.glyph_sizes.len());
        for (dst, &src) in self.glyph_sizes[..len].iter().zip(table[..len].iter()) {
            dst.store(src, Ordering::Relaxed);
        }
        self.glyph_sizes_loaded
            .store(len >= 65_536, Ordering::Release);
    }

    #[cfg(test)]
    fn clear_glyph_sizes(&self) {
        self.glyph_sizes_loaded.store(false, Ordering::Release);
    }

    #[inline]
    fn get_glyph_size(&self, code: usize) -> Option<u8> {
        if self.glyph_sizes_loaded.load(Ordering::Acquire) && code < self.glyph_sizes.len() {
            Some(self.glyph_sizes[code].load(Ordering::Relaxed))
        } else {
            None
        }
    }

    #[inline]
    fn set_force_unicode(&self, force: bool) {
        self.force_unicode_font.store(force, Ordering::Release);
    }

    #[inline]
    fn force_unicode(&self) -> bool {
        self.force_unicode_font.load(Ordering::Acquire)
    }
}

#[cfg(not(test))]
static GLOBAL_FONT_STORE: FontMetricsStore = FontMetricsStore::new();

#[cfg(test)]
thread_local! {
    static TEST_FONT_STORE: Box<FontMetricsStore> = Box::new(FontMetricsStore::new());
}

#[inline]
fn with_font_store<R>(f: impl FnOnce(&FontMetricsStore) -> R) -> R {
    #[cfg(not(test))]
    {
        f(&GLOBAL_FONT_STORE)
    }
    #[cfg(test)]
    {
        TEST_FONT_STORE.with(|store| f(store))
    }
}

// A retained label must be measured again when a pack changes glyph metrics.
static FONT_REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn font_revision() -> u64 {
    FONT_REVISION.load(Ordering::Acquire)
}

/// Installs live per-character advance widths computed from the active `textures/font/ascii.png`
/// (`FontRenderer.java:109-128`), supporting custom resource-pack fonts cleanly at runtime.
pub fn set_ascii_glyph_advances(widths: &[f32; 256]) {
    with_font_store(|store| store.set_ascii(widths));
    FONT_REVISION.fetch_add(1, Ordering::Release);
}

/// Resets `ascii.png` advance widths back to built-in vanilla 1.8.9 defaults.
pub fn clear_ascii_glyph_advances() {
    with_font_store(FontMetricsStore::clear_ascii);
    FONT_REVISION.fetch_add(1, Ordering::Release);
}

/// Installs live per-character advance widths computed from the active `textures/font/ascii_sga.png`
/// (`FontRenderer.java:109-128`), supporting custom resource-pack Standard Galactic Alphabet fonts.
pub fn set_sga_glyph_advances(widths: &[f32; 256]) {
    with_font_store(|store| store.set_sga(widths));
}

/// Resets `ascii_sga.png` advance widths back to built-in vanilla 1.8.9 defaults.
#[cfg(test)]
pub(crate) fn clear_sga_glyph_advances() {
    with_font_store(FontMetricsStore::clear_sga);
}

/// Enables or disables vanilla `GameSettings.forceUnicodeFont` (`FontRenderer.setUnicodeFlag`).
///
/// When enabled, all non-space BMP characters route through `unicode_page_{page:02x}.png`
/// using `font/glyph_sizes.bin` metrics (`FontRenderer.java:150-218`).
pub fn set_force_unicode_font(force: bool) {
    with_font_store(|store| store.set_force_unicode(force));
}

/// Returns whether vanilla `GameSettings.forceUnicodeFont` (`FontRenderer.getUnicodeFlag`) is active.
#[inline]
pub fn force_unicode_font() -> bool {
    with_font_store(FontMetricsStore::force_unicode)
}

/// Returns the horizontal advance (in unscaled pixels) for any `ascii.png` CP437 byte (`0..=255`).
#[inline]
pub fn glyph_advance(byte: u8) -> f32 {
    if let Some(custom) = with_font_store(|store| store.get_ascii(byte)) {
        return custom;
    }
    if (byte as usize) < ASCII_GLYPH_ADVANCES.len() {
        ASCII_GLYPH_ADVANCES[byte as usize] as f32
    } else {
        // Exact vanilla CP437 narrow/wide glyphs in `ascii.png` (e.g. 'í'/'ì'/'î'/'ï' = 4, '¡'/'·' = 2, box chars = 8)
        match byte {
            0x8B | 0x8C | 0x8D | 0xA1 => 4.0, // ï î ì í
            0xAD | 0xFA => 2.0,               // ¡ ·
            0xF8 | 0xF9 => 4.0,               // ° ∙
            0xB0..=0xDF => 8.0,               // CP437 shade & box-drawing full-cell glyphs
            _ => 6.0,
        }
    }
}

/// Computes the `[u0, v0, u1, v1]` UV rectangle in vanilla Minecraft's 16x16 `ascii.png` grid.
#[inline]
pub fn glyph_uv(byte: u8) -> [f32; 4] {
    let col = (byte % 16) as f32;
    let row = (byte / 16) as f32;
    let inv = 1.0 / FONT_GRID_DIM;
    [col * inv, row * inv, (col + 1.0) * inv, (row + 1.0) * inv]
}

/// Installs vanilla Minecraft 1.8.9 `font/glyph_sizes.bin` (65,536 packed `(start<<4)|end` bytes)
/// for exact `FontRenderer.renderUnicodeChar` UV cropping and character advance widths across
/// all BMP codepoints (`U+0000..=U+FFFF`).
pub fn set_unicode_glyph_sizes(table: &[u8]) {
    with_font_store(|store| store.set_glyph_sizes(table));
    FONT_REVISION.fetch_add(1, Ordering::Release);
}

/// Installs the exact 65,536-byte vanilla `font/glyph_sizes.bin` table for all BMP codepoints
/// (`U+0000..=U+FFFF`).
#[inline]
pub fn set_glyph_sizes(table: &[u8; 65_536]) {
    set_unicode_glyph_sizes(table.as_slice());
}

/// Resets live `font/glyph_sizes.bin` state back to built-in headless defaults.
#[cfg(test)]
pub(crate) fn clear_unicode_glyph_sizes() {
    with_font_store(FontMetricsStore::clear_glyph_sizes);
    FONT_REVISION.fetch_add(1, Ordering::Release);
}

/// Exact vanilla 1.8.9 `FontRenderer.renderUnicodeChar` (`FontRenderer.java:192-218`)
/// glyph metrics for any Unicode BMP character (`U+0000..=U+FFFF`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnicodeGlyphMetrics {
    /// Unicode page index `0x00..=0xFF` (`textures/font/unicode_page_{page:02x}.png`).
    pub page: u8,
    /// Cropped `[u0, v0, u1, v1]` UV rectangle in the 256×256 `unicode_page_{page:02x}.png` sheet.
    pub uv: [f32; 4],
    /// Rendered quad width in unscaled GUI pixels (`(end_plus_1 - start - 0.02) * 0.5`).
    pub draw_width_px: f32,
    /// Horizontal advance in unscaled GUI pixels (`((end_plus_1 - start) * 0.5 + 1.0).floor()`).
    pub advance_px: f32,
}

/// Exact vanilla 1.8.9 `FontRenderer.renderUnicodeChar` metrics for any BMP Unicode character
/// (`U+0000..=U+FFFF`).
///
/// Uses `font/glyph_sizes.bin` when installed via [`set_glyph_sizes`] / [`set_unicode_glyph_sizes`],
/// and falls back cleanly to 16×16 cell UVs when running headless without Minecraft assets.
#[inline]
pub fn unicode_bmp_metrics(ch: char) -> Option<UnicodeGlyphMetrics> {
    let code = ch as u32;
    if code > 0xFFFF {
        return None;
    }
    let page = (code >> 8) as u8;
    if let Some(byte) = with_font_store(|store| store.get_glyph_size(code as usize)) {
        if byte == 0 {
            return Some(UnicodeGlyphMetrics {
                page,
                uv: [0.0, 0.0, 0.0, 0.0],
                draw_width_px: 0.0,
                advance_px: 0.0,
            });
        }
        let start = f32::from(byte >> 4);
        let end_plus_1 = f32::from((byte & 0x0F) + 1);
        let u_px = ((code & 0xF) * 16) as f32 + start;
        let v_px = (((code >> 4) & 0xF) * 16) as f32;
        let raw_span = (end_plus_1 - start).max(0.0);
        let span = (raw_span - 0.02).max(0.0);
        let uv = [
            u_px / 256.0,
            v_px / 256.0,
            (u_px + span) / 256.0,
            (v_px + 15.98) / 256.0,
        ];
        let draw_width_px = span * 0.5;
        let advance_px = (raw_span * 0.5 + 1.0).floor();
        return Some(UnicodeGlyphMetrics {
            page,
            uv,
            draw_width_px,
            advance_px,
        });
    }

    if ch.is_control() || matches!(code, 0x200B..=0x200F | 0xFE00..=0xFE0F | 0xFEFF) {
        return Some(UnicodeGlyphMetrics {
            page,
            uv: [0.0, 0.0, 0.0, 0.0],
            draw_width_px: 0.0,
            advance_px: 0.0,
        });
    }
    let col = (code & 0xF) as f32;
    let row = ((code >> 4) & 0xF) as f32;
    let inv = 1.0 / FONT_GRID_DIM;
    let uv = [col * inv, row * inv, (col + 1.0) * inv, (row + 1.0) * inv];
    let advance_px = if page == 0x04 {
        unicode_cyrillic_advance(ch)
    } else if let Some(cp437) = char_to_cp437_index(ch) {
        glyph_advance(cp437)
    } else {
        6.0
    };
    Some(UnicodeGlyphMetrics {
        page,
        uv,
        draw_width_px: GLYPH_CELL_PX,
        advance_px,
    })
}

/// Computes `(page, u0, v0, u1, v1, advance_px)` for any BMP Unicode character (`U+0000..=U+FFFF`)
/// per vanilla 1.8.9 `FontRenderer.renderUnicodeChar` (`FontRenderer.java:150-218`).
#[cfg(test)]
#[inline]
pub(crate) fn unicode_glyph_page_uv_advance(ch: char) -> Option<(u8, f32, f32, f32, f32, f32)> {
    let m = unicode_bmp_metrics(ch)?;
    Some((m.page, m.uv[0], m.uv[1], m.uv[2], m.uv[3], m.advance_px))
}

/// Exact vanilla 1.8.9 `FontRenderer.renderUnicodeChar` metrics for a Cyrillic (`U+0400..=U+04FF`)
/// glyph: returns `(uv, draw_width_px, advance_px)`.
///
/// Uses `font/glyph_sizes.bin` when loaded via [`set_unicode_glyph_sizes`] / [`set_glyph_sizes`],
/// falling back to the built-in Cyrillic cell metrics when running headless without Minecraft assets.
#[inline]
pub fn unicode_cyrillic_metrics(ch: char) -> Option<([f32; 4], f32, f32)> {
    let code = ch as u32;
    if !(0x0400..=0x04FF).contains(&code) {
        return None;
    }
    let m = unicode_bmp_metrics(ch)?;
    Some((m.uv, m.draw_width_px, m.advance_px))
}

/// Maps a Cyrillic Unicode scalar (`U+0400..=U+04FF`) to its exact 16x16 grid
/// `[u0, v0, u1, v1]` UV rectangle in vanilla Minecraft's `font/unicode_page_04.png`.
#[cfg(test)]
#[inline]
fn unicode_cyrillic_uv(ch: char) -> Option<[f32; 4]> {
    let code = ch as u32;
    if !(0x0400..=0x04FF).contains(&code) {
        return None;
    }
    let col = (code & 0xF) as f32;
    let row = ((code >> 4) & 0xF) as f32;
    let inv = 1.0 / FONT_GRID_DIM;
    Some([col * inv, row * inv, (col + 1.0) * inv, (row + 1.0) * inv])
}

/// Alias for [`unicode_cyrillic_uv`] matching vanilla `font/unicode_page_04.png`.
#[cfg(test)]
#[inline]
fn unicode_page04_uv(ch: char) -> Option<[f32; 4]> {
    unicode_cyrillic_uv(ch)
}

/// Returns the unscaled horizontal advance width (at `scale = 1.0`) for a Cyrillic
/// glyph in vanilla Minecraft's `font/unicode_page_04.png`.
#[inline]
pub fn unicode_cyrillic_advance(ch: char) -> f32 {
    match ch {
        'І' | 'і' | 'Ї' | 'ї' | 'Ӏ' | 'ӏ' => 3.0,
        'Г' | 'г' | 'Т' | 'т' | 'Ь' | 'ь' | 'С' | 'с' | 'Е' | 'е' | 'Ё' | 'ё' => 5.0,
        'Ж' | 'ж' | 'Ш' | 'ш' | 'Щ' | 'щ' | 'Ю' | 'ю' | 'Ф' | 'ф' | 'Ы' | 'ы' | 'Ъ' | 'ъ' | 'М'
        | 'м' => 7.0,
        _ => 6.0,
    }
}

/// Transliterates common Cyrillic characters (`U+0400..=U+04FF`) into readable ASCII
/// when rendering into an ASCII-only `ascii.png` draw list without a `unicode_page_04.png` batch.
#[inline]
pub fn transliterate_cyrillic(ch: char) -> Option<&'static str> {
    Some(match ch {
        'А' => "A",
        'Б' => "B",
        'В' => "V",
        'Г' => "G",
        'Д' => "D",
        'Е' => "E",
        'Ё' => "Yo",
        'Ж' => "Zh",
        'З' => "Z",
        'И' => "I",
        'Й' => "Y",
        'К' => "K",
        'Л' => "L",
        'М' => "M",
        'Н' => "N",
        'О' => "O",
        'П' => "P",
        'Р' => "R",
        'С' => "S",
        'Т' => "T",
        'У' => "U",
        'Ф' => "F",
        'Х' => "Kh",
        'Ц' => "Ts",
        'Ч' => "Ch",
        'Ш' => "Sh",
        'Щ' => "Shch",
        'Ъ' => "",
        'Ы' => "Y",
        'Ь' => "'",
        'Э' => "E",
        'Ю' => "Yu",
        'Я' => "Ya",
        'а' => "a",
        'б' => "b",
        'в' => "v",
        'г' => "g",
        'д' => "d",
        'е' => "e",
        'ё' => "yo",
        'ж' => "zh",
        'з' => "z",
        'и' => "i",
        'й' => "y",
        'к' => "k",
        'л' => "l",
        'м' => "m",
        'н' => "n",
        'о' => "o",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'т' => "t",
        'у' => "u",
        'ф' => "f",
        'х' => "kh",
        'ц' => "ts",
        'ч' => "ch",
        'ш' => "sh",
        'щ' => "shch",
        'ъ' => "",
        'ы' => "y",
        'ь' => "'",
        'э' => "e",
        'ю' => "yu",
        'я' => "ya",
        // Ukrainian / Belarusian extras
        'Є' => "Ye",
        'є' => "ye",
        'І' => "I",
        'і' => "i",
        'Ї' => "Yi",
        'ї' => "yi",
        'Ґ' => "G",
        'ґ' => "g",
        'Ў' => "U",
        'ў' => "u",
        _ => return None,
    })
}

pub fn set_pack_text_colors(colors: &[Option<u32>; 34]) {
    with_font_store(|store| {
        for (slot, color) in store.colors.iter().zip(colors) {
            slot.store(color.map_or(0, |v| v | 0x1000000), Ordering::Release);
        }
    });
    FONT_REVISION.fetch_add(1, Ordering::Release);
}

pub(crate) fn pack_color(index: usize, fallback: [f32;4]) -> [f32;4] {
    let rgb = with_font_store(|store| store.colors[index].load(Ordering::Acquire));
    if rgb == 0 { return fallback; }
    let [_, r, g, b] = rgb.to_be_bytes();
    [r as f32 / 255., g as f32 / 255., b as f32 / 255., fallback[3]]
}

/// Maps a standard Minecraft `§` color code (`0`-`9`, `a`-`f`) to linear-friendly RGB in `0.0..=1.0`.
#[inline]
pub fn minecraft_color_code(code: char) -> Option<[f32; 3]> {
    let hex: u32 = match code.to_ascii_lowercase() {
        '0' => 0x000000, // Black
        '1' => 0x0000AA, // Dark Blue
        '2' => 0x00AA00, // Dark Green
        '3' => 0x00AAAA, // Dark Aqua
        '4' => 0xAA0000, // Dark Red
        '5' => 0xAA00AA, // Dark Purple
        '6' => 0xFFAA00, // Gold
        '7' => 0xAAAAAA, // Gray
        '8' => 0x555555, // Dark Gray
        '9' => 0x5555FF, // Blue
        'a' => 0x55FF55, // Green
        'b' => 0x55FFFF, // Aqua
        'c' => 0xFF5555, // Red
        'd' => 0xFF55FF, // Light Purple
        'e' => 0xFFFF55, // Yellow
        'f' => 0xFFFFFF, // White
        _ => return None,
    };
    let rgb = pack_color(code.to_digit(16)? as usize, [
        ((hex >> 16) & 0xFF) as f32 / 255.0,
        ((hex >> 8) & 0xFF) as f32 / 255.0,
        (hex & 0xFF) as f32 / 255.0, 1.,
    ]);
    Some([rgb[0],rgb[1],rgb[2]])
}

/// Active vanilla Minecraft `§` formatting state tracked across glyphs.
#[derive(Clone, Copy, Debug)]
struct TextStyle {
    code: Option<u8>,
    color: [f32; 4],
    bold: bool,
    italic: bool,
    underline: bool,
    strikethrough: bool,
    obfuscated: bool,
}

impl TextStyle {
    fn shadow(self) -> [f32;4] {
        let [r,g,b,a] = self.color;
        let dim = [r*0.25,g*0.25,b*0.25,a];
        self.code.map_or(dim, |i| pack_color(16 + i as usize, dim))
    }

    #[inline]
    fn new(base_color: [f32; 4]) -> Self {
        Self {
            color: base_color,
            code: None,
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
            obfuscated: false,
        }
    }

    /// Applies a single vanilla `§` formatting code (`0..=f`, `k`, `l`, `m`, `n`, `o`, `r`).
    ///
    /// Matches vanilla 1.8.9 `FontRenderer.java:361-395`: color codes (`0..=f`) and `r` reset all
    /// style flags (`bold`, `italic`, `underline`, `strikethrough`, `obfuscated`).
    #[inline]
    fn apply_code(&mut self, code: char, base_color: [f32; 4]) {
        let lower = code.to_ascii_lowercase();
        if let Some(rgb) = minecraft_color_code(lower) {
            self.code = lower.to_digit(16).map(|i| i as u8);
            self.color = [rgb[0], rgb[1], rgb[2], base_color[3]];
            self.bold = false;
            self.italic = false;
            self.underline = false;
            self.strikethrough = false;
            self.obfuscated = false;
        } else {
            match lower {
                'k' => self.obfuscated = true,
                'l' => self.bold = true,
                'm' => self.strikethrough = true,
                'n' => self.underline = true,
                'o' => self.italic = true,
                'r' => {
                    self.code = None;
                    self.color = base_color;
                    self.bold = false;
                    self.italic = false;
                    self.underline = false;
                    self.strikethrough = false;
                    self.obfuscated = false;
                }
                _ => {
                    // Unknown format codes reset styles and select white (FontRenderer.java:264–281).
                    self.code = Some(15);
                    self.color = pack_color(15, [1.0, 1.0, 1.0, base_color[3]]);
                    self.bold = false;
                    self.italic = false;
                    self.underline = false;
                    self.strikethrough = false;
                    self.obfuscated = false;
                }
            }
        }
    }
}

/// Maps a Rust `char` to its exact vanilla 1.8.9 `ascii.png` 256-char CP437 grid index
/// (`FontRenderer.java:154-155, 303`), returning `None` if the character is not in CP437.
#[inline]
pub fn char_to_cp437_index(ch: char) -> Option<u8> {
    let code = ch as u32;
    if (32..=126).contains(&code) {
        return Some(code as u8);
    }
    if ch == '\0' {
        return None;
    }
    // Check 0x00..=0x18 (25 accented Latin glyphs) and 0x80..=0xFE (CP437 extended glyphs).
    for (idx, &mapped) in CP437_ASCII_TABLE.iter().enumerate() {
        if mapped == ch {
            return Some(idx as u8);
        }
    }
    None
}

/// Maps a Rust `char` to its exact vanilla 1.8.9 `ascii.png` 256-char CP437 grid index
/// (`FontRenderer.java:303`), falling back to `'?'` (`0x3F`) if unmapped.
#[inline]
pub fn char_to_ascii_byte(ch: char) -> u8 {
    char_to_cp437_index(ch).unwrap_or(b'?')
}

/// Deterministically scrambles an ASCII/CP437 printable glyph (`§k` obfuscated style) while
/// preserving its exact live pixel advance width (`FontRenderer.java:305-319`).
fn obfuscate_ascii_byte(byte: u8, salt: u32) -> u8 {
    if byte == b' ' {
        return b' ';
    }
    let target_tenths = (glyph_advance(byte) * 10.0).round() as u32;
    let mut matching = [0u8; 94];
    let mut count = 0usize;
    for candidate in 33u8..=126u8 {
        if (glyph_advance(candidate) * 10.0).round() as u32 == target_tenths {
            matching[count] = candidate;
            count += 1;
        }
    }
    if count == 0 {
        return byte;
    }
    let hash = salt
        .wrapping_mul(2_654_435_761)
        .wrapping_add((byte as u32).wrapping_mul(2_246_822_519));
    matching[(hash as usize) % count]
}

/// Returns `true` for Unicode scalars that are invisible / zero-width in vanilla 1.8.9
/// `FontRenderer` (non-BMP scalars `> U+FFFF` encoded as UTF-16 surrogates with `glyphWidth == 0`,
/// C0/C1 control characters, zero-width spaces/joiners, BOM, and emoji variation selectors).
#[inline]
fn is_invisible_font_char(ch: char) -> bool {
    let code = ch as u32;
    code > 0xFFFF
        || ch.is_control()
        || matches!(code, 0x200B..=0x200F | 0xFE00..=0xFE0F | 0xFEFF)
}

/// Exact vanilla 1.8.9 `FontRenderer.getCharWidth` single-character unscaled advance width
/// (`FontRenderer.java:150-218, 425-454`).
///
/// Non-BMP Unicode scalars (`> U+FFFF`, encoded in Java UTF-16 as surrogate pairs in
/// `0xD800..=0xDFFF` where `glyph_sizes.bin` is `0`) and zero-width / unmapped BMP glyphs
/// return `0.0` (invisible, matching vanilla 1.8.9 — never falling back to `'?'`).
#[inline]
pub fn unicode_char_advance(ch: char, force_unicode: bool) -> f32 {
    if ch == ' ' {
        glyph_advance(b' ')
    } else if !force_unicode
        && let Some(cp437) = char_to_cp437_index(ch)
    {
        glyph_advance(cp437)
    } else if let Some(metrics) = unicode_bmp_metrics(ch) {
        metrics.advance_px
    } else {
        0.0
    }
}

/// The base game's ASCII atlas is independent of the reloadable resource stack.
pub const PIXEL_FONT_KEY: u64 = u64::from_be_bytes(*b"VlkPixel");

/// Reserved for the active account so a busy server cannot evict its profile portrait.
pub const PROFILE_SKIN_KEY: u64 = u64::from_be_bytes(*b"valkHead");
static PIXEL_WIDTHS: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();

pub fn install_pixel_metrics(widths: [f32; 256]) {
    let _ = PIXEL_WIDTHS.set(widths);
}

pub(crate) fn pixel_available() -> bool { PIXEL_WIDTHS.get().is_some() }

#[inline]
fn bitmap_advance<const FIXED: bool>(byte: u8) -> f32 {
    if FIXED && let Some(widths) = PIXEL_WIDTHS.get() {
        return if byte == b' ' { 4. } else { widths[byte as usize] };
    }
    glyph_advance(byte)
}

/// Measures the rendered pixel width of `text` at `scale`, respecting vanilla Minecraft `§`
/// formatting codes (skipping `§X` pairs and adding `+1px` per `§l` bold character) as well
/// as ASCII-fallback Cyrillic transliteration.
pub fn measure_text(scale: f32, text: &str) -> f32 {
    measure_bitmap::<false>(scale, text)
}

pub(crate) fn measure_bitmap<const FIXED: bool>(scale: f32, text: &str) -> f32 {
    if !scale.is_finite() || scale <= 0.0 || text.is_empty() {
        return 0.0;
    }

    // Printable ASCII maps directly to CP437 and cannot contain a § code.
    // Keep the original accumulation order and resource-pack glyph metrics.
    if text.is_ascii() {
        return text.bytes().filter(|b| !b.is_ascii_control())
            .fold(0., |width, b| width + bitmap_advance::<FIXED>(b) * scale);
    }

    let mut width = 0.0_f32;
    let mut style = TextStyle::new([1.0, 1.0, 1.0, 1.0]);
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '§' {
            if let Some(code) = chars.next() {
                style.apply_code(code, [1.0, 1.0, 1.0, 1.0]);
            }
            continue;
        }
        if is_invisible_font_char(ch) {
            continue;
        }
        let bold_extra = if style.bold { 1.0 } else { 0.0 };
        if let Some(trans) = transliterate_cyrillic(ch) {
            for b in trans.bytes() {
                width += (bitmap_advance::<FIXED>(b) + bold_extra) * scale;
            }
        } else {
            let byte = char_to_ascii_byte(ch);
            width += (bitmap_advance::<FIXED>(byte) + bold_extra) * scale;
        }
    }
    width
}

/// Measures the rendered pixel width of mixed ASCII + Unicode BMP (`unicode_page_XX.png`) `text`
/// at `scale`, respecting vanilla `§` formatting codes, `+1px` per `§l` bold character, live
/// `font/glyph_sizes.bin` metrics, and `force_unicode_font()` (`FontRenderer.java:150-218`).
pub fn measure_unicode_text(scale: f32, text: &str) -> f32 {
    if !scale.is_finite() || scale <= 0.0 || text.is_empty() {
        return 0.0;
    }

    walk_unicode_text(scale, text, |_| {})
}

/// Cumulative caret positions in unscaled GUI pixels. Formatting has zero width.
pub fn chat_carets(text: &str) -> Vec<f32> {
    let mut positions = vec![0.0];
    walk_unicode_text(1.0, text, |x| positions.push(x));
    positions
}

fn walk_unicode_text(scale: f32, text: &str, mut advance: impl FnMut(f32)) -> f32 {
    let force_unicode = force_unicode_font();
    let mut width = 0.0_f32;
    let mut style = TextStyle::new([1.0, 1.0, 1.0, 1.0]);
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '§' {
            if let Some(code) = chars.next() {
                style.apply_code(code, [1.0, 1.0, 1.0, 1.0]);
            }
            continue;
        }
        let base_adv = unicode_char_advance(ch, force_unicode);
        let bold_extra = if style.bold && base_adv > 0.0 { 1.0 } else { 0.0 };
        width += (base_adv + bold_extra) * scale;
        advance(width);
    }
    width
}

/// Packed indexed 2D quad buffer designed to be uploaded and drawn in a single `wgpu` draw call.
#[derive(Clone, Debug, Default)]
pub struct UiDrawList {
    pub vertices: Vec<UiVertex>,
    pub indices: Vec<u32>,
}

impl UiDrawList {
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Pre-allocates vertex and index storage for `quad_capacity` quads.
    #[inline]
    pub fn with_capacity(quad_capacity: usize) -> Self {
        Self {
            vertices: Vec::with_capacity(quad_capacity.saturating_mul(4)),
            indices: Vec::with_capacity(quad_capacity.saturating_mul(6)),
        }
    }

    /// Resets the draw list while retaining allocated capacity for zero-allocation frame reuse.
    #[inline]
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
    }

    /// Appends all vertices and rebased indices from `other` into `self`.
    #[inline]
    pub fn append(&mut self, other: &Self) {
        if other.indices.is_empty() {
            return;
        }
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        self.indices.extend(other.indices.iter().map(|&idx| base + idx));
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    #[inline]
    pub fn quad_count(&self) -> usize {
        self.indices.len() / 6
    }

    #[inline]
    pub fn vertex_bytes(&self) -> &[u8] {
        bytemuck::cast_slice(&self.vertices)
    }

    #[inline]
    pub fn index_bytes(&self) -> &[u8] {
        bytemuck::cast_slice(&self.indices)
    }

    #[inline]
    fn sanitize_color(color: [f32; 4]) -> [f32; 4] {
        [
            if color[0].is_finite() { color[0].clamp(0.0, 1.0) } else { 0.0 },
            if color[1].is_finite() { color[1].clamp(0.0, 1.0) } else { 0.0 },
            if color[2].is_finite() { color[2].clamp(0.0, 1.0) } else { 0.0 },
            if color[3].is_finite() { color[3].clamp(0.0, 1.0) } else { 0.0 },
        ]
    }

    /// Sanitizes color for textured quads while preserving the negative alpha sentinel (`-1.0`)
    /// used by `ui.wgsl` to render alpha-masked enchantment glint on item silhouettes.
    #[inline]
    pub(crate) fn sanitize_textured_color(color: [f32; 4]) -> [f32; 4] {
        [
            if color[0].is_finite() { color[0].clamp(0.0, 1.0) } else { 0.0 },
            if color[1].is_finite() { color[1].clamp(0.0, 1.0) } else { 0.0 },
            if color[2].is_finite() { color[2].clamp(0.0, 1.0) } else { 0.0 },
            if color[3].is_finite() { color[3].clamp(-1.0, 1.0) } else { 0.0 },
        ]
    }

    /// All rectangular, rotated and glyph quads use the same winding.
    #[inline]
    pub(crate) fn append_quad(&mut self, vertices: [UiVertex; 4]) {
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&vertices);
        self.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// Appends bitmap ASCII text using vanilla Minecraft `ascii.png` 16x16 grid UVs.
    ///
    /// Supports full vanilla Minecraft `§` formatting codes:
    /// - `§0`–`§f`: exact 16 vanilla RGB colors (also resets active style flags)
    /// - `§l`: bold (`+scale` horizontal double-draw and `+scale` advance)
    /// - `§o`: italic (top vertices skewed `+1.5 * scale`)
    /// - `§n`: underline (1px solid `SOLID_UV` bar beneath baseline)
    /// - `§m`: strikethrough (1px solid `SOLID_UV` bar across midline)
    /// - `§k`: obfuscated (same-width scrambled glyph)
    /// - `§r`: reset color and all style flags
    ///
    /// Cyrillic characters (`U+0400..=U+04FF`) are cleanly transliterated in ASCII-only mode;
    /// use [`push_unicode_text`] when a `font/unicode_page_04.png` draw list is also bound.
    /// Returns the total horizontal advance width in pixels.
    pub fn push_text(
        &mut self,
        x: f32,
        y: f32,
        scale: f32,
        text: &str,
        color: [f32; 4],
        shadow: bool,
    ) -> f32 {
        push_bitmap_text::<false>(self, None, None, x, y, scale, text, color, shadow)
    }

    pub(crate) fn push_pixel_text(
        &mut self, x:f32, y:f32, scale:f32, text:&str, color:[f32;4], shadow:bool,
    ) -> f32 {
        push_bitmap_text::<true>(self, None, None, x, y, scale, text, color, shadow)
    }

    /// Alias for [`Self::push_text`] with full vanilla `§` color and style formatting.
    #[inline]
    pub fn push_formatted_text(
        &mut self,
        x: f32,
        y: f32,
        scale: f32,
        text: &str,
        color: [f32; 4],
        shadow: bool,
    ) -> f32 {
        self.push_text(x, y, scale, text, color, shadow)
    }

    /// Appends vanilla 1.8.9 Standard Galactic Alphabet (SGA) runic text directly using textured
    /// `assets/minecraft/textures/font/ascii_sga.png` 16×16 glyph grid UVs and live
    /// [`sga_glyph_advance`] character widths (`FontRenderer.renderDefaultChar`, `FontRenderer.java:160-178`).
    ///
    /// Bind the draw list to `ScreenTexture::FontSga` (`textures/font/ascii_sga.png`).
    /// Matches `mc.standardGalacticFontRenderer` (`GuiEnchantment.java:156-175`) and returns
    /// the total horizontal advance width in pixels (matching [`measure_sga_text`]).
    pub fn push_sga_text(
        &mut self,
        x: f32,
        y: f32,
        scale: f32,
        text: &str,
        color: [f32; 4],
    ) -> f32 {
        if !(x.is_finite() && y.is_finite() && scale.is_finite()) || scale <= 0.0 || text.is_empty()
        {
            return 0.0;
        }

        let fg = Self::sanitize_color(color);
        let mut cursor_x = x;
        let mut chars = text.chars();
        while let Some(ch) = chars.next() {
            if ch == '§' {
                let _ = chars.next();
                continue;
            }
            if ch == ' ' {
                cursor_x += 4.0 * scale;
                continue;
            }
            let lower = ch.to_ascii_lowercase();
            let byte = char_to_ascii_byte(lower);
            let adv = sga_glyph_advance(lower);
            // Exact vanilla `FontRenderer.renderDefaultChar` (`FontRenderer.java:161-177`):
            // quad width = charWidth - 1.01, height = 7.99, cropped UV inside the 128×128 cell grid.
            let draw_w_unscaled = (adv - 1.01).clamp(0.0, 7.99);
            if draw_w_unscaled > 0.0 {
                let u_px = ((byte % 16) as f32) * 8.0;
                let v_px = ((byte / 16) as f32) * 8.0;
                let uv = [
                    u_px / 128.0,
                    v_px / 128.0,
                    (u_px + draw_w_unscaled) / 128.0,
                    (v_px + 7.99) / 128.0,
                ];
                self.push_textured_rect(
                    cursor_x,
                    y,
                    draw_w_unscaled * scale,
                    7.99 * scale,
                    uv,
                    fg,
                );
            }
            cursor_x += adv * scale;
        }
        cursor_x - x
    }
}

/// Exact vanilla 1.8.9 `FontRenderer.readFontTexture()` advance widths (in unscaled pixels)
/// computed from `assets/minecraft/textures/font/ascii_sga.png` for `'a'..='z'`.
pub const SGA_GLYPH_ADVANCES: [u8; 26] = [
    6, 6, 3, 6, 6, 6, 4, 6, 2, 2, 6, 4, 6, // a..m
    5, 5, 4, 6, 5, 3, 6, 6, 6, 6, 6, 4, 6, // n..z
];

/// Returns the unscaled horizontal advance width (at `scale = 1.0`) for a Standard Galactic
/// Alphabet glyph matching vanilla 1.8.9 `mc.standardGalacticFontRenderer` (`ascii_sga.png`),
/// reading live pack widths installed via [`set_sga_glyph_advances`] when present.
#[inline]
pub fn sga_glyph_advance(ch: char) -> f32 {
    if ch == ' ' {
        return 4.0;
    }
    let lower = ch.to_ascii_lowercase();
    let byte = char_to_ascii_byte(lower);
    if let Some(custom) = with_font_store(|store| store.get_sga(byte)) {
        return custom;
    }
    if lower.is_ascii_lowercase() {
        SGA_GLYPH_ADVANCES[(lower as u8 - b'a') as usize] as f32
    } else {
        glyph_advance(byte)
    }
}

/// Measures the rendered pixel width of Standard Galactic Alphabet `text` at `scale`,
/// using exact vanilla 1.8.9 `ascii_sga.png` character widths.
pub fn measure_sga_text(scale: f32, text: &str) -> f32 {
    if !scale.is_finite() || scale <= 0.0 || text.is_empty() {
        return 0.0;
    }
    let mut width = 0.0_f32;
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '§' {
            let _ = chars.next();
            continue;
        }
        width += sga_glyph_advance(ch) * scale;
    }
    width
}

/// Emits one styled glyph for a single pass (`shadow_pass = true` emits only the drop-shadow
/// offset pass; `shadow_pass = false` emits only the foreground pass), matching vanilla
/// `FontRenderer.renderString` two-pass shadow-before-foreground painter's order.
#[allow(clippy::too_many_arguments)]
fn emit_styled_glyph_pass(
    glyph_list: &mut UiDrawList,
    cursor_x: f32,
    y: f32,
    scale: f32,
    uv: [f32; 4],
    style: TextStyle,
    shadow_pass: bool,
) {
    emit_styled_glyph_pass_sized(
        glyph_list,
        cursor_x,
        y,
        GLYPH_CELL_PX * scale,
        GLYPH_CELL_PX * scale,
        scale,
        scale,
        uv,
        style,
        shadow_pass,
    );
}

#[allow(clippy::too_many_arguments)]
fn emit_styled_glyph_pass_sized(
    glyph_list: &mut UiDrawList,
    cursor_x: f32,
    y: f32,
    glyph_w: f32,
    glyph_h: f32,
    scale: f32,
    offset_step: f32,
    uv: [f32; 4],
    style: TextStyle,
    shadow_pass: bool,
) {
    if glyph_w <= 0.0 || glyph_h <= 0.0 {
        return;
    }
    // Vanilla 1.8.9 FontRenderer.java:163, 205: italic skew is ±1.0 px (top +1, bottom -1).
    let italic_skew = if style.italic { scale } else { 0.0 };
    let active_color = style.color;

    if shadow_pass {
        let shadow_color = style.shadow();
        glyph_list.push_textured_quad_skewed(
            cursor_x + offset_step,
            y + offset_step,
            glyph_w,
            glyph_h,
            italic_skew,
            uv,
            shadow_color,
        );
        if style.bold {
            glyph_list.push_textured_quad_skewed(
                cursor_x + 2.0 * offset_step,
                y + offset_step,
                glyph_w,
                glyph_h,
                italic_skew,
                uv,
                shadow_color,
            );
        }
    } else {
        glyph_list.push_textured_quad_skewed(
            cursor_x,
            y,
            glyph_w,
            glyph_h,
            italic_skew,
            uv,
            active_color,
        );
        if style.bold {
            glyph_list.push_textured_quad_skewed(
                cursor_x + offset_step,
                y,
                glyph_w,
                glyph_h,
                italic_skew,
                uv,
                active_color,
            );
        }
    }
}

/// Emits underline (`§n`) and strikethrough (`§m`) solid bars for one character advance span
/// during a single pass (`shadow_pass = true` for shadow pass, `false` for foreground pass).
#[allow(clippy::too_many_arguments)]
fn emit_style_bars_pass(
    solid_list: &mut UiDrawList,
    cursor_x: f32,
    y: f32,
    scale: f32,
    advance: f32,
    style: TextStyle,
    shadow_pass: bool,
) {
    if !style.underline && !style.strikethrough {
        return;
    }
    let active_color = style.color;
    let draw_color = if shadow_pass {
        style.shadow()
    } else {
        active_color
    };
    let bar_h = scale;
    let off = if shadow_pass { scale } else { 0.0 };

    if style.strikethrough {
        // Exact vanilla `FontRenderer.java:357-360`: `FONT_HEIGHT = 9`, `FONT_HEIGHT / 2 = 4`,
        // quad spans `[posY + 4 - 1, posY + 4]` -> top edge at `y + 3.0 * scale`, height `1.0 * scale`.
        let strike_y = y + 3.0 * scale;
        solid_list.push_rect(cursor_x + off, strike_y + off, advance, bar_h, draw_color);
    }

    if style.underline {
        // Vanilla 1.8.9 FontRenderer.java:370-374: starts at posX - 1 to join seamlessly across glyphs.
        let under_y = y + 8.0 * scale;
        solid_list.push_rect(
            cursor_x - scale + off,
            under_y + off,
            advance + scale,
            bar_h,
            draw_color,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn push_bitmap_pass<const FIXED: bool>(
    ascii_list: &mut UiDrawList,
    mut unicode04: Option<&mut UiDrawList>,
    solid_list: &mut Option<&mut UiDrawList>,
    x: f32,
    y: f32,
    scale: f32,
    text: &str,
    base_color: [f32; 4],
    obf_salt: u32,
    shadow_pass: bool,
) -> f32 {
    let mut style = TextStyle::new(base_color);
    let mut cursor_x = x;
    let mut char_index = 0u32;

    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '§' {
            if let Some(code) = chars.next() {
                style.apply_code(code, base_color);
            }
            continue;
        }
        if is_invisible_font_char(ch) {
            continue;
        }

        if let Some(unicode04_list) = unicode04.as_deref_mut()
            && let Some((cyr_uv, cyr_w, cyr_adv)) = unicode_cyrillic_metrics(ch)
        {
            let bold_add = if style.bold && cyr_adv > 0.0 { 1.0 } else { 0.0 };
            let advance = (cyr_adv + bold_add) * scale;
            let (uv, draw_w) = if style.obfuscated {
                let scrambled_code =
                    0x0410 + ((char_index.wrapping_add(obf_salt).wrapping_mul(37) + (ch as u32)) % 64);
                let scrambled_ch = char::from_u32(scrambled_code).unwrap_or(ch);
                unicode_cyrillic_metrics(scrambled_ch)
                    .map_or((cyr_uv, cyr_w), |(u, w, _)| (u, w))
            } else {
                (cyr_uv, cyr_w)
            };
            // Vanilla FontRenderer.java:322-350: Unicode glyphs use 0.5*scale shadow & bold offset.
            emit_styled_glyph_pass_sized(
                unicode04_list,
                cursor_x,
                y,
                draw_w * scale,
                GLYPH_CELL_PX * scale,
                scale,
                0.5 * scale,
                uv,
                style,
                shadow_pass,
            );
            if advance > 0.0 {
                let bars = solid_list.as_deref_mut().unwrap_or(ascii_list);
                emit_style_bars_pass(bars, cursor_x, y, scale, advance, style, shadow_pass);
            }
            cursor_x += advance;
            char_index = char_index.wrapping_add(1);
            continue;
        }

        // A Cyrillic letter may produce several ASCII cells. Count each
        // emitted cell once for spacing, formatting and obfuscation.
        let single;
        let bytes = if unicode04.is_none() && let Some(text) = transliterate_cyrillic(ch) {
            text.as_bytes()
        } else {
            single = [char_to_ascii_byte(ch)];
            &single[..]
        };
        for &raw_byte in bytes {
            let byte = if style.obfuscated {
                obfuscate_ascii_byte(raw_byte, char_index.wrapping_add(obf_salt))
            } else {
                raw_byte
            };
            let advance = (bitmap_advance::<FIXED>(raw_byte) + if style.bold { 1.0 } else { 0.0 }) * scale;

            if byte != b' ' {
                emit_styled_glyph_pass(
                    ascii_list,
                    cursor_x,
                    y,
                    scale,
                    glyph_uv(byte),
                    style,
                    shadow_pass,
                );
            }
            let bars = solid_list.as_deref_mut().unwrap_or(ascii_list);
            emit_style_bars_pass(bars, cursor_x, y, scale, advance, style, shadow_pass);

            cursor_x += advance;
            char_index = char_index.wrapping_add(1);
        }
    }

    cursor_x - x
}

#[allow(clippy::too_many_arguments)]
fn push_bitmap_text<const FIXED: bool>(
    font_list: &mut UiDrawList,
    mut unicode04: Option<&mut UiDrawList>,
    mut solid_list: Option<&mut UiDrawList>,
    x: f32,
    y: f32,
    scale: f32,
    text: &str,
    default_color: [f32; 4],
    shadow: bool,
) -> f32 {
    if !(x.is_finite() && y.is_finite() && scale.is_finite()) || scale <= 0.0 || text.is_empty() {
        return 0.0;
    }

    let base_color = UiDrawList::sanitize_color(default_color);
    // Numeric HUD labels and key names need neither style parsing nor CP437 lookup.
    // Validate the fixed cell and color once per pass. The pen can still overflow.
    if unicode04.is_none() && text.is_ascii() {
        let cell = GLYPH_CELL_PX * scale;
        let mut pass = |offset: f32, top: f32, color| {
            let mut cursor = x;
            for byte in text.bytes().filter(|b| !b.is_ascii_control()) {
                let left = if offset == 0. { cursor } else { cursor + offset };
                if byte != b' ' && cell.is_finite() && top.is_finite() && left.is_finite() {
                    font_list.append_glyph_quad([left, top, cell, cell], 0., glyph_uv(byte), color);
                }
                cursor += bitmap_advance::<FIXED>(byte) * scale;
            }
            cursor - x
        };
        // Offset each shadow glyph after advancing the unshifted pen. Moving
        // the origin would change rounding for fractional resource-pack widths.
        if shadow {
            let [r, g, b, a] = base_color;
            pass(scale, y + scale, [r * 0.25, g * 0.25, b * 0.25, a]);
        }
        return pass(0., y, base_color);
    }
    let obf_salt = obfuscation_tick();

    // Finish the entire shadow pass before drawing any foreground glyphs.
    let mut draw = |shadow_pass| {
        push_bitmap_pass::<FIXED>(
            font_list,
            unicode04.as_deref_mut(),
            &mut solid_list,
            x, y, scale, text, base_color, obf_salt, shadow_pass,
        )
    };
    if shadow {
        draw(true);
    }
    draw(false)
}

/// Renders vanilla `§`-formatted text routing ASCII glyphs to `font_list` and underline (`§n`) /
/// strikethrough (`§m`) bars to `solid_list`.
///
/// Returns the total horizontal advance width in pixels.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn push_text_formatted_with_solid(
    font_list: &mut UiDrawList,
    solid_list: &mut UiDrawList,
    x: f32,
    y: f32,
    scale: f32,
    text: &str,
    default_color: [f32; 4],
    shadow: bool,
) -> f32 {
    push_bitmap_text::<false>(
        font_list,
        None,
        Some(solid_list),
        x,
        y,
        scale,
        text,
        default_color,
        shadow,
    )
}

/// Renders mixed ASCII + Cyrillic (`U+0400..=U+04FF`) text with full vanilla `§` formatting:
/// - Printable ASCII & CP437 (`ascii.png` 256-char table) -> `ascii_list` (`font/ascii.png`)
/// - Cyrillic (`U+0400..=U+04FF`) -> `unicode04_list` (`font/unicode_page_04.png`)
/// - Underline (`§n`) & strikethrough (`§m`) bars -> `solid_list` (or `ascii_list` if `None`)
///
/// Uses vanilla 1.8.9 two-pass shadow-before-foreground ordering so later shadows never overlap
/// earlier foreground glyphs. Returns the total horizontal advance width in pixels.
#[allow(clippy::too_many_arguments)]
pub fn push_unicode_text(
    ascii_list: &mut UiDrawList,
    unicode04_list: &mut UiDrawList,
    solid_list: Option<&mut UiDrawList>,
    x: f32,
    y: f32,
    scale: f32,
    text: &str,
    default_color: [f32; 4],
    shadow: bool,
) -> f32 {
    push_bitmap_text::<false>(
        ascii_list,
        Some(unicode04_list),
        solid_list,
        x, y, scale, text, default_color, shadow,
    )
}

#[allow(clippy::too_many_arguments)]
fn push_unicode_text_paged_pass(
    ascii_list: &mut UiDrawList,
    unicode_pages: &mut BTreeMap<u8, UiDrawList>,
    solid_list: &mut Option<&mut UiDrawList>,
    x: f32,
    y: f32,
    scale: f32,
    text: &str,
    base_color: [f32; 4],
    obf_salt: u32,
    force_unicode: bool,
    shadow_pass: bool,
) -> f32 {
    let mut style = TextStyle::new(base_color);
    let mut cursor_x = x;
    let mut char_index = 0u32;

    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '§' {
            if let Some(code) = chars.next() {
                style.apply_code(code, base_color);
            }
            continue;
        }

        if ch == ' ' {
            let advance = (glyph_advance(b' ') + if style.bold { 1.0 } else { 0.0 }) * scale;
            let bars = solid_list.as_deref_mut().unwrap_or(ascii_list);
            emit_style_bars_pass(bars, cursor_x, y, scale, advance, style, shadow_pass);
            cursor_x += advance;
            char_index = char_index.wrapping_add(1);
            continue;
        }

        if !force_unicode
            && let Some(raw_byte) = char_to_cp437_index(ch)
        {
            let byte = if style.obfuscated {
                obfuscate_ascii_byte(raw_byte, char_index.wrapping_add(obf_salt))
            } else {
                raw_byte
            };
            let base_adv = glyph_advance(raw_byte);
            let advance = (base_adv + if style.bold && base_adv > 0.0 { 1.0 } else { 0.0 }) * scale;

            emit_styled_glyph_pass(
                ascii_list,
                cursor_x,
                y,
                scale,
                glyph_uv(byte),
                style,
                shadow_pass,
            );
            if advance > 0.0 {
                let bars = solid_list.as_deref_mut().unwrap_or(ascii_list);
                emit_style_bars_pass(bars, cursor_x, y, scale, advance, style, shadow_pass);
            }
            cursor_x += advance;
            char_index = char_index.wrapping_add(1);
            continue;
        }

        if let Some(metrics) = unicode_bmp_metrics(ch) {
            let bold_add = if style.bold && metrics.advance_px > 0.0 {
                1.0
            } else {
                0.0
            };
            let advance = (metrics.advance_px + bold_add) * scale;
            if metrics.draw_width_px > 0.0 {
                let (page, uv, draw_w) = if style.obfuscated {
                    if metrics.page == 0x04 {
                        let scrambled_code = 0x0410
                            + ((char_index.wrapping_add(obf_salt).wrapping_mul(37) + (ch as u32)) % 64);
                        let scrambled_ch = char::from_u32(scrambled_code).unwrap_or(ch);
                        unicode_bmp_metrics(scrambled_ch).map_or(
                            (metrics.page, metrics.uv, metrics.draw_width_px),
                            |m| (m.page, m.uv, m.draw_width_px),
                        )
                    } else if let Some(cp437) = char_to_cp437_index(ch) {
                        let obf_b = obfuscate_ascii_byte(cp437, char_index.wrapping_add(obf_salt));
                        let obf_ch = CP437_ASCII_TABLE[obf_b as usize];
                        unicode_bmp_metrics(obf_ch).map_or(
                            (metrics.page, metrics.uv, metrics.draw_width_px),
                            |m| (m.page, m.uv, m.draw_width_px),
                        )
                    } else {
                        (metrics.page, metrics.uv, metrics.draw_width_px)
                    }
                } else {
                    (metrics.page, metrics.uv, metrics.draw_width_px)
                };
                // Vanilla FontRenderer.java:322-350: Unicode glyphs use 0.5*scale shadow & bold offset.
                let page_list = unicode_pages.entry(page).or_default();
                emit_styled_glyph_pass_sized(
                    page_list,
                    cursor_x,
                    y,
                    draw_w * scale,
                    GLYPH_CELL_PX * scale,
                    scale,
                    0.5 * scale,
                    uv,
                    style,
                    shadow_pass,
                );
            }
            if advance > 0.0 {
                let bars = solid_list.as_deref_mut().unwrap_or(ascii_list);
                emit_style_bars_pass(bars, cursor_x, y, scale, advance, style, shadow_pass);
            }
            cursor_x += advance;
            char_index = char_index.wrapping_add(1);
            continue;
        }

        // Exact vanilla 1.8.9 `FontRenderer.java:192-195`: non-BMP Unicode scalars (> U+FFFF,
        // encoded in Java UTF-16 as surrogate pairs in `0xD800..=0xDFFF` where `glyph_sizes.bin`
        // is `0`) have 0px advance and emit zero quads (never falling back to '?'!).
    }

    cursor_x - x
}

/// Renders mixed ASCII + full multi-page Unicode BMP (`U+0000..=U+FFFF`, `unicode_page_XX.png`)
/// text with full vanilla `§` formatting and `force_unicode_font()` support (`FontRenderer.java:150-218`):
/// - CP437 glyphs (when `!force_unicode_font()`) -> `ascii_list` (`textures/font/ascii.png`)
/// - Unicode BMP glyphs (or all non-space BMP chars when `force_unicode_font()`) -> `unicode_pages[page]`
/// - Underline (`§n`) & strikethrough (`§m`) bars -> `solid_list` (or `ascii_list` if `None`)
///
/// Uses vanilla 1.8.9 two-pass shadow-before-foreground ordering and returns the exact total
/// horizontal advance width in pixels (matching [`measure_unicode_text`]).
#[allow(clippy::too_many_arguments)]
pub fn push_unicode_text_paged(
    ascii_list: &mut UiDrawList,
    unicode_pages: &mut BTreeMap<u8, UiDrawList>,
    mut solid_list: Option<&mut UiDrawList>,
    x: f32,
    y: f32,
    scale: f32,
    text: &str,
    default_color: [f32; 4],
    shadow: bool,
) -> f32 {
    if !(x.is_finite() && y.is_finite() && scale.is_finite()) || scale <= 0.0 || text.is_empty() {
        return 0.0;
    }

    let base_color = UiDrawList::sanitize_color(default_color);
    let obf_salt = obfuscation_tick();
    let force_unicode = force_unicode_font();

    let mut draw = |shadow_pass| {
        push_unicode_text_paged_pass(
            ascii_list,
            unicode_pages,
            &mut solid_list,
            x, y, scale, text, base_color, obf_salt, force_unicode, shadow_pass,
        )
    };
    if shadow {
        draw(true);
    }
    draw(false)
}

#[cfg(test)]
mod tests;

#[test]
fn custom_text_colors_reset_and_keep_opacity() {
    let mut colors = [None;34];
    colors[2] = Some(0x00ffff);
    colors[18] = Some(0x0000ff);
    set_pack_text_colors(&colors);
    let mut style = TextStyle::new([1.;4]);
    style.apply_code('2',[0.5;4]);
    assert_eq!(style.color,[0.,1.,1.,0.5]);
    assert_eq!(style.shadow(),[0.,0.,1.,0.5]);
    style.apply_code('r',[1.;4]);
    assert_eq!(style.shadow(),[0.25,0.25,0.25,1.]);
    set_pack_text_colors(&[None;34]);
    assert_ne!(minecraft_color_code('2'),Some([0.,1.,1.]));
}
