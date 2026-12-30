//! Resolve one chest model per pair for the retained and animated paths.
use super::{
    BlockPos, EntityBatchTexture, ExtraEntityTexture, GameSession, TileEntityData, TileEntityStore,
    chest_tile_entity_texture, entity_box_layers,
};

pub(super) struct Chest {
    pub facing: u8,
    pub other: Option<BlockPos>,
    pub texture: EntityBatchTexture,
    pub layer: u32,
    pub lid: f32,
    pub moving: bool,
    ender: bool,
}

impl Chest {
    pub fn resolve(
        store: &TileEntityStore,
        pos: BlockPos,
        tile: &TileEntityData,
        meta: u8,
        christmas: bool,
        partial_ticks: f32,
    ) -> Option<Self> {
        let interpolate = |previous: f32, current: f32| previous + (current - previous) * partial_ticks;
        let (trapped, previous, current) = match *tile {
            TileEntityData::EnderChest {
                prev_lid_angle,
                lid_angle,
                ..
            } => {
                return Some(Self {
                    facing: if (2..=5).contains(&meta) { meta } else { 3 },
                    other: None,
                    texture: EntityBatchTexture::Extra(ExtraEntityTexture::ChestEnder),
                    layer: entity_box_layers::CHEST_ENDER,
                    lid: interpolate(prev_lid_angle, lid_angle),
                    moving: prev_lid_angle != 0.0 || lid_angle != 0.0,
                    ender: true,
                });
            }
            TileEntityData::Chest {
                is_trapped,
                prev_lid_angle,
                lid_angle,
                ..
            } => (is_trapped, prev_lid_angle, lid_angle),
            _ => return None,
        };
        let neighbor = |dx, dz| {
            let at = BlockPos::new(pos.x + dx, pos.y, pos.z + dz);
            match store.get(at) {
                Some(TileEntityData::Chest {
                    is_trapped,
                    prev_lid_angle,
                    lid_angle,
                    ..
                }) if *is_trapped == trapped => Some((at, *prev_lid_angle, *lid_angle)),
                _ => None,
            }
        };
        // The west or north half owns the double model.
        if neighbor(-1, 0).is_some() || neighbor(0, -1).is_some() {
            return None;
        }
        let east = neighbor(1, 0);
        let south = neighbor(0, 1);
        let facing = match meta {
            2..=5 => meta,
            _ if south.is_some() => 5,
            _ => 3,
        };
        let mut lid = interpolate(previous, current);
        let other = east.or(south).map(|(at, prev, now)| {
            lid = lid.max(interpolate(prev, now));
            at
        });
        // A closed interpolated lid can still start moving on the next frame.
        let moving = previous != 0.0
            || current != 0.0
            || [east, south]
                .into_iter()
                .flatten()
                .any(|(_, prev, now)| prev != 0.0 || now != 0.0);
        Some(Self {
            facing,
            other,
            texture: chest_tile_entity_texture(other.is_some(), trapped, christmas),
            layer: GameSession::single_chest_box_layer(trapped, christmas),
            lid,
            moving,
            ender: false,
        })
    }

    pub fn mesh_key(&self) -> (u64, u64) {
        if self.ender {
            (2, u64::from(self.facing))
        } else {
            (1, (u64::from(self.facing) << 1) | u64::from(self.other.is_some()))
        }
    }

    pub fn box_key(&self, block_light: u8, sky_light: u8) -> (u64, u64) {
        let light = (u64::from(block_light) << 4) | u64::from(sky_light);
        if self.ender {
            (11, (u64::from(self.facing) << 8) | light)
        } else {
            (
                10,
                (u64::from(self.facing) << 24) | (u64::from(self.layer) << 8) | light,
            )
        }
    }
}

#[test]
fn double_chest_uses_one_owner_and_either_lid() {
    let a = BlockPos::new(-1, 64, 15);
    let b = BlockPos::new(-1, 64, 16);
    let chest = |is_trapped, lid_angle| TileEntityData::Chest {
        is_trapped,
        lid_angle,
        prev_lid_angle: 0.0,
        num_players_using: 0,
    };
    let mut store = TileEntityStore::new();
    store.insert(a, chest(false, 0.0));
    store.insert(b, chest(false, 1.0));
    let resolve =
        |store: &TileEntityStore, pos, t| Chest::resolve(store, pos, store.get(pos).unwrap(), 0, false, t);
    let owner = resolve(&store, a, 0.0).unwrap();
    assert_eq!((owner.other, owner.facing, owner.lid), (Some(b), 5, 0.0));
    assert!(owner.moving);
    assert_eq!(resolve(&store, a, 0.25).unwrap().lid, 0.25);
    assert!(resolve(&store, b, 0.25).is_none());
    store.insert(b, chest(true, 1.0));
    let single = resolve(&store, a, 0.25).unwrap();
    assert_eq!((single.other, single.facing, single.moving), (None, 3, false));
    assert_eq!(resolve(&store, b, 0.25).unwrap().lid, 0.25);
}
