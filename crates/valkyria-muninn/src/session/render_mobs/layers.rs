//! Pose accessory meshes in the same model space as their wearer.
use super::{
    EntityBatchTexture, EntityVertex, ExtraEntityTexture, HorseVisualFlags, LitEntityBatch,
    PlayerAnimState, apply_upside_down_transform,
};
use valkyria_models::extra_mobs::{build_horse_armor_mesh, build_horse_markings_mesh};

pub(in crate::session) enum Layer {
    Opaque([f32; 4]),
    Translucent([f32; 4]),
    Glow,
}

pub(in crate::session) struct MobLayers {
    pub position: [f32; 3],
    pub flip_height: Option<f32>,
    pub yaw: f32,
    pub light: [u8; 2],
    pub preview: bool,
}

impl MobLayers {
    pub(super) fn draw(
        &self,
        batches: &mut Vec<LitEntityBatch>,
        texture: ExtraEntityTexture,
        layer: Layer,
        build: impl FnOnce(&mut Vec<EntityVertex>, &mut Vec<u32>),
    ) {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        build(&mut vertices, &mut indices);
        if let Some(height) = self.flip_height {
            apply_upside_down_transform(&mut vertices, self.position, height, self.yaw);
        }
        if vertices.is_empty() || (self.preview && indices.is_empty()) {
            return;
        }
        let texture = EntityBatchTexture::Extra(texture);
        let [bl, sl] = self.light;
        let batch = match layer {
            Layer::Opaque(overlay) => {
                LitEntityBatch::opaque(texture, vertices, indices, bl, sl).with_overlay_color(overlay)
            }
            Layer::Translucent(overlay) => {
                LitEntityBatch::translucent(texture, vertices, indices, bl, sl, false)
                    .with_overlay_color(overlay)
            }
            Layer::Glow => {
                LitEntityBatch::translucent(texture, vertices, indices, 15, 15, true).with_additive(true)
            }
        };
        batches.push(batch);
    }

    pub(in crate::session) fn horse_equipment(
        &self,
        batches: &mut Vec<LitEntityBatch>,
        anim: &PlayerAnimState,
        flags: &HorseVisualFlags,
        markings: u8,
        armor: u8,
        overlay: [f32; 4],
    ) {
        if flags.horse_type != 0 {
            return;
        }
        let pattern = match markings {
            1 => Some(ExtraEntityTexture::HorseMarkingsWhite),
            2 => Some(ExtraEntityTexture::HorseMarkingsWhitefield),
            3 => Some(ExtraEntityTexture::HorseMarkingsWhitedots),
            4 => Some(ExtraEntityTexture::HorseMarkingsBlackdots),
            _ => None,
        };
        if let Some(texture) = pattern {
            self.draw(batches, texture, Layer::Translucent(overlay), |v, i| {
                build_horse_markings_mesh(self.position, anim, flags, v, i);
            });
        }
        let texture = match armor {
            1 => ExtraEntityTexture::HorseArmorIron,
            2 => ExtraEntityTexture::HorseArmorGold,
            3 => ExtraEntityTexture::HorseArmorDiamond,
            _ => return,
        };
        self.draw(batches, texture, Layer::Opaque(overlay), |v, i| {
            build_horse_armor_mesh(self.position, anim, flags, v, i);
        });
    }
}

pub(in crate::session) fn horse_coat(horse_type: u8, coat: u8) -> ExtraEntityTexture {
    match horse_type {
        1 => ExtraEntityTexture::HorseDonkey,
        2 => ExtraEntityTexture::HorseMule,
        3 => ExtraEntityTexture::HorseZombie,
        4 => ExtraEntityTexture::HorseSkeleton,
        _ => match coat {
            0 => ExtraEntityTexture::HorseWhite,
            1 => ExtraEntityTexture::HorseCreamy,
            2 => ExtraEntityTexture::HorseChestnut,
            4 => ExtraEntityTexture::HorseBlack,
            5 => ExtraEntityTexture::HorseGray,
            6 => ExtraEntityTexture::HorseDarkBrown,
            _ => ExtraEntityTexture::HorseBrown,
        },
    }
}
