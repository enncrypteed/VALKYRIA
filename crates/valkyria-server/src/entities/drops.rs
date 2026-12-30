//! Item creation for block drops, loot, containers and player throws.
//! The velocity source varies. Packet order and stored entity state are shared.

use crate::*;
use valkyria_nbt::ItemStack;
use valkyria_physics::entity_physics::{ITEM_DEFAULT_PICKUP_DELAY, ITEM_PLAYER_THROW_PICKUP_DELAY};
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub(crate) struct DropSite {
    dimension: i32,
    position: [f64; 3],
    pickup_delay: u16,
}

impl DropSite {
    pub(crate) fn at(dimension: i32, position: [f64; 3]) -> Self {
        Self {
            dimension,
            position,
            pickup_delay: ITEM_DEFAULT_PICKUP_DELAY as u16,
        }
    }

    pub(crate) fn block(dimension: i32, pos: BlockPos) -> Self {
        Self::at(dimension, [pos.x, pos.y, pos.z].map(|v| f64::from(v) + 0.5))
    }

    pub(crate) fn with_delay(self, pickup_delay: u16) -> Self {
        Self { pickup_delay, ..self }
    }

    pub(crate) fn scatter(
        self,
        stack: ItemStack,
        world: &mut ServerWorld,
        players: &HashMap<u64, ConnectedPlayer>,
        next_id: &mut i32,
    ) {
        // Empty drops must not consume the next two random draws.
        if stack.count == 0 || stack.item_id <= 0 {
            return;
        }
        let mut horizontal =
            || (world.rng.next_double() * 0.20000000298023224 - 0.10000000149011612) as f32 as f64;
        let velocity = [horizontal(), 0.20000000298023224, horizontal()];
        self.emit(stack, velocity, world, players, next_id);
    }

    pub(crate) fn launch(
        self,
        stack: ItemStack,
        velocity: [f64; 3],
        world: &mut ServerWorld,
        players: &HashMap<u64, ConnectedPlayer>,
        next_id: &mut i32,
    ) {
        if stack.count > 0 && stack.item_id > 0 {
            self.emit(stack, velocity, world, players, next_id);
        }
    }

    fn emit(
        self,
        stack: ItemStack,
        [vx, vy, vz]: [f64; 3],
        world: &mut ServerWorld,
        players: &HashMap<u64, ConnectedPlayer>,
        next_id: &mut i32,
    ) -> i32 {
        let entity_id = *next_id;
        *next_id += 1;
        let Self {
            dimension,
            position: [x, y, z],
            pickup_delay,
        } = self;
        let spawn = pkt_spawn_object(entity_id, 2, x, y, z, 0.0, 0.0, 1, vx, vy, vz);
        broadcast_dim(players, dimension, &spawn);
        broadcast_dim(players, dimension, &pkt_entity_metadata_item(entity_id, &stack));
        broadcast_dim(players, dimension, &pkt_entity_velocity(entity_id, vx, vy, vz));
        world.dropped_items.push(DroppedItem {
            entity_id,
            dimension,
            stack,
            x,
            y,
            z,
            vx,
            vy,
            vz,
            pickup_delay,
            health: 5,
            age_ticks: 0,
        });
        entity_id
    }
}

pub(crate) fn spawn_dropped_item_from_player(
    conn_id: u64,
    stack: ItemStack,
    world: &mut ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
    next_entity_id: &mut i32,
) {
    let Some(player) = players.get(&conn_id) else {
        return;
    };
    let (dx, dy, dz) = look_direction(player.yaw, player.pitch);
    let position = [player.x, player.y + player.eye_height() - 0.3, player.z];
    let velocity = [dx * 0.3, dy * 0.3 + 0.1, dz * 0.3];
    let entity_id = DropSite::at(player.dimension, position)
        .with_delay(ITEM_PLAYER_THROW_PICKUP_DELAY as u16)
        .emit(stack, velocity, world, players, next_entity_id);
    world
        .dropped_item_throwers
        .insert(entity_id, player.username.clone());
}

/// `InventoryHelper.spawnItemStack` (`InventoryHelper.java:31-54`):
/// scatters a container slot's contents within `[0.1, 0.9]` of the block origin, splitting stacks
/// into random `10..=30` chunks with Gaussian scatter velocity `(g*0.05, g*0.05 + 0.2, g*0.05)`.
pub(crate) fn spawn_inventory_helper_stack_in_dim(
    dimension: i32,
    pos: BlockPos,
    mut stack: ItemStack,
    world: &mut ServerWorld,
    players: &HashMap<u64, ConnectedPlayer>,
    next_entity_id: &mut i32,
) {
    if stack.count == 0 || stack.item_id <= 0 {
        return;
    }
    let dx = f64::from(world.rng.next_float() * 0.8 + 0.1);
    let dy = f64::from(world.rng.next_float() * 0.8 + 0.1);
    let dz = f64::from(world.rng.next_float() * 0.8 + 0.1);
    let sx = f64::from(pos.x) + dx;
    let sy = f64::from(pos.y) + dy;
    let sz = f64::from(pos.z) + dz;

    while stack.count > 0 {
        let chunk_count = ((world.rng.next_int(21) + 10) as u8).min(stack.count);
        stack.count = stack.count.saturating_sub(chunk_count);

        let mut chunk = stack.clone();
        chunk.count = chunk_count;

        let vx = next_gaussian(&mut world.rng) * 0.05;
        let vy = next_gaussian(&mut world.rng) * 0.05 + 0.2;
        let vz = next_gaussian(&mut world.rng) * 0.05;

        DropSite::at(dimension, [sx, sy, sz]).launch(
            chunk,
            [vx, vy, vz],
            world,
            players,
            next_entity_id,
        );
    }
}
