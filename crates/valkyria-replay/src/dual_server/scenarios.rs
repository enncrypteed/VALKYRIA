//! Deterministic action streams, grouped by the behavior under test.
use super::{ClientPacket, ItemStack};
use valkyria_core::BlockPos;
use valkyria_nbt::NbtCompound;
use valkyria_protocol::write_string;
use serde::{Deserialize, Serialize};

mod containers;
mod mechanics;
mod redstone;
mod standard;
mod survival;
mod vehicles;

pub use containers::containers_lockstep_actions;
pub use mechanics::deep_mechanics_lockstep_actions;
pub use redstone::redstone_world_lockstep_actions;
pub use standard::standard_gameplay_lockstep_actions;
pub use survival::survival_lockstep_actions;
pub use vehicles::entities_vehicles_lockstep_actions;

/// Built-in dual-server lockstep scenarios selectable via `--scenario <name>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LockstepScenario {
    Standard,
    Survival,
    Containers,
    EntitiesVehicles,
    RedstoneWorld,
    DeepMechanics,
}

impl LockstepScenario {
    /// All 6 scenarios executed sequentially by `--scenario all`.
    pub const ALL: [Self; 6] = [
        Self::Standard,
        Self::Survival,
        Self::Containers,
        Self::EntitiesVehicles,
        Self::RedstoneWorld,
        Self::DeepMechanics,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Survival => "survival",
            Self::Containers => "containers",
            Self::EntitiesVehicles => "entities-vehicles",
            Self::RedstoneWorld => "redstone-world",
            Self::DeepMechanics => "deep-mechanics",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "standard" => Some(Self::Standard),
            "survival" => Some(Self::Survival),
            "containers" => Some(Self::Containers),
            "entities-vehicles" | "entities_vehicles" => Some(Self::EntitiesVehicles),
            "redstone-world" | "redstone_world" => Some(Self::RedstoneWorld),
            "deep-mechanics" | "deep_mechanics" => Some(Self::DeepMechanics),
            _ => None,
        }
    }

    pub fn actions(self) -> Vec<LockstepAction> {
        match self {
            Self::Standard => standard_gameplay_lockstep_actions(),
            Self::Survival => survival_lockstep_actions(),
            Self::Containers => containers_lockstep_actions(),
            Self::EntitiesVehicles => entities_vehicles_lockstep_actions(),
            Self::RedstoneWorld => redstone_world_lockstep_actions(),
            Self::DeepMechanics => deep_mechanics_lockstep_actions(),
        }
    }
}

/// Per-scenario pass/fail summary entry inside [`MultiScenarioLockstepReport`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioRunResult {
    pub scenario: String,
    pub passed: bool,
    pub diff_count: usize,
    pub mismatches: Vec<String>,
    pub notes: Vec<String>,
}

/// Aggregate multi-scenario lockstep report produced by `--scenario all`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiScenarioLockstepReport {
    pub scenarios: Vec<ScenarioRunResult>,
    pub total_scenarios: usize,
    pub passed_scenarios: usize,
    pub failed_scenarios: usize,
    pub total_diffs: usize,
}

impl MultiScenarioLockstepReport {
    pub fn from_results(scenarios: Vec<ScenarioRunResult>) -> Self {
        let total_scenarios = scenarios.len();
        let passed_scenarios = scenarios.iter().filter(|r| r.passed).count();
        let failed_scenarios = total_scenarios - passed_scenarios;
        let total_diffs = scenarios.iter().map(|r| r.diff_count).sum();
        Self {
            scenarios,
            total_scenarios,
            passed_scenarios,
            failed_scenarios,
            total_diffs,
        }
    }

    pub fn is_clean(&self) -> bool {
        self.failed_scenarios == 0 && self.total_diffs == 0
    }
}

/// A deterministic C2S action step sent to both servers in lockstep.
#[derive(Debug, Clone)]
pub enum LockstepAction {
    /// Raw absolute `ClientPacket`.
    Packet(ClientPacket),
    /// Advance `n` server ticks (50ms each on live vanilla server).
    StepTicks(u32),
    /// Confirm/move relative to each server's initial `S08` spawn position `(sx + dx, sy + dy, sz + dz)`.
    MoveRelative {
        dx: f64,
        dy: f64,
        dz: f64,
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    },
    /// Place a block against `(floor(sx) + dx, floor(sy) + dy, floor(sz) + dz)` face `face`.
    PlaceBlockRelative {
        dx: i32,
        dy: i32,
        dz: i32,
        face: i8,
        held_item: Option<ItemStack>,
    },
    /// Dig/break `(floor(sx) + dx, floor(sy) + dy, floor(sz) + dz)` with `C07` status & face.
    DigBlockRelative {
        status: i8,
        dx: i32,
        dy: i32,
        dz: i32,
        face: i8,
    },
    /// Run `/setblock <bx+dx> <by+dy> <bz+dz> <block>` relative to initial spawn block.
    SetBlockRelative {
        dx: i32,
        dy: i32,
        dz: i32,
        block: String,
    },
    /// Run `/summon <entity> <sx+dx> <sy+dy> <sz+dz> [nbt]` relative to initial spawn position.
    SummonRelative {
        entity: String,
        dx: f64,
        dy: f64,
        dz: f64,
        nbt: Option<String>,
    },
    /// Send `C02 UseEntity` targeting the most recently spawned mob (optionally matching `mob_type`).
    /// `action`: `0` = Interact, `1` = Attack.
    UseLastSpawnedMob { mob_type: Option<u8>, action: i32 },
    /// Send `C02 UseEntity` targeting the most recently spawned object (optionally matching `obj_type`).
    /// `action`: `0` = Interact, `1` = Attack.
    UseLastSpawnedObject { obj_type: Option<u8>, action: i32 },
    /// Send `C0E ClickWindow` targeting the currently active container window (`S2D OpenWindow`).
    ClickOpenWindow {
        slot: i16,
        button: i8,
        action_number: i16,
        mode: i8,
        clicked_item: Option<ItemStack>,
    },
    /// Send `C0D CloseWindow` targeting the currently active container window.
    CloseOpenWindow,
    /// Send `C11 EnchantItem` targeting the currently active enchanting table window.
    EnchantOpenWindow { enchantment: i8 },
    /// Send `C12 UpdateSign` targeting `(floor(sx)+dx, floor(sy)+dy, floor(sz)+dz)`.
    UpdateSignRelative {
        dx: i32,
        dy: i32,
        dz: i32,
        lines_json: [String; 4],
    },
    /// Send `C0B EntityAction` using the player's own `JoinGame` entity ID.
    PlayerEntityAction { action_id: i32, action_param: i32 },
    /// Register `(dx, dy, dz)` as a scripted relative block coordinate to strictly diff in `relative_block_history`.
    WatchRelBlock { dx: i32, dy: i32, dz: i32 },
    /// Capture a verified inventory checkpoint of exact tracked `S2F`/`S30` player slots (`0..45`).
    VerifySlotsCheckpoint { name: String, slots: Vec<i16> },
}

// Scenario coordinates are relative to the spawn position. Keep the uncommon
// faces, airborne moves and special click modes explicit at their call sites.
fn use_top([dx, dy, dz]: [i32; 3], held_item: Option<ItemStack>) -> LockstepAction {
    LockstepAction::PlaceBlockRelative { dx, dy, dz, face: 1, held_item }
}

fn set_block([dx, dy, dz]: [i32; 3], block: &str) -> LockstepAction {
    LockstepAction::SetBlockRelative { dx, dy, dz, block: block.to_owned() }
}

fn walk_to([dx, dy, dz]: [f64; 3]) -> LockstepAction {
    LockstepAction::MoveRelative { dx, dy, dz, yaw: 0.0, pitch: 0.0, on_ground: true }
}

fn creative_slot(slot: i16, item: Option<ItemStack>) -> LockstepAction {
    LockstepAction::Packet(ClientPacket::CreativeInventoryAction { slot, item })
}

const LEFT: i8 = 0;
const RIGHT: i8 = 1;

fn inventory_click(slot: i16, button: i8, action_number: i16, clicked_item: Option<ItemStack>) -> LockstepAction {
    LockstepAction::Packet(ClientPacket::ClickWindow {
        window_id: 0,
        slot,
        button,
        action_number,
        mode: 0,
        clicked_item,
    })
}

fn window_click(slot: i16, button: i8, action_number: i16, clicked_item: Option<ItemStack>) -> LockstepAction {
    LockstepAction::ClickOpenWindow { slot, button, action_number, mode: 0, clicked_item }
}

fn check_slots(name: &str, slots: &[i16]) -> LockstepAction {
    LockstepAction::VerifySlotsCheckpoint { name: name.to_owned(), slots: slots.to_vec() }
}

fn probe_held_slot_sync() -> LockstepAction {
    LockstepAction::Packet(ClientPacket::PlayerBlockPlacementStack {
        pos: BlockPos::new(-1, -1, -1),
        face: -1,
        held_item: None,
        cursor_x: 0,
        cursor_y: 0,
        cursor_z: 0,
    })
}

fn use_item_in_air(item: ItemStack) -> LockstepAction {
    LockstepAction::Packet(ClientPacket::PlayerBlockPlacementStack {
        pos: BlockPos::new(-1, -1, -1),
        face: -1,
        held_item: Some(item),
        cursor_x: 0,
        cursor_y: 0,
        cursor_z: 0,
    })
}

fn prepare_floor(actions: &mut Vec<LockstepAction>, dx: i32, dz: i32, block: &str) {
    actions.push(LockstepAction::SetBlockRelative {
        dx,
        dy: -1,
        dz,
        block: block.to_owned(),
    });
}

fn prepare_clean_cell(actions: &mut Vec<LockstepAction>, dx: i32, dy: i32, dz: i32) {
    actions.push(LockstepAction::SetBlockRelative {
        dx,
        dy,
        dz,
        block: "glass".to_owned(),
    });
    actions.push(LockstepAction::SetBlockRelative {
        dx,
        dy,
        dz,
        block: "air".to_owned(),
    });
}

/// Prepare a clean station column at `(dx, dz)`: overwrite `dy = 0..height` with `glass` BEFORE
/// replacing `dy = -1` with `floor_block`, then clear `dy = 0..height` to `air`.
/// Replacing `dy = 0` with `glass` first guarantees that replacing natural Grass at `dy = -1`
/// on vanilla 1.8.9 never pops natural Tall Grass or Flowers into a stray leading `AIR (0)`
/// transition or unexpected dropped `EntityItem`.
fn prepare_station_cell(
    actions: &mut Vec<LockstepAction>,
    dx: i32,
    dz: i32,
    floor_block: &str,
    height: i32,
) {
    // Iterate top-down so replacing `dy = 0` never pops a random-seed 2-tall plant at `dy = 1`
    // into an extra leading `0` S23 before `dy = 1` is set to glass.
    for dy in (0..height).rev() {
        actions.push(LockstepAction::SetBlockRelative {
            dx,
            dy,
            dz,
            block: "glass".to_owned(),
        });
    }
    prepare_floor(actions, dx, dz, floor_block);
    for dy in 0..height {
        actions.push(LockstepAction::SetBlockRelative {
            dx,
            dy,
            dz,
            block: "air".to_owned(),
        });
    }
}
