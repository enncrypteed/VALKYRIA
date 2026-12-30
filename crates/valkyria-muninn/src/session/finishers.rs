//! Client-only elimination cosmetics. Never send input or alter an entity.
mod geometry;
use super::{GameSession, render_items::skin_key_from_uuid};
pub(super) use geometry::Scene;
use glam::{Quat, Vec3};
use valkyria_entities::EntityKind;
use valkyria_models::MobTextureKey;
use valkyria_render::{EntityBatchTexture, ExtraEntityTexture, LitEntityBatch};
use valkyria_ui::details::Field;
use valkyria_ui::overlay_state::{ModConfig, config::Finisher};
use std::collections::VecDeque;

const WHITE_KEY: u64 = u64::from_be_bytes(*b"ValkFx01");
const LATE_NOTICE: f64 = 1.5;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Subject {
    Player([u8; 16]),
    Animal(u8, i32),
}

fn is_animal(kind: &EntityKind) -> bool {
    matches!(kind, EntityKind::Mob(65 | 90..=96 | 98 | 100 | 101))
}

#[derive(Clone)]
struct Target {
    id: i32,
    subject: Subject,
    animal: Option<std::sync::Arc<Vec<LitEntityBatch>>>,
    height: f32,
    name: String,
    position: Vec3,
    yaw: f32,
    // Frozen when the effect starts so a sidestep doesn't spin the scenery.
    viewer_angle: f32,
    seen: f64,
}
struct Clip {
    target: Target,
    start: f64,
    style: Finisher,
}

#[derive(Default)]
pub(super) struct Cosmetics {
    enabled: Option<Finisher>,
    recent_hit: bool,
    limit: usize,
    shuffle: u32,
    last_effect: Option<u8>,
    overrides: [u8; 5],
    streak: VecDeque<f64>,
    sound: Option<(&'static str, f32, f32)>,
    animals: bool,
    recent: VecDeque<Target>,
    active: VecDeque<Clip>,
    played: VecDeque<(Subject, f64)>,
}

impl Cosmetics {
    pub fn sync(&mut self, cfg: &ModConfig) {
        if cfg.enabled {
            self.enabled = Some(cfg.finisher());
            self.limit = cfg.val(Field::KillLimit) as usize;
            while self.active.len() > self.limit {
                self.active.pop_front();
            }
            let favorites = cfg.effect_favorites & Finisher::MASK;
            self.shuffle = if cfg.val(Field::KillShuffle) == 0 {
                0
            } else if favorites == 0 {
                Finisher::MASK
            } else {
                favorites
            };
            self.overrides = Finisher::OVERRIDES.map(|field| cfg.effect_assignment(field));
            self.sound = match cfg.val(Field::KillSound) {
                1 => Some("random.pop"),
                2 => Some("note.pling"),
                3 => Some("random.anvil_land"),
                4 => Some("valk.kill"),
                _ => None,
            }
            .map(|id| {
                (
                    id,
                    cfg.val(Field::KillVolume) as f32 * 0.01,
                    cfg.val(Field::KillPitch) as f32 * 0.01,
                )
            });
            let animals = cfg.val(valkyria_ui::details::Field::KillAnimals) != 0;
            if self.animals && !animals {
                self.active.retain(|c| c.target.animal.is_none());
            }
            self.animals = animals;
            self.recent_hit = cfg.val(valkyria_ui::details::Field::KillTrigger) == 1;
        } else if self.enabled.is_some() {
            *self = Self::default();
        }
    }

    fn expire(&mut self, now: f64) {
        self.active
            .retain(|c| (0. ..c.style.seconds()).contains(&(now - c.start)));
        self.recent
            .retain(|t| (0. ..=LATE_NOTICE).contains(&(now - t.seen)));
        self.played
            .retain(|&(_, start)| (0. ..3.).contains(&(now - start)));
    }

    pub fn replaces(&self, kind: &EntityKind, id: i32, now: f64) -> bool {
        if self.active.is_empty() {
            return false;
        }
        let key = match kind {
            EntityKind::Player { uuid, .. } => Subject::Player(*uuid),
            EntityKind::Mob(mob) => Subject::Animal(*mob, id),
            _ => return false,
        };
        self.active.iter().any(|clip| {
            clip.target.id == id
                && clip.target.subject == key
                && (0. ..clip.style.seconds()).contains(&(now - clip.start))
        })
    }

    fn play(&mut self, target: Target, now: f64, held: i16) -> bool {
        let Some(mut style) = self.enabled else {
            return false;
        };
        self.expire(now);
        if self.played.iter().any(|x| x.0 == target.subject) {
            return false;
        }
        let animal = matches!(target.subject, Subject::Animal(..));
        self.streak
            .retain(|start| (0. ..=8.).contains(&(now - start)));
        if !animal {
            self.streak.push_back(now);
        }
        let third = self.streak.len() >= 3;
        if third {
            self.streak.clear();
        }
        let weapon = match held {
            267 | 268 | 272 | 276 | 283 => self.overrides[2],
            261 => self.overrides[3],
            258 | 271 | 275 | 279 | 286 => self.overrides[4],
            _ => 0,
        };
        let forced = if animal && self.overrides[0] != 0 {
            self.overrides[0]
        } else if third && self.overrides[1] != 0 {
            self.overrides[1]
        } else {
            weapon
        };
        if forced != 0 {
            style.kind = forced - 1;
        } else if self.shuffle != 0 {
            let mut candidates = self.shuffle;
            if candidates.count_ones() > 1
                && let Some(last) = self.last_effect
            {
                candidates &= !(1 << last);
            }
            let seed =
                now.to_bits().rotate_left(17) ^ (target.id as u64).wrapping_mul(0x9E3779B97F4A7C15);
            let skip = (seed ^ (seed >> 32)) as u32 % candidates.count_ones();
            for _ in 0..skip {
                candidates &= candidates - 1;
            }
            style.kind = candidates.trailing_zeros() as u8;
        }
        self.last_effect = Some(style.kind);
        if self.played.len() >= 32 {
            self.played.pop_front();
        }
        self.played.push_back((target.subject, now));
        if self.active.len() >= self.limit {
            self.active.pop_front();
        }
        self.active.push_back(Clip {
            target,
            start: now,
            style,
        });
        true
    }
}

// Plain kill feeds are not standardized. Only accept an anchored player
// name and a complete killer token. Never treat a generic despawn as a kill.
fn notice<'a>(message: &'a str, me: &str) -> Option<&'a str> {
    fn unranked(mut text: &str) -> &str {
        while let Some(rest) = text.strip_prefix('[') {
            let Some((rank, tail)) = rest.split_once("] ") else {
                break;
            };
            if rank.len() > 16 {
                break;
            }
            text = tail;
        }
        text
    }
    let line = unranked(message.trim());
    let (victim, rest) = line.split_once(' ')?;
    if victim.is_empty()
        || victim.len() > 16
        || !victim
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || victim.eq_ignore_ascii_case(me)
    {
        return None;
    }
    for prefix in [
        "was slain by ",
        "was killed by ",
        "was shot by ",
        "was knocked into the void by ",
        "was thrown into the void by ",
        "was hit off by ",
        "was stomped by ",
        "was eliminated by ",
    ] {
        if let Some(after) = rest.strip_prefix(prefix) {
            let killer = unranked(after)
                .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                .next()?;
            if !killer.is_empty() && killer.eq_ignore_ascii_case(me) {
                return Some(victim);
            }
        }
    }
    None
}

impl GameSession {
    fn effect_target(&self, id: i32) -> Option<Target> {
        if id == self.self_entity_id {
            return None;
        }
        let ent = self.entities.get(id)?;
        if ent.invisible || ent.is_spectator {
            return None;
        }
        let position = Vec3::new(ent.x as f32, ent.y as f32, ent.z as f32);
        let dx = ent.x - self.physics.pos_x;
        let dy = ent.y - self.physics.pos_y;
        let dz = ent.z - self.physics.pos_z;
        if !position.is_finite() || !ent.yaw.is_finite() || dx * dx + dy * dy + dz * dz > 48. * 48.
        {
            return None;
        }
        let (subject, name, animal, yaw) = match &ent.kind {
            EntityKind::Player { uuid, name } => {
                (Subject::Player(*uuid), name.clone(), None, ent.yaw)
            }
            EntityKind::Mob(kind) if self.extras.finishers.animals && is_animal(&ent.kind) => {
                // Capture only the defeated entity, once, before the server
                // removes it. Reuse its real model, variant and texture layers.
                let mut layers = Vec::new();
                self.append_remote_mob_entity(
                    ent,
                    kind,
                    [0.; 3],
                    [0.; 3],
                    self.extended_entities.state(id),
                    1.,
                    self.tick_count as f32,
                    15,
                    15,
                    0.,
                    [0.; 4],
                    false,
                    false,
                    false,
                    true,
                    &mut None,
                    &mut Default::default(),
                    &mut Default::default(),
                    &mut Default::default(),
                    &mut Default::default(),
                    &mut None,
                    &mut layers,
                );
                layers.retain(|l| !l.verts.is_empty() && !l.indices.is_empty());
                if layers.is_empty() {
                    return None;
                }
                (
                    Subject::Animal(*kind, id),
                    String::new(),
                    Some(std::sync::Arc::new(layers)),
                    0.,
                )
            }
            _ => return None,
        };
        Some(Target {
            id,
            subject,
            name,
            animal,
            height: ent.height.clamp(0.25, 3.),
            position,
            yaw,
            viewer_angle: 0.,
            seen: self.elapsed_secs,
        })
    }

    pub(super) fn remember_effect_target(&mut self, id: i32) {
        if self.extras.finishers.enabled.is_none() {
            return;
        }
        // A despawn alone must never allocate or play an animal effect.
        if !self
            .entities
            .get(id)
            .is_some_and(|e| matches!(e.kind, EntityKind::Player { .. }))
        {
            return;
        }
        if let Some(target) = self.effect_target(id) {
            let recent = &mut self.extras.finishers.recent;
            if recent.len() >= 24 {
                recent.pop_front();
            }
            recent.push_back(target);
        }
    }

    pub(super) fn effect_death(&mut self, id: i32, killer: Option<i32>) {
        if self.extras.finishers.enabled.is_none() || id == self.self_entity_id {
            return;
        }
        let credited = match killer {
            Some(by) => by != -1 && by == self.self_entity_id,
            None => {
                let animal = self.extras.finishers.animals
                    && self.entities.get(id).is_some_and(|e| is_animal(&e.kind));
                (self.extras.finishers.recent_hit || animal)
                    && self.overlay_combo_target == Some(id)
                    && (0. ..=3.).contains(&(self.elapsed_secs - self.overlay_last_reach_secs))
            }
        };
        if !credited {
            return;
        }
        let target = if self.entities.get(id).is_some() {
            self.effect_target(id)
        } else {
            self.extras
                .finishers
                .recent
                .iter()
                .rev()
                .find(|t| t.id == id && self.elapsed_secs - t.seen <= LATE_NOTICE)
                .cloned()
        };
        if let Some(t) = target {
            self.start_effect(t);
        }
    }

    pub(super) fn effect_notice(&mut self, plain: &str, json: &str) {
        if self.extras.finishers.enabled.is_none() {
            return;
        }
        let text = valkyria_chat::strip_formatting(plain);
        // A translated death component carries actor names even if the
        // player's language is different from the server's.
        let localized;
        let name = if let Some(victim) = notice(&text, &self.username) {
            victim
        } else if json.contains("death.attack.") {
            let Ok(component) = serde_json::from_str::<serde_json::Value>(json) else {
                return;
            };
            if !component["translate"]
                .as_str()
                .is_some_and(|k| k.starts_with("death.attack."))
            {
                return;
            }
            let actor = |index: usize| {
                let p = &component["with"][index];
                p.as_str()
                    .or_else(|| p["text"].as_str())
                    .map(valkyria_chat::strip_formatting)
            };
            let (Some(victim), Some(killer)) = (actor(0), actor(1)) else {
                return;
            };
            if !killer.eq_ignore_ascii_case(&self.username) {
                return;
            }
            localized = victim;
            localized.as_str()
        } else {
            return;
        };
        let now = self.elapsed_secs;
        let recent = self
            .extras
            .finishers
            .recent
            .iter()
            .rev()
            .find(|t| now - t.seen <= LATE_NOTICE && t.name.eq_ignore_ascii_case(name))
            .cloned();
        let target = recent.or_else(|| {
            self.entities.iter().find_map(|(&id, ent)| {
                if let EntityKind::Player { name: n, .. } = &ent.kind
                    && n.eq_ignore_ascii_case(name)
                {
                    self.effect_target(id)
                } else {
                    None
                }
            })
        });
        if let Some(t) = target {
            self.start_effect(t);
        }
    }

    fn start_effect(&mut self, mut target: Target) {
        let p = target.position.as_dvec3().to_array();
        let dx = self.physics.pos_x - p[0];
        let dz = self.physics.pos_z - p[2];
        if dx*dx + dz*dz > 0.0001 {
            target.viewer_angle = dx.atan2(dz) as f32;
        }
        let held = self.inventory.held_item().map_or(0, |s| s.item_id);
        if self.extras.finishers.play(target, self.elapsed_secs, held)
            && let Some((id, volume, pitch)) = self.extras.finishers.sound
            && volume > 0.
            && (id != "valk.kill" || self.audio.registry().select_sound(id, 0).is_some())
        {
            self.audio.play_sound_event(
                id,
                valkyria_audio::SoundCategory::Players,
                Some(p),
                volume,
                pitch,
            );
        }
    }

    pub(super) fn draw_finishers(&mut self, out: &mut Vec<LitEntityBatch>) {
        let fx = &mut self.extras.finishers;
        if fx.enabled.is_none() {
            return;
        }
        fx.expire(self.elapsed_secs);
        if fx.active.is_empty() {
            return;
        }
        // One solid texel source for the colored geometry, re-uploaded on
        // resource reload by the same lifetime guard as other entity textures.
        if self.uploaded_skin_keys.insert(WHITE_KEY) {
            self.pending_keyed_skin_uploads
                .push((WHITE_KEY, vec![255; 64 * 64 * 4]));
        }
        for clip in &fx.active {
            let t = ((self.elapsed_secs - clip.start) / clip.style.seconds()) as f32;
            // Stage directional props toward the local viewer. Keep the captured
            // model in its original pose by undoing this rotation before animation.
            let pose = Quat::from_rotation_y(-clip.target.yaw.to_radians());
            let rot = match clip.style.kind {
                9 | 12 | 15 | 26 | 28 => Quat::from_rotation_y(clip.target.viewer_angle),
                _ => pose,
            };
            let local = rot.conjugate() * pose;
            let Subject::Player(uuid) = clip.target.subject else {
                if let Some(layers) = &clip.target.animal {
                    for (n, layer) in layers.iter().enumerate() {
                        let scene = Scene::animal(clip.style, t, layer, clip.target.height, local);
                        append(
                            out,
                            scene.skin,
                            layer.texture,
                            clip.target.position,
                            rot,
                        );
                        if n == 0 {
                            append(
                                out,
                                scene.props,
                                EntityBatchTexture::CachedPlayerSkin(WHITE_KEY),
                                clip.target.position,
                                rot,
                            );
                        }
                    }
                }
                continue;
            };
            let resolved = self.skin_cache.get(uuid);
            let slim = resolved.map_or_else(
                || valkyria_assets::skins::is_slim_default_skin(uuid),
                |s| s.is_slim_alex,
            );
            let key = skin_key_from_uuid(uuid);
            let texture = if resolved.is_some() && self.uploaded_skin_keys.contains(&key) {
                EntityBatchTexture::CachedPlayerSkin(key)
            } else if slim {
                EntityBatchTexture::Extra(ExtraEntityTexture::Alex)
            } else {
                EntityBatchTexture::Mob(MobTextureKey::Steve)
            };
            let scene = Scene::player(clip.style, t, slim, local);
            append(out, scene.skin, texture, clip.target.position, rot);
            append(
                out,
                scene.props,
                EntityBatchTexture::CachedPlayerSkin(WHITE_KEY),
                clip.target.position,
                rot,
            );
        }
    }
}

fn append(
    out: &mut Vec<LitEntityBatch>,
    mut mesh: geometry::Mesh,
    tex: EntityBatchTexture,
    origin: Vec3,
    rot: Quat,
) {
    if mesh.indices.is_empty() {
        return;
    }
    for v in &mut mesh.verts {
        v.pos = (origin + rot * Vec3::from(v.pos)).to_array();
        v.normal = (rot * Vec3::from(v.normal)).to_array();
    }
    let fading = mesh.verts.first().is_some_and(|v| v.color[3] < 0.999);
    let mut batch = LitEntityBatch::opaque(tex, mesh.verts, mesh.indices, 15, 15);
    batch.translucent = fading;
    batch.fullbright = true;
    out.push(batch);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::wave3_parity_tests::make_test_session;
    use valkyria_protocol::ServerPacket;
    use valkyria_ui::{details::Field, overlay_state::ModId};
    use valkyria_world::ClientWorld;

    fn target(game: &mut GameSession) {
        game.self_entity_id = 1;
        game.physics.set_position(0., 64., 0.);
        game.entities
            .spawn_player(10, [8; 16], "Example".into(), 0, 64 * 32, 3 * 32, 0, 0);
    }

    #[test]
    fn only_credited_deaths_play_once_and_send_nothing() {
        let (mut game, send, outgoing, _) = make_test_session();
        target(&mut game);
        let mut world = ClientWorld::new();
        let mut cfg = ModConfig::default_for(ModId::KillEffects);
        assert!(!cfg.enabled);
        game.extras.finishers.sync(&cfg);
        game.effect_death(10, Some(1));
        assert!(game.extras.finishers.active.is_empty());
        cfg.enabled = true;
        game.extras.finishers.sync(&cfg);
        game.effect_death(1, Some(1));
        game.effect_death(10, Some(9));
        game.effect_death(10, None);
        game.effect_notice("<Other> Example was slain by TestPlayer", "{}");
        game.effect_notice("Example was slain by TestPlayer2", "{}");
        assert!(game.extras.finishers.active.is_empty());
        send.send(ServerPacket::CombatEvent {
            event: 2,
            raw_tail: vec![10, 0, 0, 0, 1, 2, 123, 125],
        })
        .unwrap();
        game.pump_packets(&mut world);
        assert_eq!(game.extras.finishers.active.len(), 1);
        assert_eq!(game.entities.get(10).unwrap().z, 3.);
        send.send(ServerPacket::DestroyEntities(vec![10])).unwrap();
        game.pump_packets(&mut world);
        game.effect_notice("Example was killed by TestPlayer.", "{}");
        assert_eq!(game.extras.finishers.active.len(), 1);
        let mut batches = Vec::new();
        game.elapsed_secs += 0.7;
        game.draw_finishers(&mut batches);
        assert_eq!(batches.len(), 2);
        game.elapsed_secs += 5.;
        batches.clear();
        game.draw_finishers(&mut batches);
        assert!(batches.is_empty());
        assert!(outgoing.try_recv().is_err());
    }

    #[test]
    fn recent_hit_needs_a_death_signal_and_expires() {
        let (mut game, send, _, _) = make_test_session();
        target(&mut game);
        let mut world = ClientWorld::new();
        let mut cfg = ModConfig::default_for(ModId::KillEffects);
        cfg.enabled = true;
        cfg.set(Field::KillTrigger, 1);
        game.extras.finishers.sync(&cfg);
        game.overlay_combo_target = Some(10);
        game.overlay_last_reach_secs = 0.;
        game.elapsed_secs = 3.1;
        game.effect_death(10, None);
        game.overlay_last_reach_secs = game.elapsed_secs;
        send.send(ServerPacket::EntityStatus {
            entity_id: 10,
            status: 2,
        })
        .unwrap();
        game.pump_packets(&mut world);
        assert!(game.extras.finishers.active.is_empty());
        send.send(ServerPacket::EntityStatus {
            entity_id: 10,
            status: 3,
        })
        .unwrap();
        game.pump_packets(&mut world);
        assert_eq!(game.extras.finishers.active.len(), 1);
        cfg.enabled = false;
        game.extras.finishers.sync(&cfg);
        assert!(game.extras.finishers.active.is_empty());
    }

    #[test]
    fn deferred_notices_respect_identity_and_visibility() {
        for translated in [false, true] {
            let (mut game, send, _, _) = make_test_session();
            target(&mut game);
            let mut cfg = ModConfig::default_for(ModId::KillEffects);
            cfg.enabled = true;
            game.extras.finishers.sync(&cfg);
            game.entities.get_mut(10).unwrap().invisible = true;
            game.effect_death(10, Some(1));
            assert!(game.extras.finishers.active.is_empty());
            game.entities.get_mut(10).unwrap().invisible = false;
            send.send(ServerPacket::DestroyEntities(vec![10])).unwrap();
            game.pump_packets(&mut ClientWorld::new());
            assert!(game.extras.finishers.active.is_empty());
            if translated {
                game.effect_notice("",r#"{"translate":"death.attack.player","with":[{"text":"Example"},"TestPlayer"]}"#);
            } else {
                game.effect_notice(
                    "[VIP] Example was killed by [MVP+] TestPlayer. FINAL KILL!",
                    "{}",
                );
            }
            assert_eq!(game.extras.finishers.active.len(), 1);
        }
    }

    #[test]
    fn directional_props_face_the_observer_without_turning_the_victim() {
        for kind in [9, 12] {
            let (mut game, _, _, _) = make_test_session();
            target(&mut game);
            let mut cfg = ModConfig::default_for(ModId::KillEffects);
            cfg.enabled = true;
            cfg.mode = kind;
            game.extras.finishers.sync(&cfg);
            game.effect_death(10, Some(1));
            let clip = &game.extras.finishers.active[0];
            let origin = clip.target.position;
            let pose = Scene::sample(clip.style, 0., false);
            let mut batches = Vec::new();
            game.draw_finishers(&mut batches);
            // The first box is the head, shared by both arm widths.
            for (v, base) in batches[0].verts.iter().zip(pose.skin.verts).take(24) {
                assert!(Vec3::from(v.pos).distance(origin + Vec3::from(base.pos)) < 0.0001);
            }

            // Viewer starts on the negative Z axis, then strafes during the clip.
            // Props should show their fronts and stay anchored at that first angle.
            game.physics.set_position(4., 64., 0.);
            game.elapsed_secs += 0.38;
            batches.clear();
            game.draw_finishers(&mut batches);
            let preview = Scene::sample(cfg.finisher(), 0.38, false);
            let props = batches.last().unwrap();
            assert!(!props.verts.is_empty());
            assert_eq!(props.verts.len(), preview.props.verts.len());
            for (v, base) in props.verts.iter().zip(preview.props.verts) {
                let expected = origin + Vec3::from(base.pos) * Vec3::new(-1., 1., -1.);
                assert!(Vec3::from(v.pos).distance(expected) < 0.0001);
            }
        }
    }

    #[test]
    fn all_effects_have_bounded_finite_geometry() {
        for kind in Finisher::IDS {
            let style = Finisher {
                kind,
                color: [180, 160, 255],
                duration_ms: 1000,
                size: 85,
                amount: 100,
            };
            for slim in [true, false] {
                for n in 0..=50 {
                    let scene = Scene::sample(style, n as f32 / 50., slim);
                    for mesh in [scene.skin, scene.props] {
                        assert!(mesh.verts.len() < 9000, "mode {kind}, step {n}, {} vertices", mesh.verts.len());
                        assert!(
                            mesh.indices
                                .iter()
                                .all(|i| (*i as usize) < mesh.verts.len())
                        );
                        assert!(
                            mesh.verts
                                .iter()
                                .all(|v| v.pos.iter().all(|x| x.is_finite() && x.abs() < 10.))
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn animal_death_requires_opt_in_and_credit_without_triggering_on_despawn() {
        let (mut game, send, outgoing, _) = make_test_session();
        target(&mut game);
        let mut world = ClientWorld::new();
        let mut cfg = ModConfig::default_for(ModId::KillEffects);
        cfg.enabled = true;
        let mut death = |game: &mut GameSession, id| {
            send.send(ServerPacket::EntityStatus {
                entity_id: id,
                status: 3,
            })
            .unwrap();
            game.pump_packets(&mut world);
        };
        game.entities
            .spawn_mob(30, 90, 0, 64 * 32, 0, 0, 0, 0, 0, 0, 0);
        game.overlay_combo_target = Some(30);
        game.overlay_last_reach_secs = 0.;
        game.extras.finishers.sync(&cfg);
        death(&mut game, 30);
        assert!(game.extras.finishers.active.is_empty());
        cfg.set(valkyria_ui::details::Field::KillAnimals, 1);
        game.extras.finishers.sync(&cfg);
        game.entities
            .spawn_mob(31, 92, 0, 64 * 32, 0, 0, 0, 0, 0, 0, 0);
        game.entities
            .spawn_mob(32, 54, 0, 64 * 32, 0, 0, 0, 0, 0, 0, 0);
        death(&mut game, 31);
        game.overlay_combo_target = Some(32);
        death(&mut game, 32);
        game.overlay_combo_target = Some(31);
        game.elapsed_secs = 3.1;
        death(&mut game, 31);
        assert!(game.extras.finishers.active.is_empty());
        game.overlay_last_reach_secs = 3.;
        game.effect_death(31, Some(12));
        assert!(game.extras.finishers.active.is_empty());
        death(&mut game, 31);
        death(&mut game, 31);
        assert_eq!(game.extras.finishers.active.len(), 1);
        game.entities.destroy_entities(&[31]);
        let mut batches = Vec::new();
        game.draw_finishers(&mut batches);
        assert_eq!(
            batches[0].texture,
            EntityBatchTexture::Mob(MobTextureKey::Cow)
        );
        cfg.set(valkyria_ui::details::Field::KillAnimals, 0);
        game.extras.finishers.sync(&cfg);
        assert!(game.extras.finishers.active.is_empty());
        assert!(outgoing.try_recv().is_err());
    }

    #[test]
    fn animal_layers_are_safe_for_all_effects_including_multi_part_horses() {
        let (mut game, _, _, _) = make_test_session();
        target(&mut game);
        let mut cfg = ModConfig::default_for(ModId::KillEffects);
        cfg.enabled = true;
        cfg.set(valkyria_ui::details::Field::KillAnimals, 1);
        for id in [65, 90, 91, 92, 93, 94, 95, 96, 98, 100, 101] {
            for mode in Finisher::IDS {
                game.elapsed_secs += 6.;
                cfg.mode = mode;
                game.extras.finishers.sync(&cfg);
                game.entities
                    .spawn_mob(40, id, 0, 64 * 32, 0, 0, 0, 0, 0, 0, 0);
                game.effect_death(40, Some(1));
                assert_eq!(game.extras.finishers.active.len(), 1, "{id}");
                game.elapsed_secs += 0.46;
                let mut out = Vec::new();
                game.draw_finishers(&mut out);
                assert!(!out.is_empty());
                assert_ne!(
                    out[0].texture,
                    EntityBatchTexture::Mob(MobTextureKey::Steve)
                );
                for mesh in out {
                    assert!(
                        mesh.indices
                            .iter()
                            .all(|i| (*i as usize) < mesh.verts.len())
                    );
                    assert!(
                        mesh.verts
                            .iter()
                            .all(|v| v.pos.iter().all(|n| n.is_finite()))
                    );
                }
            }
        }
        for id in [30, 50, 51, 54, 63, 97, 99, 120] {
            assert!(!is_animal(&EntityKind::Mob(id)));
        }
    }

    #[test]
    fn short_lifetimes_and_rotating_favorites_are_bounded() {
        let mut cfg=ModConfig::default_for(ModId::KillEffects);
        cfg.enabled=true;
        cfg.effect_favorites=(1<<5)|(1<<26);
        cfg.set(Field::KillShuffle,1);
        let mut effects=Cosmetics::default();
        effects.sync(&cfg);
        let target=|id:i32|Target{
            id,subject:Subject::Player([id as u8;16]),animal:None,height:1.8,
            name:String::new(),position:Vec3::ZERO,yaw:0.,viewer_angle:0.,seen:0.,
        };
        let mut last=None;
        for i in 1..16 {
            let time=i as f64/10.;
            assert!(effects.play(target(i),time,0));
            let clip=effects.active.back().unwrap();
            assert_eq!(clip.style.duration_ms,1000);
            assert!(matches!(clip.style.kind,5|26));
            assert_ne!(last,Some(clip.style.kind));
            last=Some(clip.style.kind);
            assert!(effects.active.len()<=2);
        }
        effects.expire(2.5);
        assert!(effects.active.is_empty());
        cfg.set(Field::KillDuration,4800);
        assert_eq!(cfg.finisher().duration_ms,1500);
        cfg.set(Field::KillDuration,10);
        assert_eq!(cfg.finisher().duration_ms,500);
        cfg.set(Field::KillLimit,1);
        cfg.set(Field::KillSword,6);
        cfg.set(Field::KillAxe,10);
        cfg.set(Field::KillBow,11);
        cfg.set(Field::KillStreak,4);
        cfg.set(Field::KillAnimalStyle,13);
        effects=Cosmetics::default();
        effects.sync(&cfg);
        for (i,held,expected) in [(1,276,5),(2,279,9),(3,276,3),(4,261,10)] {
            assert!(effects.play(target(i),i as f64,held));
            assert_eq!(effects.active.len(),1);
            assert_eq!(effects.active[0].style.kind,expected);
        }
        let mut animal=target(55);
        animal.subject=Subject::Animal(90,55);
        assert!(effects.play(animal,5.,276));
        assert_eq!(effects.active[0].style.kind,12);
    }

    #[test]
    fn all_finishers_fade_and_render_on_animal_models() {
        for kind in Finisher::IDS {
            let style=Finisher{kind,color:[160,128,255],duration_ms:1000,size:85,amount:75};
            let mut shown=false;
            for step in 0..=20 {
                let t=step as f32/20.;
                let scene=Scene::pig(style,t);
                shown|=!scene.props.indices.is_empty();
                for mesh in [&scene.skin,&scene.props] {
                    assert!(mesh.indices.iter().all(|i| (*i as usize)<mesh.verts.len()));
                    assert!(mesh.verts.iter().all(|v|v.pos.iter().all(|n|n.is_finite())));
                    if step==20 {assert!(mesh.verts.iter().all(|v|v.color[3]<0.001));}
                }
            }
            assert!(shown, "missing props for {kind}");
        }
    }

    #[test]
    fn optional_kill_cue_uses_the_local_sound_registry() {
        let Some(path)=std::env::var_os("VALK_KILL_SOUND_FIXTURE") else {return;};
        let (mut game,_,_,_)=make_test_session();
        let count=game.audio.reload_resource_pack_sounds(&[path.into()]);
        assert!(count>=1);
        assert!(game.audio.registry().select_sound("valk.kill",0).is_some());
    }
}
