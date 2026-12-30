use super::*;

#[test]
fn glass_shading_matches_per_vertex_gradient() {
    let [x, y, w, h] = [17.25, -9.75, 43., 27.5];
    let fill = [0.63, 0.45, 0.92, 0.4];
    let edge = [0.24, 0.68, 0.7, 0.3];
    for radius in [0., 0.8, 1.5, 6., 99.] {
        let mut draw = UiDrawList::new();
        draw.push_rect(10., 10., 20., 30., [1.; 4]);
        let mut reference = draw.clone();
        draw.push_glass([x, y, w, h], radius, fill, edge);
        let start = reference.vertices.len();
        reference.push_rounded_rect(x, y, w, h, radius, fill);
        let rim = reference.vertices.len();
        reference.push_rounded_border(x, y, w, h, radius, false, edge);
        for (i, v) in reference.vertices.iter_mut().enumerate().skip(start) {
            let t = ((v.pos[1] - y) / h).clamp(0., 1.);
            if i < rim {
                for channel in &mut v.color[..3] {
                    *channel += (1. - *channel) * (1. - t) * 0.105;
                }
            } else {
                v.color[3] *= 1. - 0.61 * t;
            }
        }
        assert_eq!(draw.vertex_bytes(), reference.vertex_bytes());
        assert_eq!(draw.indices, reference.indices);
    }
}

#[test]
fn plain_ascii_matches_formatted_glyphs_and_metrics() {
    let ascii: String = (0..=127u8).map(char::from).collect();
    for custom in [false, true] {
        if custom {
            set_ascii_glyph_advances(&std::array::from_fn(|i| (i % 23) as f32 * 0.43));
        }
        for text in [ascii.as_str(), "  FPS 240 ", "W", "\n\r\t", ""] {
            // A reset has no effect on a fresh string and forces the full parser.
            let formatted = format!("§r{text}");
            for (x, scale) in [(12.3, 1.125), (-0., 0.5), (-9., 2.), (3., f32::MAX)] {
                assert_eq!(measure_text(scale, text), measure_text(scale, &formatted));
                for shadow in [true, false] {
                    let mut plain = UiDrawList::new();
                    plain.push_rect(1., 2., 3., 4., [1.; 4]);
                    let mut reference = plain.clone();
                    let color = [f32::NAN, -1., 2., 0.92];
                    let a = plain.push_text(x, 2.5, scale, text, color, shadow);
                    let b = reference.push_text(x, 2.5, scale, &formatted, color, shadow);
                    assert_eq!(a.to_bits(), b.to_bits());
                    assert_eq!(plain.vertex_bytes(), reference.vertex_bytes());
                    assert_eq!(plain.indices, reference.indices);
                }
            }
        }
    }
    clear_ascii_glyph_advances();
}

#[test]
fn vanilla_formatting_codes_bold_italic_underline_strike_obfuscated_and_reset() {
    let mut draw = UiDrawList::new();
    let scale = 2.0;

    // Bold adds +1px per char and double-draws each glyph
    let normal_w = measure_text(scale, "AB");
    let bold_w = measure_text(scale, "§lAB");
    assert!((bold_w - (normal_w + 2.0 * scale)).abs() < 1e-4);

    let emitted_w = draw.push_text(0.0, 0.0, scale, "§a§lAB§rC", [1.0, 1.0, 1.0, 1.0], false);
    assert!((emitted_w - measure_text(scale, "§a§lAB§rC")).abs() < 1e-4);
    // 'A' bold (2 quads) + 'B' bold (2 quads) + 'C' normal (1 quad) = 5 quads
    assert_eq!(draw.quad_count(), 5);
    // First quad is green (§a = 0x55FF55), last quad is reset white (§r)
    assert_eq!(draw.vertices[0].color, [85.0 / 255.0, 1.0, 85.0 / 255.0, 1.0]);
    assert_eq!(draw.vertices[4 * 4].color, [1.0, 1.0, 1.0, 1.0]);
    // Bold second pass of 'A' is offset by +scale horizontally
    assert!((draw.vertices[4].pos[0] - (draw.vertices[0].pos[0] + scale)).abs() < 1e-4);

    // Color code resets active style flags (vanilla FontRenderer behavior)
    assert!((measure_text(1.0, "§lA§cB") - (glyph_advance(b'A') + 1.0 + glyph_advance(b'B'))).abs() < 1e-4);

    // Italic skews top two vertices by +1.0 * scale and bottom two by -1.0 * scale
    // (exact vanilla FontRenderer.java:169-175).
    let mut italic_draw = UiDrawList::new();
    italic_draw.push_text(10.0, 20.0, scale, "§oX", [1.0, 1.0, 1.0, 1.0], false);
    assert_eq!(italic_draw.quad_count(), 1);
    assert!((italic_draw.vertices[0].pos[0] - (10.0 + scale)).abs() < 1e-4);
    assert!((italic_draw.vertices[1].pos[0] - (10.0 + GLYPH_CELL_PX * scale + scale)).abs() < 1e-4);
    assert!((italic_draw.vertices[2].pos[0] - (10.0 + GLYPH_CELL_PX * scale - scale)).abs() < 1e-4);
    assert!((italic_draw.vertices[3].pos[0] - (10.0 - scale)).abs() < 1e-4);

    // Underline + strikethrough routed cleanly via push_text_formatted_with_solid
    let mut font_list = UiDrawList::new();
    let mut solid_list = UiDrawList::new();
    let w = push_text_formatted_with_solid(
        &mut font_list,
        &mut solid_list,
        0.0,
        0.0,
        scale,
        "§n§mHi",
        [1.0, 1.0, 1.0, 1.0],
        true,
    );
    assert!((w - measure_text(scale, "§n§mHi")).abs() < 1e-4);
    // 2 glyphs * 2 (shadow + fg) = 4 quads in font_list
    assert_eq!(font_list.quad_count(), 4);
    // 2 chars * (underline shadow+fg + strike shadow+fg) = 8 solid quads in solid_list
    assert_eq!(solid_list.quad_count(), 8);
    assert!(solid_list.vertices.iter().all(|v| v.uv == SOLID_UV));

    // Obfuscated (§k) preserves exact advance width
    let mut obf_draw = UiDrawList::new();
    let obf_w = obf_draw.push_text(0.0, 0.0, 1.0, "§kHello!", [1.0, 1.0, 1.0, 1.0], false);
    assert!((obf_w - measure_text(1.0, "Hello!")).abs() < 1e-4);
    assert_eq!(obf_draw.quad_count(), 6);
}

#[test]
fn cyrillic_unicode_page04_uvs_and_routing() {
    // 'А' is U+0410 -> col = 0, row = 1
    assert_eq!(
        unicode_cyrillic_uv('А'),
        Some([0.0, 1.0 / 16.0, 1.0 / 16.0, 2.0 / 16.0])
    );
    assert_eq!(unicode_page04_uv('А'), unicode_cyrillic_uv('А'));
    // 'я' is U+044F -> col = 15, row = 4
    assert_eq!(
        unicode_cyrillic_uv('я'),
        Some([15.0 / 16.0, 4.0 / 16.0, 1.0, 5.0 / 16.0])
    );
    // Non-Cyrillic returns None
    assert_eq!(unicode_cyrillic_uv('A'), None);

    // Mixed ASCII + Cyrillic text routes glyphs to separate batches cleanly
    let mut ascii = UiDrawList::new();
    let mut uni04 = UiDrawList::new();
    let mut solid = UiDrawList::new();
    let w = push_unicode_text(
        &mut ascii,
        &mut uni04,
        Some(&mut solid),
        0.0,
        0.0,
        2.0,
        "§bHi §e§nПривет",
        [1.0, 1.0, 1.0, 1.0],
        false,
    );
    assert!((w - measure_unicode_text(2.0, "§bHi §e§nПривет")).abs() < 1e-4);
    // "Hi" -> 2 ASCII quads (space skipped)
    assert_eq!(ascii.quad_count(), 2);
    // "Привет" -> 6 Cyrillic quads in unicode_page_04
    assert_eq!(uni04.quad_count(), 6);
    // 6 underlined Cyrillic chars -> 6 solid underline quads
    assert_eq!(solid.quad_count(), 6);

    // ASCII-only fallback transliterates Russian instead of rendering "??????"
    let mut ascii_fallback = UiDrawList::new();
    let fb_w = ascii_fallback.push_text(0.0, 0.0, 1.0, "Привет", [1.0, 1.0, 1.0, 1.0], false);
    assert!((fb_w - measure_text(1.0, "Privet")).abs() < 1e-4);
    assert_eq!(ascii_fallback.quad_count(), 6);
}

#[test]
fn alpha_masked_glint_preserves_negative_alpha_sentinel_on_textured_quads_only() {
    let mut list = UiDrawList::new();
    let uv = [0.125, 0.25, 0.1875, 0.3125];
    list.push_glint_rect(10.0, 20.0, 16.0, 16.0, uv);
    assert_eq!(list.quad_count(), 1);
    for v in &list.vertices {
        assert_eq!(v.color, ITEM_GLINT_MASKED_COLOR);
        assert_eq!(v.color[3], -1.0);
    }
    assert_eq!(list.vertices[0].uv, [0.125, 0.25]);
    assert_eq!(list.vertices[2].uv, [0.1875, 0.3125]);

    // Direct push_textured_rect preserves negative alpha clamped to [-1.0, 1.0]
    list.push_textured_rect(0.0, 0.0, 16.0, 16.0, uv, [0.502, 0.251, 0.800, -5.0]);
    assert_eq!(list.vertices[4].color[3], -1.0);

    // Solid rects still clamp negative alpha to 0.0 so SOLID_UV never emits negative alpha
    list.push_rect(0.0, 0.0, 16.0, 16.0, [0.502, 0.251, 0.800, -1.0]);
    assert_eq!(list.vertices[8].color[3], 0.0);
}

struct FontStoreTestGuard;

impl FontStoreTestGuard {
    fn new() -> Self {
        clear_ascii_glyph_advances();
        clear_sga_glyph_advances();
        clear_unicode_glyph_sizes();
        set_force_unicode_font(false);
        Self
    }
}

impl Drop for FontStoreTestGuard {
    fn drop(&mut self) {
        clear_ascii_glyph_advances();
        clear_sga_glyph_advances();
        clear_unicode_glyph_sizes();
        set_force_unicode_font(false);
    }
}

#[test]
fn sga_runic_glyphs_emit_textured_ascii_sga_uvs_and_respect_live_advances() {
    let _guard = FontStoreTestGuard::new();
    let alphabet = "abcdefghijklmnopqrstuvwxyz";
    let mut lower_draw = UiDrawList::new();
    let mut upper_draw = UiDrawList::new();
    let color = [104.0 / 255.0, 94.0 / 255.0, 74.0 / 255.0, 1.0];

    let w_lower = lower_draw.push_sga_text(0.0, 0.0, 2.0, alphabet, color);
    let w_upper = upper_draw.push_sga_text(0.0, 0.0, 2.0, "ABCDEFGHIJKLMNOPQRSTUVWXYZ", color);
    assert!((w_lower - measure_sga_text(2.0, alphabet)).abs() < 1e-4);
    assert_eq!(w_lower, w_upper);
    assert_eq!(lower_draw.quad_count(), 26);
    assert_eq!(upper_draw.quad_count(), 26);
    assert!(
        lower_draw
            .vertices
            .iter()
            .all(|v| v.uv != SOLID_UV && (0.0..=1.0).contains(&v.uv[0]) && (0.0..=1.0).contains(&v.uv[1])),
        "SGA glyphs must emit real textured ascii_sga.png UVs, never procedural SOLID_UV rectangles"
    );

    // Exact vanilla widths for key SGA letters ('i' = 2, 'c' = 3, 'g' = 4, 'o' = 5, 'a' = 6, ' ' = 4)
    assert_eq!(sga_glyph_advance('i'), 2.0);
    assert_eq!(sga_glyph_advance('c'), 3.0);
    assert_eq!(sga_glyph_advance('g'), 4.0);
    assert_eq!(sga_glyph_advance('o'), 5.0);
    assert_eq!(sga_glyph_advance('a'), 6.0);
    assert_eq!(sga_glyph_advance(' '), 4.0);

    // Verify glyph quads stay strictly within [0, advance - 1.0) horizontally and [0, 7.99] vertically
    for (i, ch) in alphabet.chars().enumerate() {
        let mut single = UiDrawList::new();
        let adv = single.push_sga_text(0.0, 0.0, 1.0, &ch.to_string(), color);
        assert_eq!(adv, SGA_GLYPH_ADVANCES[i] as f32);
        assert_eq!(single.quad_count(), 1, "SGA glyph '{ch}' must emit exactly one textured quad");
        for v in &single.vertices {
            assert!(v.pos[0] >= 0.0 && v.pos[0] <= adv - 1.0, "glyph '{ch}' x={} exceeds {}", v.pos[0], adv - 1.0);
            assert!(v.pos[1] >= 0.0 && v.pos[1] <= 8.0, "glyph '{ch}' y={} exceeds 8.0", v.pos[1]);
        }
    }

    // Live custom resource pack `ascii_sga.png` advances override defaults cleanly.
    let mut custom_sga = [6.0_f32; 256];
    custom_sga[b'a' as usize] = 3.5;
    custom_sga[b'i' as usize] = 7.0;
    set_sga_glyph_advances(&custom_sga);
    assert!((sga_glyph_advance('a') - 3.5).abs() < 1e-4);
    assert!((sga_glyph_advance('A') - 3.5).abs() < 1e-4);
    assert!((sga_glyph_advance('i') - 7.0).abs() < 1e-4);
    assert_eq!(sga_glyph_advance(' '), 4.0);
    assert!((measure_sga_text(2.0, "ai") - (3.5 + 7.0) * 2.0).abs() < 1e-4);

    // Non-finite / zero scale safety
    assert_eq!(lower_draw.push_sga_text(f32::NAN, 0.0, 1.0, "elder", color), 0.0);
    assert_eq!(measure_sga_text(f32::NAN, "elder"), 0.0);
}

#[test]
fn obfuscate_ascii_byte_respects_live_custom_pack_advances() {
    let _guard = FontStoreTestGuard::new();

    // Simulate a 256x256 custom PvP pack font (e.g. Bombies 180k) where 'A', 'B', '!' share
    // a unique 4.5px width that differs completely from vanilla `ASCII_GLYPH_ADVANCES`.
    let mut custom_widths = [6.0_f32; 256];
    custom_widths[b'A' as usize] = 4.5;
    custom_widths[b'B' as usize] = 4.5;
    custom_widths[b'!' as usize] = 4.5;
    custom_widths[b'Q' as usize] = 7.5; // unique width -> must stay 'Q'
    set_ascii_glyph_advances(&custom_widths);

    for salt in 0..64u32 {
        let obf_a = obfuscate_ascii_byte(b'A', salt);
        assert!(
            matches!(obf_a, b'A' | b'B' | b'!'),
            "obfuscated 'A' ({obf_a}) must match live 4.5px width, got {}",
            glyph_advance(obf_a)
        );
        assert!((glyph_advance(obf_a) - 4.5).abs() < 1e-4);

        // Unique custom width picks only itself (zero jitter!)
        assert_eq!(obfuscate_ascii_byte(b'Q', salt), b'Q');
    }
    assert_eq!(obfuscate_ascii_byte(b' ', 123), b' ');
}

#[test]
fn measure_unicode_text_matches_push_unicode_text_with_glyph_sizes_bin() {
    let _guard = FontStoreTestGuard::new();

    // Install custom `glyph_sizes.bin` entries for Cyrillic "Привет" with widths that
    // intentionally disagree with hardcoded `unicode_cyrillic_advance`.
    let mut sizes = [0u8; 65_536];
    // start=1, end=10 -> span=10 -> advance = floor(10*0.5 + 1.0) = 6.0 (vs hardcoded 6)
    sizes['П' as usize] = (1 << 4) | 10;
    // start=2, end=7  -> span=6  -> advance = floor(6*0.5 + 1.0)  = 4.0 (vs hardcoded 6!)
    sizes['р' as usize] = (2 << 4) | 7;
    // start=3, end=4  -> span=2  -> advance = floor(2*0.5 + 1.0)  = 2.0 (vs hardcoded 6!)
    sizes['и' as usize] = (3 << 4) | 4;
    // start=0, end=13 -> span=14 -> advance = floor(14*0.5 + 1.0) = 8.0 (vs hardcoded 6!)
    sizes['в' as usize] = 13;
    // start=1, end=6  -> span=6  -> advance = 4.0 (vs hardcoded 5!)
    sizes['е' as usize] = (1 << 4) | 6;
    // start=2, end=5  -> span=4  -> advance = 3.0 (vs hardcoded 5!)
    sizes['т' as usize] = (2 << 4) | 5;
    set_glyph_sizes(&sizes);

    let text = "§eHi §lПривет";
    let scale = 3.0;
    let measured = measure_unicode_text(scale, text);

    let mut ascii = UiDrawList::new();
    let mut uni04 = UiDrawList::new();
    let mut solid = UiDrawList::new();
    let pushed_w = push_unicode_text(
        &mut ascii,
        &mut uni04,
        Some(&mut solid),
        10.0,
        20.0,
        scale,
        text,
        [1.0, 1.0, 1.0, 1.0],
        true,
    );
    assert!(
        (measured - pushed_w).abs() < 1e-4,
        "measure_unicode_text ({measured}) must match push_unicode_text ({pushed_w}) 1:1 with glyph_sizes.bin"
    );

    let mut ascii2 = UiDrawList::new();
    let mut pages = BTreeMap::new();
    let mut solid2 = UiDrawList::new();
    let paged_w = push_unicode_text_paged(
        &mut ascii2,
        &mut pages,
        Some(&mut solid2),
        10.0,
        20.0,
        scale,
        text,
        [1.0, 1.0, 1.0, 1.0],
        true,
    );
    assert!(
        (measured - paged_w).abs() < 1e-4,
        "measure_unicode_text ({measured}) must match push_unicode_text_paged ({paged_w}) 1:1"
    );
    // Expected unscaled width: 'H'(6) + 'i'(2) + ' '(4) + bold('П'(7)+'р'(5)+'и'(3)+'в'(9)+'е'(5)+'т'(4)) = 12 + 33 = 45px
    assert!((measured - 45.0 * scale).abs() < 1e-4);
}

#[test]
fn unicode_bmp_metrics_and_force_unicode_font_match_font_renderer_189() {
    let _guard = FontStoreTestGuard::new();

    let mut sizes = [0u8; 65_536];
    // ASCII 'A' (U+0041, page 0x00, col 1, row 4): start=2, end=11 -> span=10 -> advance=6.0
    sizes['A' as usize] = (2 << 4) | 11;
    // Greek 'Ω' (U+03A9, page 0x03, col 9, row 10): start=1, end=12 -> span=12 -> advance=7.0
    sizes['Ω' as usize] = (1 << 4) | 12;
    // Japanese '日' (U+65E5, page 0x65, col 5, row 14): start=0, end=15 -> span=16 -> advance=9.0
    sizes['日' as usize] = 0x0F;
    // Undefined glyph (byte == 0) -> zero width / zero advance (`FontRenderer.java:193-195`)
    sizes[0x0500] = 0;
    set_glyph_sizes(&sizes);

    // Exact `FontRenderer.java:196-216` math check for '日' (U+65E5)
    let (page, u0, v0, u1, v1, adv) = unicode_glyph_page_uv_advance('日').unwrap();
    assert_eq!(page, 0x65);
    assert!((u0 - (5.0 * 16.0) / 256.0).abs() < 1e-6);
    assert!((v0 - (14.0 * 16.0) / 256.0).abs() < 1e-6);
    assert!((u1 - (5.0 * 16.0 + 15.98) / 256.0).abs() < 1e-6);
    assert!((v1 - (14.0 * 16.0 + 15.98) / 256.0).abs() < 1e-6);
    assert_eq!(adv, 9.0);

    // Exact `FontRenderer.java:193-195`: glyphWidth == 0 returns 0 advance
    let zero_m = unicode_bmp_metrics(char::from_u32(0x0500).unwrap()).unwrap();
    assert_eq!(zero_m.page, 0x05);
    assert_eq!(zero_m.advance_px, 0.0);
    assert_eq!(zero_m.draw_width_px, 0.0);

    // With force_unicode_font = false: 'A' -> FontAscii, 'Ω' -> FontAscii (CP437 0xEA!), '日' -> page 0x65
    let mut ascii = UiDrawList::new();
    let mut pages = BTreeMap::new();
    let w_default = push_unicode_text_paged(
        &mut ascii,
        &mut pages,
        None,
        0.0,
        0.0,
        1.0,
        "AΩ日",
        [1.0, 1.0, 1.0, 1.0],
        false,
    );
    assert_eq!(ascii.quad_count(), 2, "'A' and CP437 'Ω' go to ascii.png when forceUnicodeFont=false");
    assert_eq!(pages.len(), 1);
    assert_eq!(pages.get(&0x65).map(UiDrawList::quad_count), Some(1));
    assert!((w_default - measure_unicode_text(1.0, "AΩ日")).abs() < 1e-4);

    // With force_unicode_font = true: ALL non-space BMP chars route to their Unicode pages (`FontRenderer.java:156`)
    set_force_unicode_font(true);
    assert!(force_unicode_font());
    let mut ascii_u = UiDrawList::new();
    let mut pages_u = BTreeMap::new();
    let w_forced = push_unicode_text_paged(
        &mut ascii_u,
        &mut pages_u,
        None,
        0.0,
        0.0,
        2.0,
        "A Ω日",
        [1.0, 1.0, 1.0, 1.0],
        true,
    );
    assert_eq!(ascii_u.quad_count(), 0, "forceUnicodeFont=true must route zero glyphs to ascii.png");
    assert_eq!(pages_u.get(&0x00).map(UiDrawList::quad_count), Some(2)); // shadow + fg
    assert_eq!(pages_u.get(&0x03).map(UiDrawList::quad_count), Some(2)); // shadow + fg
    assert_eq!(pages_u.get(&0x65).map(UiDrawList::quad_count), Some(2)); // shadow + fg
    // Expected unscaled width: 'A'(6) + ' '(4) + 'Ω'(7) + '日'(9) = 26px * scale 2.0 = 52.0px
    assert!((w_forced - 52.0).abs() < 1e-4);
    assert!((w_forced - measure_unicode_text(2.0, "A Ω日")).abs() < 1e-4);
    // Verify 0.5*scale shadow offset (`FontRenderer.java:322-327`): shadow at (1.0, 1.0), fg at (0.0, 0.0)
    let page00 = pages_u.get(&0x00).unwrap();
    assert!((page00.vertices[0].pos[0] - 1.0).abs() < 1e-4);
    assert!((page00.vertices[0].pos[1] - 1.0).abs() < 1e-4);
    assert!((page00.vertices[4].pos[0] - 0.0).abs() < 1e-4);
    assert!((page00.vertices[4].pos[1] - 0.0).abs() < 1e-4);
}

#[test]
fn pass21_font_renderer_unknown_code_and_strikethrough_y_1to1() {
    // 1. Unknown `§` code (`FontRenderer.java:264-281`): resets bold/italic/underline/strike/obf & sets White!
    let mut font = UiDrawList::new();
    let mut solid = UiDrawList::new();
    let scale = 2.0;
    let _ = push_text_formatted_with_solid(
        &mut font,
        &mut solid,
        10.0,
        20.0,
        scale,
        "§c§l§mA§zB",
        [0.2, 0.4, 0.6, 1.0],
        false,
    );
    // 'A' draws 2 bold quads (indices 0..8) in red, 'B' draws 1 non-bold quad (indices 8..12) in white!
    assert_eq!(font.quad_count(), 3, "unknown §z must reset bold so 'B' draws 1 quad");
    assert!(
        (font.vertices[8].color[0] - 1.0).abs() < 1e-5
            && (font.vertices[8].color[1] - 1.0).abs() < 1e-5
            && (font.vertices[8].color[2] - 1.0).abs() < 1e-5,
        "unknown §z must switch color to White (colorCode[15])"
    );
    // 2. Strikethrough bar only drawn for 'A' (reset by §z) at exact `y + 3.0 * scale` (`FontRenderer.java:357-360`)!
    assert_eq!(solid.quad_count(), 1, "unknown §z must clear strikethrough");
    assert!(
        (solid.vertices[0].pos[1] - (20.0 + 3.0 * scale)).abs() < 1e-5,
        "strikethrough top must be y + 3*scale, got {}",
        solid.vertices[0].pos[1]
    );
    assert!(
        (solid.vertices[2].pos[1] - (20.0 + 4.0 * scale)).abs() < 1e-5,
        "strikethrough bottom must be y + 4*scale, got {}",
        solid.vertices[2].pos[1]
    );
}

#[test]
fn hypixel_non_bmp_emoji_scoreboard_keys_render_invisible_zero_width() {
    let _guard = FontStoreTestGuard::new();

    // Exact Hypixel 1.8.9 scoreboard trick: non-BMP emojis (> U+FFFF) inserted between
    // team prefix & suffix as unique invisible entry keys (`www.hypixel.ne` + 👾 + `t`).
    let cases = [
        ("§ewww.hypixel.ne\u{1F47E}t", "§ewww.hypixel.net"),
        ("§712/10/26  §8L5\u{1F382}H", "§712/10/26  §8L5H"),
        ("§fTotal Wins: §a0\u{1F4B0}", "§fTotal Wins: §a0"),
        ("§fCoins: §6335\u{1F389}\u{FE0F}", "§fCoins: §6335"),
        ("§l\u{1F3C6}\u{200B}", "§l"),
        ("§nA\u{1F4A3}B", "§nAB"),
    ];

    let qmark_uv = glyph_uv(b'?');
    for (with_emoji, expected_clean) in cases {
        let w_emoji = measure_unicode_text(2.0, with_emoji);
        let w_clean = measure_unicode_text(2.0, expected_clean);
        assert!(
            (w_emoji - w_clean).abs() < 1e-4,
            "measure_unicode_text mismatch for {with_emoji:?}: got {w_emoji}, expected {w_clean}"
        );

        let mut ascii_e = UiDrawList::new();
        let mut pages_e = BTreeMap::new();
        let mut solid_e = UiDrawList::new();
        let pushed_e = push_unicode_text_paged(
            &mut ascii_e,
            &mut pages_e,
            Some(&mut solid_e),
            0.0,
            0.0,
            2.0,
            with_emoji,
            [1.0; 4],
            true,
        );

        let mut ascii_c = UiDrawList::new();
        let mut pages_c = BTreeMap::new();
        let mut solid_c = UiDrawList::new();
        let pushed_c = push_unicode_text_paged(
            &mut ascii_c,
            &mut pages_c,
            Some(&mut solid_c),
            0.0,
            0.0,
            2.0,
            expected_clean,
            [1.0; 4],
            true,
        );

        assert!((pushed_e - pushed_c).abs() < 1e-4);
        assert_eq!(
            ascii_e.quad_count(),
            ascii_c.quad_count(),
            "non-BMP emoji in {with_emoji:?} must not emit any '?' glyph quads"
        );
        assert_eq!(solid_e.quad_count(), solid_c.quad_count());
        for q in 0..ascii_e.quad_count() {
            let v0 = ascii_e.vertices[q * 4].uv;
            let v2 = ascii_e.vertices[q * 4 + 2].uv;
            assert_ne!(
                [v0[0], v0[1], v2[0], v2[1]],
                qmark_uv,
                "must never emit '?' UV for non-BMP scalar in {with_emoji:?}"
            );
        }

        // ASCII-only fallback (`measure_text` + `push_text`) and `push_unicode_text` also skip non-BMP cleanly.
        assert!((measure_text(1.0, with_emoji) - measure_text(1.0, expected_clean)).abs() < 1e-4);
        let mut asc_only = UiDrawList::new();
        let mut asc_clean = UiDrawList::new();
        let _ = asc_only.push_text(0.0, 0.0, 1.0, with_emoji, [1.0; 4], false);
        let _ = asc_clean.push_text(0.0, 0.0, 1.0, expected_clean, [1.0; 4], false);
        assert_eq!(asc_only.quad_count(), asc_clean.quad_count());

        let mut u_asc = UiDrawList::new();
        let mut u_04 = UiDrawList::new();
        let mut uc_asc = UiDrawList::new();
        let mut uc_04 = UiDrawList::new();
        let _ = push_unicode_text(&mut u_asc, &mut u_04, None, 0.0, 0.0, 1.0, with_emoji, [1.0; 4], false);
        let _ = push_unicode_text(&mut uc_asc, &mut uc_04, None, 0.0, 0.0, 1.0, expected_clean, [1.0; 4], false);
        assert_eq!(u_asc.quad_count(), uc_asc.quad_count());
    }
}
