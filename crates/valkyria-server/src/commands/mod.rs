mod dispatch;
mod nbt_helpers;
mod player_commands;
mod scoreboard_stats;
mod summon_entity;
mod world_commands;

pub(crate) use dispatch::*;
pub(crate) use nbt_helpers::*;
pub(crate) use player_commands::*;
pub(crate) use scoreboard_stats::*;
pub(crate) use summon_entity::*;
pub(crate) use world_commands::*;

use crate::{ConnectedPlayer, ServerWorld, pkt_chat_text};
use std::collections::HashMap;

/// Immutable inputs shared by command handlers. The sender and origin can
/// differ from the connected player when a command runs through /execute.
#[derive(Clone, Copy)]
struct CommandInput<'a> {
    conn_id: u64,
    sender_entity: Option<ResolvedEntity>,
    cmd: &'a str,
    args: &'a [&'a str],
    sender_name: &'a str,
    exec_origin: (f64, f64, f64),
    exec_dim: i32,
    bypass_cheats: bool,
}

impl CommandInput<'_> {
    fn require_cheats(&self, world: &ServerWorld) -> Result<(), String> {
        if self.bypass_cheats || self.conn_id == 0 || world.config.allow_cheats {
            Ok(())
        } else {
            Err("You do not have permission to use this command".into())
        }
    }

    fn reply(&self, players: &HashMap<u64, ConnectedPlayer>, message: &str) {
        if let Some(player) = players.get(&self.conn_id) {
            player.send(pkt_chat_text(message, None, 0));
        }
    }
}
