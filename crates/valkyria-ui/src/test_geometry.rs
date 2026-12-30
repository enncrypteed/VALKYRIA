//! Shared vertex and index checks for screen builders. Each screen keeps
//! its own rules for empty batches, texture coordinates and glint masks.
use crate::{ScreenDrawBatches, ScreenTexture};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Screen {
    Menu,
    Settings,
    Container,
    WorldList,
    Achievements,
    Debug,
}

impl Screen {
    #[track_caller]
    pub(crate) fn check(self, batches: &ScreenDrawBatches) {
        if !matches!(self, Self::Achievements | Self::Debug) {
            assert!(!batches.is_empty(), "expected visible screen geometry");
        }
        for (tex, list) in &batches.batches {
            if self != Self::Debug {
                assert!(!list.is_empty(), "unpruned batch for {tex:?}");
            }
            assert_eq!(list.indices.len() % 6, 0);
            assert_eq!(list.vertices.len(), list.quad_count() * 4);
            for &index in &list.indices {
                assert!((index as usize) < list.vertices.len(), "{tex:?} index {index} out of bounds");
            }
            for (i, vertex) in list.vertices.iter().enumerate() {
                assert!(vertex.pos.into_iter().all(f32::is_finite), "{tex:?} vertex {i} position");
                assert!(vertex.uv.into_iter().all(f32::is_finite), "{tex:?} vertex {i} UV");
                let textured = vertex.uv[0] >= 0.;
                if (self == Self::Settings && textured)
                    || (self == Self::WorldList && *tex == ScreenTexture::OptionsBackground)
                {
                    assert!(vertex.uv.iter().all(|v| (0.0..=1.0).contains(v)), "{tex:?} vertex {i} UV range");
                }
                for (channel, value) in vertex.color.into_iter().enumerate() {
                    let glint = self == Self::Container && textured && channel == 3 && value == -1.;
                    assert!(glint || (0.0..=1.0).contains(&value),
                        "{tex:?} vertex {i} invalid color channel {channel} = {value}");
                }
            }
        }
    }
}
