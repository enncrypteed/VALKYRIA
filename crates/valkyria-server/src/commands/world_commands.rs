mod block_ops;

use std::collections::HashMap;
use std::sync::atomic::Ordering;

use valkyria_core::BlockPos;

use super::CommandInput;
use crate::*;

pub(crate) fn send_weather_to_player(player: &ConnectedPlayer, weather: WeatherKind) {
    // `NetHandlerPlayClient.handleChangeGameState` (`NetHandlerPlayClient.java:1041-1046`):
    // reason `1` = BEGIN raining (`setRaining(true); setRainStrength(0.0F)`),
    // reason `2` = END raining (`setRaining(false); setRainStrength(1.0F)`).
    match weather {
        WeatherKind::Clear => {
            player.send(pkt_change_game_state(2, 0.0)); // End raining
            player.send(pkt_change_game_state(7, 0.0)); // Rain strength = 0
            player.send(pkt_change_game_state(8, 0.0)); // Thunder strength = 0
        }
        WeatherKind::Rain => {
            player.send(pkt_change_game_state(1, 0.0)); // Begin raining
            player.send(pkt_change_game_state(7, 1.0)); // Rain strength = 1
            player.send(pkt_change_game_state(8, 0.0)); // Thunder strength = 0
        }
        WeatherKind::Thunder => {
            player.send(pkt_change_game_state(1, 0.0)); // Begin raining
            player.send(pkt_change_game_state(7, 1.0)); // Rain strength = 1
            player.send(pkt_change_game_state(8, 1.0)); // Thunder strength = 1
        }
    }
}

impl CommandInput<'_> {
    /// Resolve a triple only after the command has checked its required arguments.
    fn block_pos(&self, first: usize) -> Result<BlockPos, String> {
        let (x, y, z) = self.exec_origin;
        let coord = |index: usize, base| {
            parse_coord(self.args[index], base)
                .ok_or_else(|| format!("Invalid coordinates for /{}", self.cmd))
        };
        Ok(BlockPos::from_doubles(
            coord(first, x)?,
            coord(first + 1, y)?,
            coord(first + 2, z)?,
        ))
    }

    fn block_bounds(&self) -> Result<(BlockPos, BlockPos), String> {
        let a = self.block_pos(0)?;
        let b = self.block_pos(3)?;
        let min = BlockPos::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z));
        let max = BlockPos::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z));
        Ok((min, max))
    }
}

pub(super) fn handle_world_command(
    input: CommandInput<'_>,
    world: &mut ServerWorld,
    players: &mut HashMap<u64, ConnectedPlayer>,
    next_entity_id: &mut i32,
    shared: &SharedServerState,
    lan_ctx: &LanPublishCtx,
) -> Result<(), String> {
    let CommandInput { conn_id, sender_entity, cmd, args, exec_origin, exec_dim, .. } = input;
    let (sender_x, sender_y, sender_z) = exec_origin;
    match cmd {
        "difficulty" => {
            input.require_cheats(world)?;
            let Some(raw_diff) = args.first() else {
                return Err("Usage: /difficulty <peaceful|easy|normal|hard>".into());
            };
            let Some(new_diff) = parse_difficulty(raw_diff) else {
                return Err(format!("Invalid difficulty: {raw_diff}"));
            };
            world.config.difficulty = new_diff;
            broadcast_all(players, &pkt_server_difficulty(new_diff));
            input.reply(players, &format!("Set game difficulty to {}", difficulty_name(new_diff)));
        }
        "gamerule" => {
            input.require_cheats(world)?;
            match args {
                [] => {
                    let list = world.gamerules.all_names().join(", ");
                    input.reply(players, &list);
                }
                [rule] => {
                    if let Some(val) = world.gamerules.get(rule) {
                        let qres = if val == "true" {
                            1
                        } else if val == "false" {
                            0
                        } else {
                            val.parse::<i32>().unwrap_or(0)
                        };
                        world.last_command_query_result = qres;
                        world.last_command_success_count = 1;
                        input.reply(players, &format!("{rule} = {val}"));
                    } else {
                        send_error(
                            conn_id,
                            players,
                            &format!("No game rule called '{rule}' is available"),
                        );
                    }
                }
                [rule, val, ..] => {
                    if let Err(err) = GameRules::is_valid_command_value(rule, val) {
                        return Err(err);
                    }
                    world.gamerules.set(rule, val);
                    world.last_command_success_count = 1;
                    if rule.eq_ignore_ascii_case("doDaylightCycle") {
                        let pkt = pkt_time_update_with_cycle(
                            world.world_age,
                            world.time_of_day,
                            world.gamerules.do_daylight_cycle,
                        );
                        broadcast_all(players, &pkt);
                    } else if rule.eq_ignore_ascii_case("reducedDebugInfo") {
                        // `CommandGameRule.java:56-64`: S19 status 22 = enable, 23 = disable.
                        let status = if world.gamerules.reduced_debug_info { 22 } else { 23 };
                        for target in players.values() {
                            target.send(pkt_entity_status(target.entity_id, status));
                        }
                    }
                    input.reply(players, &format!("Game rule {rule} has been updated to {val}"));
                }
            }
        }
        "time" => {
            input.require_cheats(world)?;
            match args {
                [sub, val] if sub.eq_ignore_ascii_case("set") => {
                    let Some(ticks) = parse_time_value(val) else {
                        return Err(format!("Invalid time value: {val}"));
                    };
                    world.time_of_day = ticks;
                    shared
                        .world_time
                        .store(world.time_of_day, Ordering::Release);
                    let pkt = pkt_time_update_with_cycle(
                        world.world_age,
                        world.time_of_day,
                        world.gamerules.do_daylight_cycle,
                    );
                    broadcast_all(players, &pkt);
                    tick_daylight_detectors(world, players, next_entity_id);
                    world.last_command_success_count = 1;
                    input.reply(players, &format!("Set the time to {ticks}"));
                }
                [sub, val] if sub.eq_ignore_ascii_case("add") => {
                    // `CommandTime.java:43`: `parseInt(args[1], 0)` rejects negative deltas.
                    let Ok(delta) = val.parse::<i64>() else {
                        return Err(format!("Invalid time delta: {val}"));
                    };
                    if delta < 0 {
                        return Err(format!("The number you have entered ({delta}) is too small, it must be at least 0"));
                    }
                    world.time_of_day = world.time_of_day.saturating_add(delta);
                    shared
                        .world_time
                        .store(world.time_of_day, Ordering::Release);
                    let pkt = pkt_time_update_with_cycle(
                        world.world_age,
                        world.time_of_day,
                        world.gamerules.do_daylight_cycle,
                    );
                    broadcast_all(players, &pkt);
                    tick_daylight_detectors(world, players, next_entity_id);
                    world.last_command_success_count = 1;
                    input.reply(players, &format!("Added {delta} to the time"));
                }
                [sub, kind] if sub.eq_ignore_ascii_case("query") => {
                    // `CommandTime.java:49-64`: only `daytime` and `gametime` are valid.
                    let val = if kind.eq_ignore_ascii_case("gametime") {
                        world.world_age % i64::from(i32::MAX)
                    } else if kind.eq_ignore_ascii_case("daytime") {
                        world.time_of_day % i64::from(i32::MAX)
                    } else {
                        return Err("Usage: /time query <daytime|gametime>".into());
                    };
                    world.last_command_query_result = val as i32;
                    world.last_command_success_count = 1;
                    input.reply(players, &format!("The time is {val}"));
                }
                _ => send_error(
                    conn_id,
                    players,
                    "Usage: /time <set|add|query> <day|night|noon|midnight|ticks>",
                ),
            }
        }
        "weather" => {
            input.require_cheats(world)?;
            let Some(kind_str) = args.first() else {
                return Err("Usage: /weather <clear|rain|thunder> [duration]".into());
            };
            let (new_weather, feedback) = match kind_str.to_ascii_lowercase().as_str() {
                "clear" => (WeatherKind::Clear, "Changing to clear weather"),
                "rain" => (WeatherKind::Rain, "Changing to rainy weather"),
                "thunder" => (WeatherKind::Thunder, "Changing to rain and thunder"),
                other => {
                    return Err(format!("Unknown weather: {other}"));
                }
            };
            let dur_ticks = if let Some(&dur_str) = args.get(1) {
                match dur_str.parse::<i32>() {
                    Ok(secs) if (1..=1_000_000).contains(&secs) => secs.saturating_mul(20),
                    _ => {
                        return Err(format!("Invalid weather duration (must be 1..=1000000): {dur_str}"));
                    }
                }
            } else {
                (300 + world.rng.next_int(600) as i32) * 20
            };
            world.weather = new_weather;
            match new_weather {
                WeatherKind::Clear => {
                    world.clear_weather_time = dur_ticks;
                    world.rain_time = 0;
                    world.thunder_time = 0;
                }
                WeatherKind::Rain => {
                    world.clear_weather_time = 0;
                    world.rain_time = dur_ticks;
                    world.thunder_time = dur_ticks;
                }
                WeatherKind::Thunder => {
                    world.clear_weather_time = 0;
                    world.rain_time = dur_ticks;
                    world.thunder_time = dur_ticks;
                }
            }
            for p in players.values() {
                send_weather_to_player(p, new_weather);
            }
            tick_daylight_detectors(world, players, next_entity_id);
            input.reply(players, feedback);
        }
        "toggledownfall" => {
            input.require_cheats(world)?;
            let new_weather = match world.weather {
                WeatherKind::Clear => WeatherKind::Rain,
                WeatherKind::Rain | WeatherKind::Thunder => WeatherKind::Clear,
            };
            let explicit_ticks = if let Some(&dur_str) = args.get(1) {
                match dur_str.parse::<i32>() {
                    Ok(secs) if (1..=1_000_000).contains(&secs) => Some(secs.saturating_mul(20)),
                    _ => {
                        return Err(format!("Invalid weather duration (must be 1..=1000000): {dur_str}"));
                    }
                }
            } else {
                None
            };
            world.weather = new_weather;
            world.clear_weather_time = 0;
            world.rain_time = explicit_ticks.unwrap_or_else(|| {
                if new_weather == WeatherKind::Clear {
                    world.rng.next_int(168_000) as i32 + 12_000
                } else {
                    world.rng.next_int(12_000) as i32 + 12_000
                }
            });
            for p in players.values() {
                send_weather_to_player(p, new_weather);
            }
            tick_daylight_detectors(world, players, next_entity_id);
            input.reply(players, "Toggled downfall");
        }
        "setblock" => block_ops::set_block(input, world, players, next_entity_id)?,
        "fill" => block_ops::fill(input, world, players, next_entity_id)?,
        "setworldspawn" => {
            input.require_cheats(world)?;
            let mut new_spawn = if args.len() >= 3 {
                input.block_pos(0)?
            } else {
                BlockPos::from_doubles(sender_x, sender_y, sender_z)
            };
            new_spawn.y = new_spawn.y.clamp(1, 255);
            world.spawn_pos = new_spawn;
            broadcast_all(players, &pkt_spawn_position(new_spawn));
            input.reply(players, &format!(
                "Set the world spawn point to ({}, {}, {})",
                new_spawn.x, new_spawn.y, new_spawn.z
            ));
        }
        "particle" => {
            input.require_cheats(world)?;
            if args.len() < 8 {
                return Err("Usage: /particle <name> <x> <y> <z> <xd> <yd> <zd> <speed> [count] [mode]".into());
            }
            // `CommandParticle.java:36-48, 70-83`: support parameterized
            // `iconcrack_<id>[_<data>]`, `blockcrack_<state>`, and `blockdust_<state>`.
            let raw_name = args[0];
            let lower_name = raw_name.to_ascii_lowercase();
            let (pid, mut extra_vec): (i32, Vec<i32>) = if let Some(rest) =
                lower_name.strip_prefix("iconcrack_")
            {
                let parts: Vec<&str> = rest.split('_').collect();
                let Ok(item_id) = parts[0].parse::<i32>() else {
                    return Err(format!("Unknown particle: {raw_name}"));
                };
                let item_meta = parts.get(1).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
                (36, vec![item_id, item_meta])
            } else if let Some(rest) = lower_name.strip_prefix("blockcrack_") {
                let Ok(state_id) = rest.parse::<i32>() else {
                    return Err(format!("Unknown particle: {raw_name}"));
                };
                (37, vec![state_id])
            } else if let Some(rest) = lower_name.strip_prefix("blockdust_") {
                let Ok(state_id) = rest.parse::<i32>() else {
                    return Err(format!("Unknown particle: {raw_name}"));
                };
                (38, vec![state_id])
            } else {
                let Some(id) = parse_particle_id(raw_name) else {
                    return Err(format!("Unknown particle: {raw_name}"));
                };
                let default_extra = match id {
                    36 => vec![1, 0],
                    37 | 38 => vec![1],
                    _ => Vec::new(),
                };
                (id, default_extra)
            };
            // `CommandParticle.java:53-55`: `parseDouble(..., true)` centers integer coords by `+0.5`.
            let (Some(x), Some(y), Some(z)) = (
                parse_tp_coord(args[1], sender_x, true),
                parse_tp_coord(args[2], sender_y, true),
                parse_tp_coord(args[3], sender_z, true),
            ) else {
                return Err("Invalid coordinates for /particle".into());
            };
            let (Ok(xd), Ok(yd), Ok(zd), Ok(speed)) = (
                args[4].parse::<f32>(),
                args[5].parse::<f32>(),
                args[6].parse::<f32>(),
                args[7].parse::<f32>(),
            ) else {
                return Err("Invalid particle delta or speed".into());
            };
            if speed < 0.0 {
                return Err("Particle speed must be at least 0".into());
            }
            // `CommandParticle.java:60`: `count` defaults to `0` when omitted, and must be `>= 0`.
            let count = if let Some(&c_tok) = args.get(8) {
                let Ok(c) = c_tok.parse::<i32>() else {
                    return Err(format!("Invalid particle count: {c_tok}"));
                };
                if c < 0 {
                    return Err("Particle count must be at least 0".into());
                }
                c.min(1000)
            } else {
                0
            };
            // `CommandParticle.java:53-55` + `EnumParticleTypes.java:9-11, 50`:
            // `longDistance = force || particle.getShouldIgnoreRange()` (`EXPLOSION_*` 0..=2 and `MOB_APPEARANCE` 41).
            let long_dist = args.get(9).is_some_and(|s| s.eq_ignore_ascii_case("force"))
                || matches!(pid, 0 | 1 | 2 | 41);
            // Also allow trailing numeric params (`args[10..]`) when not already encoded in the name (`CommandParticle.java:70-83`).
            if args.len() > 10 && !extra_vec.is_empty() {
                for (i, &tok) in args[10..].iter().take(extra_vec.len()).enumerate() {
                    if let Ok(v) = tok.parse::<i32>() {
                        extra_vec[i] = v;
                    }
                }
            }

            broadcast_dim(
                players,
                exec_dim,
                &pkt_particles(
                    pid,
                    long_dist,
                    x as f32,
                    y as f32,
                    z as f32,
                    xd,
                    yd,
                    zd,
                    speed,
                    count,
                    &extra_vec,
                ),
            );
            world.last_command_success_count = 1;
            input.reply(players, &format!("Playing effect {} for {count} times", args[0]));
        }
        "playsound" => {
            input.require_cheats(world)?;
            if args.len() < 2 {
                return Err("Usage: /playsound <sound> <player> [x] [y] [z] [volume] [pitch] [minimumVolume]".into());
            }
            let sound_name = args[0];
            let targets = resolve_target_players(args[1], exec_origin, exec_dim, sender_entity, world, players)?;
            // `CommandPlaySound.java:43-59`: validate explicit coordinates against COMMAND SENDER
            // (`+0.5` on X/Z, `false` on Y), and strictly validate volume >= 0, pitch in [0, 2], minVolume in [0, 1].
            let explicit_x = if let Some(&s) = args.get(2) {
                let Some(v) = parse_tp_coord(s, sender_x, true) else {
                    return Err("Invalid X coordinate for /playsound".into());
                };
                Some(v)
            } else {
                None
            };
            let explicit_y = if let Some(&s) = args.get(3) {
                let Some(v) = parse_tp_coord(s, sender_y, false) else {
                    return Err("Invalid Y coordinate for /playsound".into());
                };
                Some(v)
            } else {
                None
            };
            let explicit_z = if let Some(&s) = args.get(4) {
                let Some(v) = parse_tp_coord(s, sender_z, true) else {
                    return Err("Invalid Z coordinate for /playsound".into());
                };
                Some(v)
            } else {
                None
            };
            let volume = if let Some(&s) = args.get(5) {
                let Ok(v) = s.parse::<f32>() else {
                    return Err(format!("Invalid volume: {s}"));
                };
                if v < 0.0 || !v.is_finite() {
                    return Err("Volume must be at least 0.0".into());
                }
                v
            } else {
                1.0
            };
            let pitch = if let Some(&s) = args.get(6) {
                let Ok(v) = s.parse::<f32>() else {
                    return Err(format!("Invalid pitch: {s}"));
                };
                if !(0.0..=2.0).contains(&v) {
                    return Err("Pitch must be between 0.0 and 2.0".into());
                }
                v
            } else {
                1.0
            };
            let min_volume = if let Some(&s) = args.get(7) {
                let Ok(v) = s.parse::<f32>() else {
                    return Err(format!("Invalid minimumVolume: {s}"));
                };
                if !(0.0..=1.0).contains(&v) {
                    return Err("Minimum volume must be between 0.0 and 1.0".into());
                }
                v
            } else {
                0.0
            };
            let max_dist = if volume > 1.0 {
                f64::from(volume) * 16.0
            } else {
                16.0
            };

            let mut played_any = false;
            let mut too_far: Vec<String> = Vec::new();
            for tcid in targets {
                if let Some(p) = players.get(&tcid) {
                    let mut sx = explicit_x.unwrap_or(p.x);
                    let mut sy = explicit_y.unwrap_or(p.y);
                    let mut sz = explicit_z.unwrap_or(p.z);
                    let mut eff_vol = volume;
                    let dx = sx - p.x;
                    let dy = sy - p.y;
                    let dz = sz - p.z;
                    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                    if dist > max_dist {
                        if min_volume <= 0.0 {
                            too_far.push(p.username.clone());
                            continue;
                        }
                        if dist > 0.0 {
                            sx = p.x + dx / dist * 2.0;
                            sy = p.y + dy / dist * 2.0;
                            sz = p.z + dz / dist * 2.0;
                        }
                        eff_vol = min_volume;
                    }
                    p.send(pkt_sound_effect(sound_name, sx, sy, sz, eff_vol, pitch));
                    played_any = true;
                }
            }
            if !too_far.is_empty() && !played_any {
                send_error(
                    conn_id,
                    players,
                    &format!("Player {} is too far away to hear the sound", too_far[0]),
                );
            } else {
                world.last_command_success_count = 1;
                input.reply(players, &format!("Played sound '{sound_name}'"));
            }
        }
        "clone" => block_ops::clone_region(input, world, players)?,
        "worldborder" => {
            input.require_cheats(world)?;
            let Some(&sub) = args.first() else {
                return Err("Usage: /worldborder <set|add|center|damage|warning|get> ...".into());
            };
            match sub.to_ascii_lowercase().as_str() {
                "set" if args.len() >= 2 => {
                    // `CommandWorldBorder.java:43-59`: reject size outside [1.0, 60_000_000.0] and negative time.
                    let Ok(size) = args[1].parse::<f64>() else {
                        return Err("Invalid world border size".into());
                    };
                    if !(1.0..=60_000_000.0).contains(&size) {
                        return Err("World border size must be between 1.0 and 60000000.0 blocks".into());
                    }
                    let secs = if let Some(&t_tok) = args.get(2) {
                        let Ok(s) = t_tok.parse::<i64>() else {
                            return Err("Invalid world border transition time".into());
                        };
                        if !(0..=9_223_372_036_854_775).contains(&s) {
                            return Err("World border transition time must be >= 0".into());
                        }
                        s
                    } else {
                        0
                    };
                    let new_size = size;
                    let old_size = world.world_border.current_diameter();
                    let duration_ms = secs.saturating_mul(1000);
                    world.world_border.set_transition(old_size, new_size, duration_ms);
                    let pkt = if duration_ms > 0 {
                        pkt_world_border_lerp_size(old_size, new_size, duration_ms)
                    } else {
                        pkt_world_border_set_size(new_size)
                    };
                    broadcast_all(players, &pkt);
                    world.last_command_success_count = 1;
                    input.reply(players, &format!("Set world border to {new_size:.1} blocks wide"));
                }
                "add" if args.len() >= 2 => {
                    let Ok(delta) = args[1].parse::<f64>() else {
                        return Err("Invalid world border delta".into());
                    };
                    if !(-60_000_000.0..=60_000_000.0).contains(&delta) {
                        return Err("World border delta out of range".into());
                    }
                    let secs = if let Some(&t_tok) = args.get(2) {
                        let Ok(s) = t_tok.parse::<i64>() else {
                            return Err("Invalid world border transition time".into());
                        };
                        if s < 0 {
                            return Err("World border transition time must be >= 0".into());
                        }
                        s
                    } else {
                        0
                    };
                    let old_size = world.world_border.current_diameter();
                    let new_size = (old_size + delta).clamp(1.0, 60_000_000.0);
                    let extra_ms = secs.saturating_mul(1000);
                    // `CommandWorldBorder.java:72`: add to existing `getTimeUntilTarget()`.
                    let total_ms = world.world_border.lerp_remaining_ms.max(0).saturating_add(extra_ms);
                    world.world_border.set_transition(old_size, new_size, total_ms);
                    let pkt = if total_ms > 0 {
                        pkt_world_border_lerp_size(old_size, new_size, total_ms)
                    } else {
                        pkt_world_border_set_size(new_size)
                    };
                    broadcast_all(players, &pkt);
                    world.last_command_success_count = 1;
                    input.reply(players, &format!("Set world border to {new_size:.1} blocks wide"));
                }
                "center" if args.len() >= 3 => {
                    // `CommandWorldBorder.java:104-105`: `parseDouble(pos + 0.5, arg, true)` centers integer block coords by `+0.5`.
                    let (Some(cx), Some(cz)) = (
                        parse_tp_coord(args[1], sender_x.floor() + 0.5, true),
                        parse_tp_coord(args[2], sender_z.floor() + 0.5, true),
                    ) else {
                        return Err("Invalid coordinates for /worldborder center".into());
                    };
                    world.world_border.center_x = cx;
                    world.world_border.center_z = cz;
                    // Send dimension-scaled center (1:8 in Nether `dim == -1`) per player.
                    for p in players.values() {
                        let (dcx, dcz) = world.world_border.center_for_dim(p.dimension);
                        p.send(pkt_world_border_set_center(dcx, dcz));
                    }
                    world.last_command_success_count = 1;
                    input.reply(players, &format!("Set world border center to {cx:.1},{cz:.1}"));
                }
                "damage" if args.len() >= 3 => {
                    let Ok(val) = args[2].parse::<f64>() else {
                        return Err("Invalid damage value".into());
                    };
                    if val < 0.0 || !val.is_finite() {
                        return Err("World border damage value must be at least 0.0".into());
                    }
                    match args[1].to_ascii_lowercase().as_str() {
                        "buffer" => {
                            world.world_border.damage_buffer = val;
                            world.last_command_success_count = 1;
                            input.reply(players, &format!("Set world border damage buffer to {val:.1} blocks"));
                        }
                        "amount" => {
                            world.world_border.damage_per_block = val;
                            world.last_command_success_count = 1;
                            input.reply(players, &format!("Set world border damage to {val:.2} per block"));
                        }
                        _ => send_error(
                            conn_id,
                            players,
                            "Usage: /worldborder damage <buffer|amount> <value>",
                        ),
                    }
                }
                "warning" if args.len() >= 3 => {
                    let Ok(val) = args[2].parse::<i32>() else {
                        return Err("Invalid warning value".into());
                    };
                    if val < 0 {
                        return Err("World border warning value must be at least 0".into());
                    }
                    match args[1].to_ascii_lowercase().as_str() {
                        "time" => {
                            world.world_border.warning_time = val;
                            broadcast_all(
                                players,
                                &pkt_world_border_warning_time(world.world_border.warning_time),
                            );
                            world.last_command_success_count = 1;
                            input.reply(players, &format!("Set world border warning to {val} seconds"));
                        }
                        "distance" => {
                            world.world_border.warning_blocks = val;
                            broadcast_all(
                                players,
                                &pkt_world_border_warning_blocks(world.world_border.warning_blocks),
                            );
                            world.last_command_success_count = 1;
                            input.reply(players, &format!("Set world border warning to {val} blocks"));
                        }
                        _ => send_error(
                            conn_id,
                            players,
                            "Usage: /worldborder warning <time|distance> <value>",
                        ),
                    }
                }
                "get" => {
                    let cur = world.world_border.current_diameter();
                    let d = (cur + 0.5).floor() as i64;
                    world.last_command_query_result = d as i32;
                    world.last_command_success_count = d as i32;
                    input.reply(players, &format!("World border is currently {d} blocks wide"));
                }
                _ => send_error(
                    conn_id,
                    players,
                    "Usage: /worldborder <set|add|center|damage|warning|get> ...",
                ),
            }
        }
        "blockdata" => block_ops::block_data(input, world, players, next_entity_id)?,
        "testforblock" => block_ops::test_block(input, world, players)?,
        "testforblocks" => block_ops::test_region(input, world, players)?,
        "publish" => {
            match start_lan_publish(
                None,
                world.config.gamemode,
                world.config.allow_cheats,
                &lan_ctx.shared,
                &lan_ctx.event_tx,
                &lan_ctx.accept_handles,
            ) {
                Ok(port) => {
                    input.reply(players, &format!("Local game hosted on port {port}"));
                }
                Err(e) => {
                    send_error(conn_id, players, &format!("Could not host local game: {e}"));
                }
            }
        }
        _ => {}
    }
    Ok(())
}
