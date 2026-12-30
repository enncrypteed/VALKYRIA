//! Protocol 47 MITM `.mctrace` recorder, headless C2S byte-diff replay, and Dual-Server Lockstep.

pub mod client_replay;
pub mod dual_server;
pub mod mitm;
pub mod trace;

pub use client_replay::{
    C2sDiffEntry, C2sDiffReport, S2cAuditReport, TraceDiffC2sReport, audit_trace_s2c_decode,
    build_in_memory_replay_channel, diff_c2s_streams, encode_c2s, run_diff_c2s_pipeline,
};
pub use dual_server::{
    AttributeModifierSummary, BlockEntityDataEvent, ConfirmTxEvent, DualServerDiffReport,
    EntityEffectEvent, ExperienceSnapshot, InventoryCheckpoint, LockstepAction, LockstepScenario,
    ManagedVanillaServer, MovementSpeedPropertyEvent, MultiScenarioLockstepReport, OpenWindowEvent,
    ScenarioRunResult, ScoreboardDisplayEvent, ScoreboardObjectiveEvent, ScoreboardScoreEvent,
    ScoreboardTeamEvent, ServerLockstepSummary, SetSlotEvent, SignUpdateEvent, SlotItemSummary,
    WindowPropertyEvent, WorldBorderEventSummary, compare_lockstep_summaries,
    containers_lockstep_actions, deep_mechanics_lockstep_actions,
    entities_vehicles_lockstep_actions, has_vanilla_chat_type_text,
    redstone_world_lockstep_actions, run_on_direct_harness, run_on_direct_harness_with_config,
    run_on_live_vanilla_server, run_on_live_vanilla_server_with_hook,
    standard_gameplay_lockstep_actions, survival_lockstep_actions,
};
pub use mitm::{MitmSessionSummary, proxy_single_connection};
pub use trace::{Direction, MCTRACE_MAGIC, MCTRACE_VERSION, McTrace, TracePacket, is_c2s_tick_boundary};
