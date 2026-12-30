//! A settled library reuses the whole frame. While a pointer or preview
//! moves, keep hit testing and animation live and share unchanged runs.
use super::*;
use crate::overlay_state::OverlayPrefs;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

#[derive(Clone, Debug)]
pub(super) struct CatalogCache {
    version: u64,
    batches: Arc<ScreenDrawBatches>,
    before_blur: Option<(scroll_edges::BlurPass, ScreenDrawBatches)>,
    changed: f64,
    state: u64,
    category: ModCategory,
    keyboard: Option<ModId>,
    scroll: f32,
    resolution: [u32; 2],
    pointer: [f32; 2],
    query: String,
    username: String,
    host: String,
    profile: String,
    skin: Option<u64>,
    avatar_ready: bool,
    prefs: OverlayPrefs,
    enabled: [bool; ModId::ALL.len()],
    font: bool,
}

pub fn build_retained_catalog(
    rt: &mut OverlayRuntime,
    ui: &mut OverlayUiState,
    tel: &OverlayTelemetry,
    res: ScaledResolution,
    pointer: [f32; 2],
    font: Option<&ModernFontAtlas>,
) -> Option<(u64, Arc<ScreenDrawBatches>)> {
    if rt.bind_conflict.is_some() || !catalog::active(rt)
        || rt.menu_focus.is_some()
        || rt.search_focused
        || rt.studio.palette.is_some()
        || rt.studio.shortcuts.is_some()
        || rt.toast.is_some()
        || rt.dragging_glass
        || rt.color_picker.is_some()
        || rt.capturing_keybind.is_some()
    {
        ui.catalog_cache = None;
        ui.catalog_cards.clear();
        ui.catalog_fades.clear();
        return None;
    }
    let now = tel.elapsed_secs;
    let resolution = [res.display_width, res.display_height];
    let profile = rt.store.profile();
    let enabled = ModId::ALL.map(|id| profile.get(id).enabled);
    let reusable = ui.catalog_cache.as_ref().is_some_and(|old| {
        old.state == rt.state_version
            && old.resolution == resolution
            && old.scroll == rt.scroll_y
            && old.category == rt.category
            && old.keyboard == rt.keyboard_mod
            && old.query == rt.search_query
            && old.username == tel.username
            && old.host == tel.server_host
            && old.profile == rt.store.active_profile
            && old.skin == tel.profile_skin
            && old.avatar_ready==tel.avatar.available
            && old.prefs == rt.store.prefs
            && old.enabled == enabled
            && old.font == font.is_some()
    });
    let same = ui
        .catalog_cache
        .as_ref()
        .filter(|old| reusable && old.pointer == pointer && now >= old.changed && !ui.live_preview && !ui.motion.grid.moving && !ui.pages.active);
    let changed = same.map_or(now, |old| old.changed);
    // Allow hover, card and page transitions to settle. Advance the clock on
    // hits so the next pointer movement still animates from the last position.
    if let Some(old) = same
        && (now - changed >= 1.0 || rt.store.prefs.reduce_motion)
        && ui.playback_refresh.is_none_or(|next| now < next)
        && rt.scroll_y == ui.motion.grid_scroll
    {
        rt.prune_clicks(now);
        ui.motion.advance(rt, tel);
        return Some((old.version, Arc::clone(&old.batches)));
    }
    let mut reuse = ui.catalog_cache.take().filter(|_| reusable);
    ui.defer_catalog_blur = rt.defaults_preview.is_none();
    if !reusable || !ui.defer_catalog_blur {
        ui.catalog_cards.clear();
        ui.catalog_fades.clear();
    }
    let mut built = build_overlay_full_batches(
        rt, ui, tel, res, pointer[0], pointer[1], font,
    );
    ui.defer_catalog_blur = false;
    let blur = ui.catalog_blur.take();
    let same_frame;
    let before_blur = if let Some(pass) = blur {
        let previous = reuse.as_ref().and_then(|old| {
            old.before_blur.as_ref().map(|(prior, raw)| (*prior, raw, &*old.batches))
        });
        let (raw, unchanged) = pass.expand_reusing(&mut built.batches, previous);
        same_frame = unchanged;
        Some((pass, raw))
    } else {
        same_frame = reuse.as_ref().is_some_and(|old| {
            old.before_blur.is_none()
                && old.batches.batches.len() == built.batches.len()
                && old.batches.batches.iter().zip(&built.batches)
                    .all(|((ta, a), (tb, b))| ta == tb && a.same_geometry(b))
        });
        None
    };
    if same_frame && let Some(old) = &mut reuse {
        old.pointer = pointer;
        old.changed = changed;
        old.before_blur = before_blur;
        let hit = (old.version, Arc::clone(&old.batches));
        ui.catalog_cache = reuse;
        return Some(hit);
    }
    let batches = Arc::new(built);
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let version = (0xEA_u64 << 56) | NEXT.fetch_add(1, Ordering::Relaxed);
    let mut entry = reuse.unwrap_or_else(|| {
        Box::new(CatalogCache {
            version,
            batches: Arc::clone(&batches),
            before_blur: None,
            changed,
            state: rt.state_version,
            category: rt.category,
            keyboard: rt.keyboard_mod,
            scroll: rt.scroll_y,
            resolution,
            pointer,
            query: rt.search_query.clone(),
            username: tel.username.clone(),
            host: tel.server_host.clone(),
            profile: rt.store.active_profile.clone(),
            skin: tel.profile_skin,
            avatar_ready: tel.avatar.available,
            prefs: rt.store.prefs.clone(),
            enabled,
            font: font.is_some(),
        })
    });
    entry.pointer = pointer;
    entry.changed = changed;
    entry.version = version;
    entry.batches = Arc::clone(&batches);
    entry.before_blur = before_blur;
    ui.catalog_cache = Some(entry);
    Some((version, batches))
}

#[test]
fn playback_refreshes_a_settled_gallery_and_respects_reduced_motion() {
    let mut rt = OverlayRuntime::default();
    rt.open_menu();
    rt.store.profile_mut().get_mut(ModId::NowPlaying).enabled = true;
    rt.media.track = Some(media::Track { playing: true, toggle: true, ..Default::default() });
    let mut ui = OverlayUiState::default();
    let font = ModernFontAtlas::try_load_bundled().unwrap();
    let res = ScaledResolution::new(1920,1080,2,false);
    let frame = |rt: &mut OverlayRuntime, ui: &mut OverlayUiState, elapsed_secs| {
        let tel = OverlayTelemetry { elapsed_secs, ..Default::default() };
        build_retained_catalog(rt,ui,&tel,res,[0.,0.],Some(&font)).unwrap().0
    };
    for i in 0..90 { frame(&mut rt,&mut ui,i as f64/60.); }
    let first = frame(&mut rt,&mut ui,2.);
    assert!(ui.playback_refresh.is_some());
    assert_eq!(first,frame(&mut rt,&mut ui,2.01));
    assert_ne!(first,frame(&mut rt,&mut ui,2.1));
    rt.store.prefs.reduce_motion = true;
    frame(&mut rt,&mut ui,2.2);
    assert!(ui.playback_refresh.is_none());
}

#[test]
fn deferred_catalog_matches_live_scroll_fades_and_outgoing_pages() {
    let mut cached = OverlayRuntime::default();
    cached.open_menu();
    let mut live = cached.clone();
    let mut a = OverlayUiState::default();
    let mut b = OverlayUiState::default();
    let font = ModernFontAtlas::try_load_bundled().unwrap();
    let mut deferred = 0;
    for i in 0..96 {
        let res = if i < 75 { ScaledResolution::new(1920,1080,2,false) }
            else { ScaledResolution::new(853,480,1,false) };
        let tel = OverlayTelemetry { elapsed_secs: i as f64 / 60., ..Default::default() };
        let p = if i < 36 { [0.,0.] } else { [361. + (i*37%600) as f32, 301.] };
        for r in [&mut cached, &mut live] {
            if i == 42 { r.scroll_y = 140.; }
            if i == 56 { r.page = OverlayPage::Preferences; }
            if i == 67 { r.page = OverlayPage::Mods; }
        }
        let expected = build_overlay_full_batches(&mut live, &mut a, &tel, res, p[0], p[1], Some(&font));
        let actual = if let Some((_, out)) = build_retained_catalog(&mut cached,&mut b,&tel,res,p,Some(&font)) {
            deferred += usize::from(b.catalog_cache.as_ref().unwrap().before_blur.is_some());
            out
        } else {
            Arc::new(build_overlay_full_batches(&mut cached, &mut b, &tel, res, p[0], p[1], Some(&font)))
        };
        assert_eq!(format!("{:?}", a.hits), format!("{:?}", b.hits), "hit regions at {i}");
        let ordered = |f: &ScreenDrawBatches| {
            f.batches.iter().flat_map(|(t,b)| b.indices.iter().map(move |&j| (*t,b.vertices[j as usize])))
                .collect::<Vec<_>>()
        };
        assert!(ordered(&expected) == ordered(&actual), "draws diverged at frame {i}");
    }
    assert!(deferred > 10);
}

#[test]
fn retained_cards_match_live_buttons_keyboard_and_palette_changes() {
    fn stream(frame: &ScreenDrawBatches) -> impl Iterator<Item = (crate::ScreenTexture, crate::UiVertex)> + '_ {
        frame.batches.iter().flat_map(|(texture, list)| {
            list.indices.iter().map(move |&i| (*texture, list.vertices[i as usize]))
        })
    }

    let mut cached = OverlayRuntime::default();
    cached.open_menu();
    let mut live = cached.clone();
    let mut a = OverlayUiState::default();
    let mut b = OverlayUiState::default();
    let res = ScaledResolution::new(1920, 1080, 2, false);
    let font = ModernFontAtlas::try_load_bundled().unwrap();
    let mut target = None;
    let mut held = None;
    let mut reused = false;
    for frame in 0..132 {
        let tel = OverlayTelemetry { elapsed_secs: frame as f64 / 60., ..Default::default() };
        let mut p = [frame as f32, 0.];
        if frame == 34 {
            target = b.hits.iter().find_map(|hit| match hit.action {
                HitAction::OpenModSettings(id) if !id.meta().is_hud => Some((id, hit.clone())),
                _ => None,
            });
            assert!(target.is_some());
            assert!(b.catalog_cards.iter().any(Option::is_some));
        }
        if let Some((id, rect)) = &target {
            if (35..48).contains(&frame) {
                p = [rect.x + rect.w * 0.5, rect.y + rect.h * 0.4];
            }
            if (48..54).contains(&frame) {
                p = [rect.x + rect.w * 0.5, rect.y + rect.h - 12.];
            }
            for rt in [&mut live, &mut cached] {
                match frame {
                    49 => {
                        let cfg = rt.store.profile_mut().get_mut(*id);
                        cfg.enabled = !cfg.enabled;
                        rt.studio.press = Some((tel.elapsed_secs, HitAction::ToggleMod(*id), Some(p)));
                    }
                    62 => { rt.store.prefs.favorites.insert(*id); }
                    66 => rt.keyboard_mod = Some(*id),
                    76 => rt.keyboard_mod = None,
                    84 => rt.store.prefs.menu_background = [83, 91, 24],
                    91 => rt.store.prefs.menu_density = -1,
                    97 => rt.store.prefs.overlay_pixel_text = true,
                    104 => rt.store.prefs.overlay_pixel_text = false,
                    112 => rt.store.prefs.reduce_motion = true,
                    116 => rt.store.prefs.reduce_motion = false,
                    121 => rt.scroll_y = 140.,
                    _ => {}
                }
            }
        }
        let expected = build_overlay_full_batches(&mut live, &mut a, &tel, res, p[0], p[1], Some(&font));
        let (_, actual) = build_retained_catalog(&mut cached, &mut b, &tel, res, p, Some(&font)).unwrap();
        assert_eq!(format!("{:?}", a.hits), format!("{:?}", b.hits), "hit targets at {frame}");
        assert_eq!(a.max_scroll_y, b.max_scroll_y);
        assert!(stream(&expected).eq(stream(&actual)), "draws diverged at {frame}");
        if frame == 34 {
            held = Some((actual.clone(), expected));
        }
        if frame == 42 {
            let previous = &held.as_ref().unwrap().0;
            reused = actual.batches.iter().any(|(_, batch)| {
                batch.frozen().is_some() && previous.batches.iter().any(|(_, prior)| prior.frozen() == batch.frozen())
            });
        }
    }
    assert!(reused);
    let (actual, expected) = held.unwrap();
    assert!(stream(&actual).eq(stream(&expected)), "mutated an earlier frame");
}
