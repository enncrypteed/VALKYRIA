//! Resolve player label overlaps after interpolation, visibility and opacity.
//! This pass must never write the dimmed opacity back into the LOS cache.
use crate::session::CachedNametagSlotKey;
use glam::Vec3;
use valkyria_entities::{EntityKind, EntityStore};

#[derive(Clone, Copy, PartialEq)]
pub(in crate::session) struct View {
    pub eye: [f32; 3],
    pub angles: [f32; 2],
    pub target: Option<i32>,
}

struct Player {
    slot: usize,
    id: i32,
    width: f32,
}

struct Label {
    secondary: bool,
    z: f32,
    slot: usize,
    x: f32,
    y: f32,
    width: f32,
}

#[derive(Default)]
pub(in crate::session) struct TagOverlap {
    roster: Option<(u64, u64)>,
    players: Vec<Player>,
    view: Option<View>,
    original: Vec<[f32; 4]>,
    dimmed: Vec<usize>,
    labels: Vec<Label>,
    kept: Vec<[f32; 4]>,
}

impl TagOverlap {
    pub(in crate::session) fn apply(
        &mut self,
        entities: &EntityStore,
        slots: &[CachedNametagSlotKey],
        mesh_version: u64,
        view: View,
        anchors: &mut [[f32; 4]],
    ) {
        // The mesh identifies slot order and text. A respawn can reuse an ID
        // for a different entity kind while retaining the same displayed text.
        let roster = (mesh_version, entities.nametag_version());
        if self.roster != Some(roster) {
            self.players.clear();
            for (slot, tag) in slots.iter().enumerate() {
                if entities
                    .get(tag.entity_id)
                    .is_some_and(|e| matches!(e.kind, EntityKind::Player { .. }))
                {
                    self.players.push(Player {
                        slot,
                        id: tag.entity_id,
                        width: tag.base_text.chars().count().clamp(3, 20) as f32 * 0.075,
                    });
                }
            }
            self.roster = Some(roster);
            self.view = None;
        }
        if self.players.len() < 2 {
            return;
        }
        // Movement, sneaking and block edits can all change the anchors
        // between ticks. Reuse decisions only for identical input geometry.
        if self.view != Some(view) || self.original.as_slice() != &*anchors {
            self.original.clear();
            self.original.extend_from_slice(anchors);
            self.view = Some(view);
            self.project(view);
        }
        for &slot in &self.dimmed {
            anchors[slot][3] = 0.22;
        }
    }

    fn project(&mut self, view: View) {
        let [yaw, pitch] = view.angles;
        let (yaw, pitch) = valkyria_render::mc_yaw_pitch_to_camera(yaw, pitch);
        let dir = Vec3::new(yaw.cos() * pitch.cos(), pitch.sin(), yaw.sin() * pitch.cos());
        let right = dir.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(dir);
        let eye = Vec3::from_array(view.eye);
        self.labels.clear();
        for player in &self.players {
            let [x, y, z, alpha] = self.original[player.slot];
            if alpha < 0.99 {
                continue;
            }
            let delta = Vec3::new(x, y, z) - eye;
            let z = delta.dot(dir);
            if z <= 0.1 {
                continue;
            }
            self.labels.push(Label {
                secondary: view.target != Some(player.id),
                z,
                slot: player.slot,
                x: delta.dot(right) / z,
                y: delta.dot(up) / z,
                width: player.width / z,
            });
        }
        self.labels
            .sort_unstable_by(|a, b| a.secondary.cmp(&b.secondary).then(a.z.total_cmp(&b.z)));
        self.kept.clear();
        self.dimmed.clear();
        for label in &self.labels {
            if self.kept.iter().any(|&[x, y, width, height]| {
                (label.x - x).abs() < (label.width + width) * 0.75 && (label.y - y).abs() < height
            }) {
                self.dimmed.push(label.slot);
            } else if self.kept.len() < 96 {
                self.kept.push([label.x, label.y, label.width, 0.22 / label.z]);
            }
        }
    }
}

#[test]
fn overlap_reuse_tracks_view_target_visibility_motion_and_respawns() {
    let mut entities = EntityStore::new();
    let mut slots = [7, 9].map(|id| {
        let name = format!("Guest{id}");
        entities.spawn_player(id, [id as u8; 16], name.clone(), 0, 0, 0, 0, 0);
        CachedNametagSlotKey {
            entity_id: id,
            base_text: name,
            prefix: None,
            suffix: None,
            below_name: None,
            los_cache: None,
            label_off: [0.; 3],
            is_sneaking: false,
            within_10m: false,
        }
    });
    let front = [0., 0., 10., 1.];
    let rear = [0., 0., 20., 1.];
    let view = View {
        eye: [0.; 3],
        angles: [0.; 2],
        target: None,
    };
    let mut overlaps = TagOverlap::default();
    let mut draw = |entities: &EntityStore, slots: &[CachedNametagSlotKey], version, view, second| {
        let mut anchors = [front, second];
        overlaps.apply(entities, slots, version, view, &mut anchors);
        anchors.map(|anchor| anchor[3])
    };
    for _ in 0..2 {
        assert_eq!(draw(&entities, &slots, 1, view, rear), [1., 0.22]);
    }
    let focus = View {
        target: Some(9),
        ..view
    };
    assert_eq!(draw(&entities, &slots, 1, focus, rear), [0.22, 1.]);
    let behind = View {
        angles: [180., 0.],
        ..focus
    };
    assert_eq!(draw(&entities, &slots, 1, behind, rear), [1., 1.]);
    let shifted = View {
        eye: [5., 0., 0.],
        ..view
    };
    assert_eq!(draw(&entities, &slots, 1, shifted, rear), [1., 1.]);
    let hidden = [0., 0., 20., 32. / 255.];
    assert_eq!(draw(&entities, &slots, 1, view, hidden), [1., 32. / 255.]);
    let moved = [1.5, 0., 20., 1.];
    assert_eq!(draw(&entities, &slots, 1, view, moved), [1., 1.]);
    slots[1].base_text = "LongerPlayerName".into();
    assert_eq!(draw(&entities, &slots, 2, view, moved), [1., 0.22]);
    entities.destroy_entities(&[9]);
    assert_eq!(draw(&entities, &slots, 2, view, moved), [1., 1.]);
}
