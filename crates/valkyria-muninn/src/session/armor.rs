//! Equipment slot order, armor textures and the separation between opaque trim
//! and enchanted base layers are shared by all armor poses.
use super::GameSession;
use super::caches::{CachedChestplateArms, CachedLayer, GpuEntityBoxOut, MeshPool};
use glam::Mat4;
use valkyria_entities::living_state::EntityEquipment;
use valkyria_models::armor_layers::{
    ArmorPieceSpec, ArmorTier, ArmorWearerKind, append_armor_layer_box_instances,
    append_player_armor_box_instances_from_limbs, append_player_chestplate_arms_from_mats,
    build_armor_layer_mesh_for_wearer_ex, build_leather_overlay_mesh_for_wearer_ex,
};
use valkyria_models::mobs::player::PlayerLimbMatrices;
use valkyria_models::{EntityVertex, GpuEntityBoxInstance, PlayerAnimState, pack_rgba8_unorm};
use valkyria_render::{EntityBatchTexture, ExtraEntityTexture, LitEntityBatch, entity_box_layers};

pub(super) fn equipped_armor(equipment: &EntityEquipment) -> impl Iterator<Item = ArmorPieceSpec> + '_ {
    (1..=4).filter_map(|slot| {
        let stack = equipment.slots[slot].as_ref()?;
        ArmorPieceSpec::from_item_id(
            stack.item_id.max(0) as u16,
            equipment.slot_leather_dye(slot),
            equipment.slot_glint(slot),
        )
    })
}

impl GpuEntityBoxOut<'_> {
    /// The normal pass emits both layers. Enchanted leather needs a separate
    /// white, unenchanted trim pass so it never picks up the dye or glint.
    pub(super) fn armor_layers(
        &mut self,
        piece: &ArmorPieceSpec,
        mut draw: impl FnMut(&ArmorPieceSpec, u32, Option<u32>, &mut Vec<GpuEntityBoxInstance>),
    ) -> (u32, Option<u32>) {
        let (base, trim) = GameSession::armor_box_layers_for(piece.tier, piece.slot.layer_index());
        if piece.has_glint {
            draw(piece, base, None, self.glint_armor);
            if let Some(texture) = trim {
                let plain = ArmorPieceSpec {
                    leather_dye_rgb: Some(0x00FF_FFFF),
                    has_glint: false,
                    ..*piece
                };
                draw(&plain, texture, None, self.opaque);
            }
        } else {
            draw(piece, base, trim, self.opaque);
        }
        (base, trim)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn worn_armor(
        &mut self,
        piece: &ArmorPieceSpec,
        limbs: Option<&PlayerLimbMatrices>,
        pos: [f32; 3],
        anim: &PlayerAnimState,
        wearer: ArmorWearerKind,
        riding: bool,
        death: f32,
        upside_down_height: Option<f32>,
        overlay: [f32; 4],
        bl: u8,
        sl: u8,
    ) {
        self.armor_layers(piece, |spec, layer, trim, out| {
            if let Some(limbs) = limbs {
                append_player_armor_box_instances_from_limbs(
                    limbs, spec, overlay, bl, sl, layer, trim, 64, out,
                );
            } else {
                append_armor_layer_box_instances(
                    pos,
                    anim,
                    spec,
                    wearer,
                    riding,
                    death,
                    upside_down_height,
                    overlay,
                    bl,
                    sl,
                    layer,
                    trim,
                    64,
                    out,
                );
            }
        });
    }

    pub(super) fn chestplate_arms(
        &mut self,
        arms: CachedChestplateArms,
        right: Mat4,
        left: Mat4,
        bl: u8,
        sl: u8,
    ) {
        let draw = |color, layer, trim, out: &mut Vec<GpuEntityBoxInstance>| {
            append_player_chestplate_arms_from_mats(
                right,
                left,
                color,
                arms.overlay_u32,
                bl,
                sl,
                layer,
                trim,
                64,
                out,
            );
        };
        if arms.has_glint {
            draw(arms.color_u32, arms.tex_layer, None, self.glint_armor);
            if let Some(texture) = arms.leather_overlay_layer {
                draw(pack_rgba8_unorm([1.; 4]), texture, None, self.opaque);
            }
        } else {
            draw(
                arms.color_u32,
                arms.tex_layer,
                arms.leather_overlay_layer,
                self.opaque,
            );
        }
    }
}

impl GameSession {
    /// The inventory preview and third-person view use the same local equipment.
    pub(super) fn local_armor(&self) -> impl Iterator<Item = ArmorPieceSpec> + '_ {
        self.inventory.slots.iter().skip(5).take(4).flatten().filter_map(|stack| {
            ArmorPieceSpec::from_item_id(
                stack.item_id.max(0) as u16,
                super::render_items::leather_dye_rgb(stack),
                crate::item_icons::stack_has_glint(stack),
            )
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn push_armor_piece_batch(
        p: [f32; 3],
        anim: &PlayerAnimState,
        spec: &ArmorPieceSpec,
        wearer: ArmorWearerKind,
        is_riding: bool,
        death_time: f32,
        bl: u8,
        sl: u8,
        overlay: [f32; 4],
        allow_merge: bool,
        recycled_bufs: &mut Option<&mut Vec<(Vec<EntityVertex>, Vec<u32>)>>,
        entity_batches: &mut Vec<LitEntityBatch>,
    ) {
        Self::armor_meshes(
            spec,
            bl,
            sl,
            overlay,
            allow_merge,
            recycled_bufs,
            entity_batches,
            |trim, verts, indices| {
                if trim {
                    build_leather_overlay_mesh_for_wearer_ex(
                        p,
                        anim,
                        spec.slot,
                        spec.has_glint,
                        wearer,
                        is_riding,
                        death_time,
                        verts,
                        indices,
                    );
                } else {
                    build_armor_layer_mesh_for_wearer_ex(
                        p, anim, spec, wearer, is_riding, death_time, verts, indices,
                    );
                }
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn armor_meshes(
        spec: &ArmorPieceSpec,
        bl: u8,
        sl: u8,
        overlay: [f32; 4],
        allow_merge: bool,
        recycled_bufs: &mut Option<&mut Vec<(Vec<EntityVertex>, Vec<u32>)>>,
        batches: &mut Vec<LitEntityBatch>,
        mut build: impl FnMut(bool, &mut Vec<EntityVertex>, &mut Vec<u32>),
    ) {
        let layer = spec.slot.layer_index();
        let base = Self::armor_texture_for(spec.tier, layer);
        let trim = (spec.tier == ArmorTier::Leather).then_some(if layer == 2 {
            ExtraEntityTexture::ArmorLeather2Overlay
        } else {
            ExtraEntityTexture::ArmorLeather1Overlay
        });
        for (is_trim, texture) in std::iter::once((false, base)).chain(trim.map(|tex| (true, tex))) {
            let (mut verts, mut indices) = recycled_bufs.take_mesh(96, 144);
            build(is_trim, &mut verts, &mut indices);
            if !verts.is_empty() {
                let tex = EntityBatchTexture::Extra(texture);
                let enchanted = !is_trim && spec.has_glint;
                if !allow_merge || overlay != [0.; 4] {
                    batches.push(
                        LitEntityBatch::opaque(tex, verts, indices, bl, sl)
                            .with_overlay_color(overlay)
                            .with_enchanted(enchanted),
                    );
                    continue;
                }
                CachedLayer::new(tex, bl, sl)
                    .enchanted(enchanted)
                    .append(batches, recycled_bufs, &verts, &indices);
            }
            recycled_bufs.recycle_mesh(verts, indices);
        }
    }

    fn armor_texture_for(tier: ArmorTier, layer: u8) -> ExtraEntityTexture {
        match (tier, layer) {
            (ArmorTier::Leather, 2) => ExtraEntityTexture::ArmorLeather2,
            (ArmorTier::Leather, _) => ExtraEntityTexture::ArmorLeather1,
            (ArmorTier::Chainmail, 2) => ExtraEntityTexture::ArmorChain2,
            (ArmorTier::Chainmail, _) => ExtraEntityTexture::ArmorChain1,
            (ArmorTier::Iron, 2) => ExtraEntityTexture::ArmorIron2,
            (ArmorTier::Iron, _) => ExtraEntityTexture::ArmorIron1,
            (ArmorTier::Diamond, 2) => ExtraEntityTexture::ArmorDiamond2,
            (ArmorTier::Diamond, _) => ExtraEntityTexture::ArmorDiamond1,
            (ArmorTier::Gold, 2) => ExtraEntityTexture::ArmorGold2,
            (ArmorTier::Gold, _) => ExtraEntityTexture::ArmorGold1,
        }
    }

    #[inline]
    const fn armor_box_layers_for(tier: ArmorTier, layer: u8) -> (u32, Option<u32>) {
        match (tier, layer) {
            (ArmorTier::Leather, 2) => (
                entity_box_layers::ARMOR_LEATHER_2,
                Some(entity_box_layers::ARMOR_LEATHER_2_OVERLAY),
            ),
            (ArmorTier::Leather, _) => (
                entity_box_layers::ARMOR_LEATHER_1,
                Some(entity_box_layers::ARMOR_LEATHER_1_OVERLAY),
            ),
            (ArmorTier::Chainmail, 2) => (entity_box_layers::ARMOR_CHAIN_2, None),
            (ArmorTier::Chainmail, _) => (entity_box_layers::ARMOR_CHAIN_1, None),
            (ArmorTier::Iron, 2) => (entity_box_layers::ARMOR_IRON_2, None),
            (ArmorTier::Iron, _) => (entity_box_layers::ARMOR_IRON_1, None),
            (ArmorTier::Gold, 2) => (entity_box_layers::ARMOR_GOLD_2, None),
            (ArmorTier::Gold, _) => (entity_box_layers::ARMOR_GOLD_1, None),
            (ArmorTier::Diamond, 2) => (entity_box_layers::ARMOR_DIAMOND_2, None),
            (ArmorTier::Diamond, _) => (entity_box_layers::ARMOR_DIAMOND_1, None),
        }
    }
}
