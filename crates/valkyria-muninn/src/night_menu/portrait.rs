//! Hit testing uses the last visible pose, even if the player is moving.
use super::model;
use glam::{Mat3, Vec2, Vec3, vec2};
use valkyria_render::LitEntityBatch;
use valkyria_ui::ScaledResolution;

#[derive(Default)]
pub(super) struct Portrait {
    positions: Vec<[f32; 3]>,
    indices: Vec<u32>,
    eye: Vec3,
    pitch: f32,
    yaw: f32,
    center: Vec2,
}

impl Portrait {
    pub fn clear(&mut self) {
        self.positions.clear();
        self.indices.clear();
    }

    // Keep the indexed positions so only clicks pay for projection and triangle filtering.
    pub fn capture(&mut self, actor: &LitEntityBatch, view: &model::View, res: ScaledResolution) {
        self.clear();
        self.positions.extend(actor.verts.iter().map(|vertex| vertex.pos));
        self.indices.extend_from_slice(&actor.indices);
        self.eye = view.eye;
        self.pitch = view.pitch;
        self.yaw = view.yaw;
        self.center = vec2(res.display_width as f32, res.display_height as f32) * 0.5;
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        if self.indices.is_empty() {
            return false;
        }
        let rotation = Mat3::from_rotation_x(self.pitch.to_radians())
            * Mat3::from_rotation_y((self.yaw - 180.).to_radians());
        let focal = self.center.y / (model::FOV.to_radians() * 0.5).tan();
        let project = |i: u32| {
            let p = rotation * (Vec3::from_array(self.positions[i as usize]) - self.eye);
            self.center + vec2(-p.x, p.y) * (focal / p.z)
        };
        let p = vec2(x, y);
        self.indices.chunks_exact(3).any(|face| {
            let [a, b, c] = [face[0], face[1], face[2]].map(project);
            if (b - a).perp_dot(c - a).abs() <= 0.01 {
                return false;
            }
            let sides = [(b - a).perp_dot(p - a), (c - b).perp_dot(p - b), (a - c).perp_dot(p - c)];
            sides.iter().all(|&d| d >= 0.) || sides.iter().all(|&d| d <= 0.)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::night_menu::Scene;

    #[test]
    fn click_uses_the_last_visible_mesh_and_rejects_empty_or_degenerate_faces() {
        let mut portrait = Portrait::default();
        for (w, h) in [(640, 480), (1280, 720), (2560, 1440)] {
            let res = ScaledResolution::new(w, h, 2, false);
            let pose = model::Pose::new(res, 1., [0., 0.], Scene::Castle);
            let view = pose.view(res, 1.);
            let mut actor = pose.draw(&view, false, 127);
            portrait.capture(&actor, &view, res);
            let torso = vec2(pose.x, pose.foot - pose.scale * 16.);
            assert!(portrait.contains(torso.x, torso.y));
            assert!(!portrait.contains(0., 0.));
            actor.indices.clear();
            actor.indices.extend_from_slice(&[0, 0, 0]);
            assert!(portrait.contains(torso.x, torso.y));
            portrait.capture(&actor, &view, res);
            assert!(!portrait.contains(torso.x, torso.y));
            portrait.clear();
            assert!(!portrait.contains(torso.x, torso.y));
        }
    }
}
