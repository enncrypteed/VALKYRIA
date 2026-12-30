//! CPU only. Run `cargo test -p valkyria-ui --profile fast --test hud_perf -- --ignored --nocapture`.
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
    time::Instant,
};

use valkyria_ui::{
    ScaledResolution, ScreenDrawBatches, SlotItem,
    modern_font::ModernFontAtlas,
    overlay_state::{
        ArmorPieceTelemetry, ModId, OverlayRuntime, OverlayTelemetry, PotionTelemetry,
    },
    overlay_ui::{OverlayUiState, build_overlay_full_batches, build_overlay_hud_batches},
};

fn telemetry() -> OverlayTelemetry {
    OverlayTelemetry {
        server_host: "example.org:25565".into(),
        pos_x: -1185.25,
        pos_y: 74.,
        pos_z: 303.1,
        yaw_deg: 130.,
        ping_ms: 39,
        local_hour: 15,
        local_min: 7,
        key_w: true,
        sprinting_vanilla: true,
        combo_count: 7,
        last_reach_blocks: 2.85,
        armor: ["Boots", "Legs", "Chest", "Helm"].map(|short_name| {
            Some(ArmorPieceTelemetry {
                short_name,
                durability_frac: 0.75,
                remaining: 150,
                max_durability: 200,
            })
        }),
        armor_icons: [313, 312, 311, 310].map(|item_id| {
            Some(SlotItem {
                item_id,
                count: 1,
                uv: Some([0., 0., 0.125, 0.125]),
                ..Default::default()
            })
        }),
        potions: [(1, "Speed"), (5, "Strength"), (10, "Regeneration")]
            .map(|(id, name)| PotionTelemetry {
                id,
                name: name.into(),
                amplifier: 1,
                duration_ticks: 832,
                color_rgb: [121, 102, 213],
            })
            .into(),
        ..Default::default()
    }
}

// Exercise HUD rebuilds when the live controller's cache key changes.
// Keep atlas setup, validation and geometry fingerprints outside the timed loop.
#[test]
#[ignore = "CPU microbenchmark"]
fn hud_rebuild() {
    let res = ScaledResolution::new(1920, 1080, 2, false);
    let font = ModernFontAtlas::try_load_bundled().unwrap();
    for (name, dense, modern, equipped) in [
        ("default", false, false, false),
        ("combat", false, false, true),
        ("dense", true, false, true),
        ("dense-modern", true, true, true),
    ] {
        let mut rt = OverlayRuntime::default();
        if dense {
            for id in ModId::ALL.into_iter().filter(|id| id.meta().is_hud) {
                let cfg = rt.store.profile_mut().get_mut(id);
                cfg.enabled = true;
                cfg.style.modern_font = modern;
            }
        }
        let mut tel = telemetry();
        if equipped {
            tel.resource_counts.fill(32);
        } else {
            tel.armor = Default::default();
            tel.armor_icons = Default::default();
            tel.potions.clear();
        }
        let mut frame = 0;
        let mut render = || -> ScreenDrawBatches {
            frame += 1;
            tel.elapsed_secs = frame as f64 / 240.;
            tel.key_lmb = frame % 24 < 12;
            tel.fps = (210 + frame % 65) as f32;
            tel.pos_x += 0.02;
            if frame % 24 == 0 {
                rt.record_click(false, tel.elapsed_secs);
            }
            rt.update_key_motion(&tel);
            build_overlay_hud_batches(&mut rt, black_box(&tel), res, Some(&font))
        };
        let mut hash = DefaultHasher::new();
        let mut quads = 0;
        for _ in 0..256 {
            let batches = render();
            quads = batches.total_quad_count();
            assert!(quads > 0);
            for (texture, list) in batches.batches {
                texture.hash(&mut hash);
                list.vertex_bytes().hash(&mut hash);
                list.index_bytes().hash(&mut hash);
            }
        }
        report(name, 2_000, quads, hash.finish(), render);
    }
}

#[test]
#[ignore = "CPU microbenchmark"]
fn menu_rebuild() {
    let res = ScaledResolution::new(1920, 1080, 2, false);
    let font = ModernFontAtlas::try_load_bundled().unwrap();
    for name in ["opening", "cursor", "gallery"] {
        let mut rt = OverlayRuntime::default();
        rt.open_menu();
        let mut ui = OverlayUiState::default();
        let mut tel = telemetry();
        let mut frame = 0;
        let mut render = |check: Option<&mut DefaultHasher>| {
            tel.elapsed_secs = 1. + frame as f64 / 240.;
            // Restart the 170ms fade every 40 frames in the opening case.
            if name == "opening" && frame % 40 == 0 {
                rt.opened_at = Some(tel.elapsed_secs);
            }
            let x = 440. + (frame * 13 % 1150) as f32;
            let y = 250. + (frame * 7 % 550) as f32;
            frame += 1;
            let batches =
                build_overlay_full_batches(&mut rt, &mut ui, &tel, res, x, y, Some(&font));
            if let Some(hash) = check {
                format!("{:?}", ui.hits).hash(hash);
                for (texture, list) in &batches.batches {
                    texture.hash(hash);
                    list.vertex_bytes().hash(hash);
                    list.index_bytes().hash(hash);
                }
            }
            batches
        };
        let mut hash = DefaultHasher::new();
        let mut quads = 0;
        for _ in 0..120 {
            quads = render(Some(&mut hash)).total_quad_count();
            assert!(quads > 0);
        }
        report(name, 400, quads, hash.finish(), || render(None));
    }
}

fn report(
    name: &str,
    frames: usize,
    quads: usize,
    fingerprint: u64,
    mut render: impl FnMut() -> ScreenDrawBatches,
) {
    let mut times = [0; 9];
    for ns in &mut times {
        let start = Instant::now();
        for _ in 0..frames {
            black_box(render());
        }
        *ns = start.elapsed().as_nanos() / frames as u128;
    }
    times.sort_unstable();
    println!(
        "{name}: median={} ns/rebuild quads={quads} hash={:016x} ns={times:?}",
        times[times.len() / 2],
        fingerprint
    );
}
