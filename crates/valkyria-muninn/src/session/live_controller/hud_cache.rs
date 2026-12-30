//! HUD cache invalidation and telemetry helpers.
use super::ModId;
use valkyria_nbt::ItemStack;
use valkyria_ui::ScaledResolution;
use valkyria_ui::overlay_state::{OverlayRuntime, OverlayTelemetry};

/// Returns current local wall-clock `(hour, minute, second)` for the `Clock` HUD widget.
pub(crate) fn local_wall_clock_hms() -> (u8, u8, u8) {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTimeWin {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        unsafe extern "system" {
            fn GetLocalTime(st: *mut SystemTimeWin);
        }
        let mut st = SystemTimeWin {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        // SAFETY: `st` is a valid stack-allocated `SYSTEMTIME` struct.
        unsafe { GetLocalTime(&mut st) };
        (
            (st.hour % 24) as u8,
            (st.minute % 60) as u8,
            (st.second % 60) as u8,
        )
    }
    #[cfg(not(windows))]
    {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        (
            ((secs / 3600) % 24) as u8,
            ((secs / 60) % 60) as u8,
            (secs % 60) as u8,
        )
    }
}

pub(crate) fn potion_overlay_meta(id: u8) -> (&'static str, [u8; 3]) {
    match id {
        1 => ("Speed", [0x7c, 0xaf, 0xc6]),
        2 => ("Slowness", [0x5a, 0x6c, 0x81]),
        3 => ("Haste", [0xd9, 0xc0, 0x43]),
        4 => ("Mining Fatigue", [0x4a, 0x42, 0x17]),
        5 => ("Strength", [0x93, 0x24, 0x23]),
        6 => ("Instant Health", [0xf8, 0x24, 0x23]),
        7 => ("Instant Damage", [0x43, 0x0a, 0x09]),
        8 => ("Jump Boost", [0x22, 0xff, 0x4c]),
        9 => ("Nausea", [0x55, 0x1d, 0x4a]),
        10 => ("Regeneration", [0xcd, 0x5c, 0xab]),
        11 => ("Resistance", [0x99, 0x45, 0x3a]),
        12 => ("Fire Resistance", [0xe4, 0x9a, 0x3a]),
        13 => ("Water Breathing", [0x2e, 0x52, 0x99]),
        14 => ("Invisibility", [0x7f, 0x83, 0x92]),
        15 => ("Blindness", [0x1f, 0x1f, 0x23]),
        16 => ("Night Vision", [0x1f, 0x1f, 0xa1]),
        17 => ("Hunger", [0x58, 0x76, 0x53]),
        18 => ("Weakness", [0x48, 0x4d, 0x48]),
        19 => ("Poison", [0x4e, 0x93, 0x31]),
        20 => ("Wither", [0x35, 0x2a, 0x27]),
        21 => ("Health Boost", [0xf8, 0x7d, 0x23]),
        22 => ("Absorption", [0x25, 0x52, 0xa5]),
        23 => ("Saturation", [0xf8, 0x24, 0x23]),
        _ => ("Effect", [0x9b, 0xa5, 0xbb]),
    }
}

pub(crate) fn compute_overlay_hud_cache_key(
    runtime: &OverlayRuntime,
    tel: &OverlayTelemetry,
    resolution: ScaledResolution,
    l_cps: usize,
    r_cps: usize,
) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |v: u64| {
        h ^= v;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    mix(runtime.state_version);
    if let Some(bounds)=tel.sidebar_rect {
        for v in bounds {mix(u64::from(v.to_bits()));}
    }
    mix(u64::from(resolution.display_width));
    mix(u64::from(resolution.display_height));
    mix(u64::from(resolution.scale_factor));
    mix(u64::from(tel.f3_debug_crosshair_active));
    mix(tel.readings.chat_open as u64 | (tel.readings.debug_open as u64)<<1 | (tel.readings.singleplayer as u64)<<2);
    mix(u64::from(runtime.toast.is_some()));

    let p = runtime.store.profile();
    let media=p.get(ModId::NowPlaying);
    if media.enabled && media.val(valkyria_ui::details::Field::MediaVisibility)==1 {
        mix(runtime.media.revision);
        mix(runtime.media.in_menu as u64);
        if media.val(valkyria_ui::details::Field::MediaProgress)!=0 && runtime.media.visible(media)
            && let Some(track)=&runtime.media.track && track.duration>0. {
            mix((track.position/track.duration*320.)as u64);
        }
    }
    // World-only tint animation does not invalidate the HUD mesh.
    // Keep registry changes automatic without reading each mod's metadata
    // in the gameplay loop, including frames that reuse the entire HUD.
    const HUD_IDS: ([ModId; ModId::ALL.len()], usize) = {
        let mut ids = ModId::ALL;
        let (mut n, mut i) = (0, 0);
        while i < ModId::ALL.len() {
            let id = ModId::ALL[i];
            if matches!(id, ModId::Crosshair) || id.meta().is_hud {
                ids[n] = id;
                n += 1;
            }
            i += 1;
        }
        (ids, n)
    };
    let any_chroma = HUD_IDS.0[..HUD_IDS.1].iter().any(|&id| {
        let c = p.get(id);
        c.enabled && c.style.chroma
    });
    if any_chroma {
        mix((tel.elapsed_secs * 60.0) as u64);
    }
    if runtime.toast.is_some() {
        mix((tel.elapsed_secs * 30.0) as u64);
    }
    if p.get(ModId::Keystrokes).enabled {
        let mask = (u64::from(tel.key_w))
            | (u64::from(tel.key_a) << 1)
            | (u64::from(tel.key_s) << 2)
            | (u64::from(tel.key_d) << 3)
            | (u64::from(tel.key_space) << 4)
            | (u64::from(tel.key_lmb) << 5)
            | (u64::from(tel.key_rmb) << 6);
        mix(mask);
        mix(l_cps as u64);
        mix(r_cps as u64);
    }
    if p.get(ModId::Cps).enabled {
        mix(l_cps as u64);
        mix(r_cps as u64);
    }
    if p.get(ModId::CustomText).enabled {
        let fmt=&p.get(ModId::CustomText).template;
        if fmt.contains("{fps}") {mix(tel.fps.round() as u64);}
        if fmt.contains("{time}") {mix(tel.local_hour as u64*60+tel.local_min as u64);}
        if fmt.contains("{ping}") {mix(tel.ping_ms as u64);}
        let r=&tel.readings;
        if fmt.contains("{speed}") {mix((r.horizontal*10.).round() as u64);}
        if fmt.contains("{facing}") {mix((((tel.yaw_deg.rem_euclid(360.)+22.5)/45.).floor() as u64)%8);}
        if fmt.contains("{biome}") {mix(r.biome.map_or(256,u64::from));}
        if fmt.contains("{world}") {mix((r.time.saturating_mul(60)/1000) as u64);}
        if fmt.contains("{health}") {mix(r.health.to_bits() as u64);}
        if fmt.contains("{food}") {mix(r.food as u64);}
        if fmt.contains("{session}") {mix(tel.elapsed_secs as u64);}
        if fmt.contains("{frame}") {mix(r.frame_ms.to_bits() as u64);}
        for n in [tel.pos_x,tel.pos_y,tel.pos_z]{mix(n.floor() as i64 as u64);}
    }
    if p.get(ModId::Picture).enabled {
        mix(runtime.picture.dimensions[0] as u64);
        mix(runtime.picture.dimensions[1] as u64);
    }
    if p.get(ModId::Fps).enabled {
        mix(tel.fps.round().max(0.0) as u64);
        for stat in tel.fps_stats {mix(stat.unwrap_or_default() as u64);}
    }
    use valkyria_ui::details::Field as Stat;
    let data = &tel.readings;
    if p.get(ModId::Coordinates).enabled {
        let c = p.get(ModId::Coordinates);
        let factor = match (data.dimension, c.val(Stat::CoordDimension)) {
            (-1, 1) => 8.,
            (0, 2) => 0.125,
            _ => 1.,
        };
        let blocks = c.hud.decimals == 0;
        for pos in [tel.pos_x * factor, tel.pos_y, tel.pos_z * factor] {
            let shown = if blocks { pos.floor() } else { (pos * 10.).round() };
            mix(shown as i64 as u64);
        }
        mix((((tel.yaw_deg.rem_euclid(360.0) + 22.5) / 45.0).floor() as u64) % 8);
        if c.val(Stat::CoordYaw) != 0 {
            mix((tel.yaw_deg + 180.).rem_euclid(360.).round() as u64);
        }
        if c.val(Stat::CoordBiome) != 0 {
            mix(data.biome.map_or(256, u64::from));
        }
        mix(data.dimension as u64);
    }
    if p.get(ModId::Speed).enabled {
        let cfg = p.get(ModId::Speed);
        let speed = if cfg.val(Stat::WithVertical) != 0 {
            data.horizontal.hypot(data.vertical)
        } else {
            data.horizontal
        };
        let unit = match cfg.val(Stat::SpeedUnit) {
            1 => 3.6,
            2 => 2.236_936,
            3 => 0.05,
            _ => 1.,
        };
        let scale = [1., 10., 100.][cfg.val(Stat::Precision) as usize];
        mix(((speed * unit) * scale).round() as u64);
        mix((speed < 0.05) as u64);
        if cfg.val(Stat::ShowVelocity) != 0 {
            mix(((data.vertical * unit) * scale).round() as i64 as u64);
        }
    }
    if p.get(ModId::Direction).enabled {
        mix(((tel.yaw_deg + 180.).rem_euclid(360.) / 22.5).floor() as u64);
        if p.get(ModId::Direction).val(Stat::CompassStrip) != 0 {
            mix((tel.yaw_deg * 4.).round() as i64 as u64);
        }
        if p.get(ModId::Direction).val(Stat::Bearing) != 0 {
            mix(valkyria_ui::overlay_ui::readouts::bearing(tel.yaw_deg) as u64);
        }
    }
    if p.get(ModId::Biome).enabled {
        mix(data.biome.map_or(256, u64::from));
        mix(data.dimension as u64);
    }
    if p.get(ModId::WorldClock).enabled {
        let cfg = p.get(ModId::WorldClock);
        mix((if cfg.val(Stat::WorldFormat) == 2 {
            data.time
        } else {
            data.time.saturating_mul(60) / 1000
        }) as u64);
        mix(data.dimension as u64);
    }
    if p.get(ModId::SessionTime).enabled {
        let unit = if p.get(ModId::SessionTime).val(Stat::TimerSeconds) != 0 {
            1
        } else {
            60
        };
        mix(tel.elapsed_secs as u64 / unit);
    }
    if p.get(ModId::HealthHud).enabled {
        for v in [data.health, data.max_health, data.absorption] {
            mix(v.to_bits() as u64);
        }
    }
    if p.get(ModId::Saturation).enabled {
        mix(data.saturation.to_bits() as u64);
        mix(data.food as u64);
    }
    if p.get(ModId::FrameTime).enabled {
        mix(data.frame_ms.to_bits() as u64);
        mix(data.worst_ms.to_bits() as u64);
        if p.get(ModId::FrameTime).val(Stat::FrameChart) != 0 {
            mix(data.frame_revision);
        }
    }
    if p.get(ModId::Ping).enabled {
        mix(tel.ping_ms as u64);
    }
    if p.get(ModId::Clock).enabled {
        mix(u64::from(tel.local_hour));
        mix(u64::from(tel.local_min));
        if p.get(ModId::Clock).hud.clock_seconds {
            mix(u64::from(tel.local_sec));
        }
    }
    if p.get(ModId::ToggleSprint).enabled {
        mix(u64::from(runtime.sprint_toggled) | (u64::from(tel.sprinting_vanilla) << 1));
    }
    if p.get(ModId::ArmorStatus).enabled {
        mix(tel.held_id as u64);
        for piece in &tel.armor {
            if let Some(a) = piece {
                mix(a.remaining as u64);
                mix(a.max_durability as u64);
            } else {
                mix(0xFFFF_FFFF);
            }
        }
    }
    if p.get(ModId::PotionEffects).enabled {
        mix(tel.potions.len() as u64);
        let mut any_low = false;
        for pot in &tel.potions {
            mix(pot.id as u64);
            mix(pot.amplifier as u64);
            let secs = (pot.duration_ticks.max(0) / 20) as u64;
            mix(secs);
            if secs <= p.get(ModId::PotionEffects).val(valkyria_ui::details::Field::Countdown) as u64 {
                any_low = true;
            }
        }
        if any_low {
            mix((tel.elapsed_secs * 15.0) as u64);
        }
    }
    if p.get(ModId::ReachCombo).enabled {
        let active = tel.last_reach_age_secs < p.get(ModId::ReachCombo).val(Stat::ReachSeconds) as f32 && tel.last_reach_blocks > 0.0;
        mix(u64::from(active));
        if active {
            mix((tel.last_reach_blocks * 1000.0).round() as u64);
        }
        mix(tel.combo_count as u64);
    }
    h
}

// Player inventory and hotbar only. Wool metadata is the team color, not a distinct resource.
pub(super) fn resource_counts(slots: &[Option<ItemStack>], items: &[i16]) -> [u16; valkyria_ui::overlay_state::COUNTER_LIMIT] {
    let mut counts = [0; valkyria_ui::overlay_state::COUNTER_LIMIT];
    for stack in slots.iter().skip(9).take(36).flatten() {
        if let Some(i) = items.iter().take(counts.len()).position(|&id| id == stack.item_id) {
            counts[i] += u16::from(stack.count);
        }
    }
    counts
}

#[test]
fn item_counter_combines_colors_and_hotbar_only() {
    let mut slots = vec![None; 46];
    for (i,id,n,meta) in [(0,35,64,0),(9,35,64,4),(25,35,64,1),(36,35,64,11),(44,35,64,14),
        (11,265,3,0),(12,266,4,0),(13,264,5,0),(14,388,6,0),(45,388,9,0)] {
        slots[i] = Some(ItemStack::new(id,n,meta));
    }
    assert_eq!(resource_counts(&slots, valkyria_ui::overlay_state::BEDWARS_ITEMS), [256,3,4,5,6,0,0,0]);
    slots[42] = Some(ItemStack::new(368, 8, 0));
    slots[12] = Some(ItemStack::new(262, 32, 0));
    slots[18] = Some(ItemStack::new(322, 1, 1));
    assert_eq!(resource_counts(&slots, &[262, 35, 368, 332, 322]), [32,256,8,0,1,0,0,0]);
}
