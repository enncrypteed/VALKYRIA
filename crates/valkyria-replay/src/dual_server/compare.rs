//! Compare observations from the two runs. Keep incidental events in the notes.
use super::summary::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DualServerDiffReport {
    pub reference: ServerLockstepSummary,
    // Preserve the wire key used by existing JSON report readers.
    #[serde(rename = "hilarious")]
    pub candidate: ServerLockstepSummary,
    pub mismatches: Vec<String>,
    pub notes: Vec<String>,
}

impl DualServerDiffReport {
    pub fn is_clean(&self) -> bool {
        self.mismatches.is_empty()
    }
}

pub(super) fn dedup_consecutive(states: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(states.len());
    for &s in states {
        if out.last().copied() != Some(s) {
            out.push(s);
        }
    }
    out
}

/// Returns `true` if `messages` contains a valid vanilla 1.8.9 `chat.type.text` JSON
/// translation component (`NetHandlerPlayServer.java:669` + `EntityPlayer.getDisplayName()`)
/// with `insertion`, `clickEvent.suggest_command`, `hoverEvent.show_entity`, and `expected_body`.
pub fn has_vanilla_chat_type_text(messages: &[String], expected_body: &str) -> bool {
    messages.iter().any(|raw| {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else {
            return false;
        };
        if v.get("translate").and_then(|t| t.as_str()) != Some("chat.type.text") {
            return false;
        }
        let Some(with) = v.get("with").and_then(|w| w.as_array()) else {
            return false;
        };
        if with.len() != 2 || with[1].as_str() != Some(expected_body) {
            return false;
        }
        let Some(sender) = with[0].as_object() else {
            return false;
        };
        let Some(name) = sender.get("text").and_then(|x| x.as_str()) else {
            return false;
        };
        let insertion_ok = sender.get("insertion").and_then(|x| x.as_str()) == Some(name);
        let expected_cmd = format!("/msg {name} ");
        let click_ok = sender
            .get("clickEvent")
            .and_then(|c| c.as_object())
            .is_some_and(|c| {
                c.get("action").and_then(|a| a.as_str()) == Some("suggest_command")
                    && c.get("value").and_then(|val| val.as_str()) == Some(expected_cmd.as_str())
            });
        let expected_name_tag = format!(r#"name:"{name}""#);
        let hover_ok = sender
            .get("hoverEvent")
            .and_then(|h| h.as_object())
            .is_some_and(|h| {
                h.get("action").and_then(|a| a.as_str()) == Some("show_entity")
                    && h.get("value")
                        .and_then(|val| val.as_str())
                        .is_some_and(|s| s.contains("id:") && s.contains(expected_name_tag.as_str()))
            });
        insertion_ok && click_ok && hover_ok
    })
}

pub fn compare_lockstep_summaries(
    reference: ServerLockstepSummary,
    candidate: ServerLockstepSummary,
) -> DualServerDiffReport {
    let mut mismatches = Vec::new();
    let mut notes = Vec::new();
    // Keep the diagnostic label tied to the field read on both servers.
    macro_rules! check {
        ($field:ident $(, $suffix:literal)?) => {
            if reference.$field != candidate.$field {
                mismatches.push(format!(
                    "{}: ref={:?} vs candidate={:?}",
                    concat!(stringify!($field) $(, $suffix)?),
                    reference.$field,
                    candidate.$field,
                ));
            }
        };
    }

    check!(join_game_received);
    check!(join_game_gamemode);
    check!(join_game_difficulty);
    if !reference.decode_errors.is_empty() {
        mismatches.push(format!(
            "reference S2C decode_errors: {:?}",
            reference.decode_errors
        ));
    }
    if !candidate.decode_errors.is_empty() {
        mismatches.push(format!(
            "candidate S2C decode_errors: {:?}",
            candidate.decode_errors
        ));
    }
    if reference.unknown_s2c_count != 0 {
        mismatches.push(format!(
            "reference unknown_s2c_count={}",
            reference.unknown_s2c_count
        ));
    }
    if candidate.unknown_s2c_count != 0 {
        mismatches.push(format!(
            "candidate unknown_s2c_count={}",
            candidate.unknown_s2c_count
        ));
    }
    check!(rubberband_count);
    check!(respawn_count);
    check!(explosions);
    check!(last_health);
    check!(last_food);
    check!(confirm_transactions);
    check!(gamemode_changes);
    if (reference.dropped_item_spawns > 0) != (candidate.dropped_item_spawns > 0) {
        mismatches.push(format!(
            "dropped_item_spawns presence: ref={} vs candidate={}",
            reference.dropped_item_spawns, candidate.dropped_item_spawns
        ));
    }

    if reference.disconnect_reason.is_some() || candidate.disconnect_reason.is_some() {
        mismatches.push(format!(
            "disconnect_reason (S40): ref={:?} vs candidate={:?}",
            reference.disconnect_reason, candidate.disconnect_reason
        ));
    }
    check!(scoreboard_objectives, " (S3B)");
    check!(scoreboard_scores, " (S3C)");
    check!(scoreboard_displays, " (S3D)");
    check!(scoreboard_teams, " (S3E)");
    check!(world_border_events, " (S44)");
    check!(player_effects_added, " (S1D)");
    let effect_multiset = |ids: &[u8]| -> BTreeMap<u8, usize> {
        let mut counts = BTreeMap::new();
        for &id in ids {
            *counts.entry(id).or_insert(0) += 1;
        }
        counts
    };
    if effect_multiset(&reference.player_effects_removed)
        != effect_multiset(&candidate.player_effects_removed)
    {
        mismatches.push(format!(
            "player_effects_removed (S1E): ref={:?} vs candidate={:?}",
            reference.player_effects_removed, candidate.player_effects_removed
        ));
    }
    check!(player_movement_speed_updates, " (S20)");
    check!(scenario_object_types, " (S0E)");

    // S2D OpenWindow counts and types
    if reference.open_windows != candidate.open_windows {
        mismatches.push(format!(
            "open_windows (S2D): ref={:?} (len={}) vs candidate={:?} (len={})",
            reference.open_windows,
            reference.open_windows.len(),
            candidate.open_windows,
            candidate.open_windows.len()
        ));
    }

    // S31 WindowProperty updates (keys + semantic progression/final values)
    {
        let mut ref_win_types: BTreeMap<u8, &str> = BTreeMap::new();
        for w in &reference.open_windows {
            ref_win_types.insert(w.window_id, w.window_type.as_str());
        }
        let mut ref_props: BTreeMap<(u8, i16), Vec<i16>> = BTreeMap::new();
        for ev in &reference.window_properties {
            ref_props
                .entry((ev.window_id, ev.property))
                .or_default()
                .push(ev.value);
        }
        let mut candidate_props: BTreeMap<(u8, i16), Vec<i16>> = BTreeMap::new();
        for ev in &candidate.window_properties {
            candidate_props
                .entry((ev.window_id, ev.property))
                .or_default()
                .push(ev.value);
        }
        let ref_keys: BTreeSet<(u8, i16)> = ref_props.keys().copied().collect();
        let candidate_keys: BTreeSet<(u8, i16)> = candidate_props.keys().copied().collect();
        if ref_keys != candidate_keys {
            mismatches.push(format!(
                "window_properties (S31) keys: ref={ref_keys:?} vs candidate={candidate_keys:?}"
            ));
        } else {
            for key in &ref_keys {
                let (wid, prop) = *key;
                let rv = &ref_props[key];
                let hv = &candidate_props[key];
                let wtype = ref_win_types.get(&wid).copied().unwrap_or("");
                if wtype == "minecraft:furnace" && matches!(prop, 0 | 2) {
                    let r_pos = rv.iter().any(|&v| v > 0);
                    let h_pos = hv.iter().any(|&v| v > 0);
                    if r_pos != h_pos {
                        mismatches.push(format!(
                            "window_property (S31) furnace wid={wid} prop={prop} active progress: ref={r_pos} vs candidate={h_pos}"
                        ));
                    } else if rv.len() != hv.len() {
                        notes.push(format!(
                            "window_property (S31) furnace wid={wid} prop={prop} update count differs: ref={} vs candidate={}",
                            rv.len(),
                            hv.len()
                        ));
                    }
                } else if wtype == "minecraft:enchanting_table" {
                    match prop {
                        0..=2 => {
                            let r_pos = rv.iter().any(|&v| v > 0);
                            let h_pos = hv.iter().any(|&v| v > 0);
                            if r_pos != h_pos {
                                mismatches.push(format!(
                                    "window_property (S31) enchanting wid={wid} offer prop={prop} non-zero: ref={r_pos} vs candidate={h_pos}"
                                ));
                            }
                        }
                        3 => {} // RNG enchant xp seed; key presence already verified above
                        4..=6 => {
                            let r_clue = rv.iter().any(|&v| v >= 0);
                            let h_clue = hv.iter().any(|&v| v >= 0);
                            if r_clue != h_clue {
                                mismatches.push(format!(
                                    "window_property (S31) enchanting wid={wid} clue prop={prop} active: ref={r_clue} vs candidate={h_clue}"
                                ));
                            }
                        }
                        _ => {
                            if rv.last() != hv.last() {
                                mismatches.push(format!(
                                    "window_property (S31) wid={wid} prop={prop} final value: ref={:?} vs candidate={:?}",
                                    rv.last(),
                                    hv.last()
                                ));
                            }
                        }
                    }
                } else if wtype == "minecraft:anvil" && prop == 0 {
                    // Vanilla `ContainerRepair` (`ContainerRepair.java:278-281`) sends `S31(wid, 0, 0)`
                    // only on `onCraftGuiOpened` (live cost is computed client-side), whereas
                    // `valkyria-server` also pushes intermediate `S31(wid, 0, cost)` updates.
                    if rv.last() != hv.last() {
                        mismatches.push(format!(
                            "window_property (S31) anvil wid={wid} prop={prop} final value: ref={:?} vs candidate={:?}",
                            rv.last(),
                            hv.last()
                        ));
                    } else if rv.iter().max() != hv.iter().max() {
                        notes.push(format!(
                            "window_property (S31) anvil wid={wid} prop={prop} live max differs (final identical {:?}): ref max={:?} vs candidate max={:?}",
                            rv.last(),
                            rv.iter().max(),
                            hv.iter().max()
                        ));
                    }
                } else if rv.last() != hv.last() || rv.iter().max() != hv.iter().max() {
                    mismatches.push(format!(
                        "window_property (S31) wid={wid} prop={prop}: ref(last={:?}, max={:?}) vs candidate(last={:?}, max={:?})",
                        rv.last(),
                        rv.iter().max(),
                        hv.last(),
                        hv.iter().max()
                    ));
                }
            }
        }
    }

    // S19 EntityStatus (0x1A) opcodes scoped to `player_entity_id` and `scenario_entity_ids`
    {
        let ref_opcodes: BTreeSet<i8> = reference.entity_status_opcodes.keys().copied().collect();
        let candidate_opcodes: BTreeSet<i8> = candidate.entity_status_opcodes.keys().copied().collect();
        if ref_opcodes != candidate_opcodes {
            mismatches.push(format!(
                "entity_status_opcodes (S19): ref={ref_opcodes:?} vs candidate={candidate_opcodes:?}"
            ));
        } else {
            for op in &ref_opcodes {
                let rc = reference.entity_status_opcodes[op];
                let hc = candidate.entity_status_opcodes[op];
                if rc != hc {
                    notes.push(format!(
                        "entity_status_opcode (S19) {op} count differs: ref={rc} vs candidate={hc}"
                    ));
                }
            }
        }
        if !reference.ambient_entity_status_opcodes.is_empty()
            || !candidate.ambient_entity_status_opcodes.is_empty()
        {
            let ref_amb: BTreeSet<i8> = reference.ambient_entity_status_opcodes.keys().copied().collect();
            let candidate_amb: BTreeSet<i8> =
                candidate.ambient_entity_status_opcodes.keys().copied().collect();
            notes.push(format!(
                "ambient entity_status_opcodes (S19) excluded from diff: ref={ref_amb:?} vs candidate={candidate_amb:?}"
            ));
        }
    }

    // S1F SetExperience presence & non-zero XP gain/level presence
    if (reference.set_experience_count > 0) != (candidate.set_experience_count > 0) {
        mismatches.push(format!(
            "set_experience (S1F) presence: ref={} vs candidate={}",
            reference.set_experience_count, candidate.set_experience_count
        ));
    }
    if reference.saw_nonzero_experience != candidate.saw_nonzero_experience {
        mismatches.push(format!(
            "set_experience (S1F) non-zero XP presence: ref={} (last={:?}) vs candidate={} (last={:?})",
            reference.saw_nonzero_experience,
            reference.last_experience,
            candidate.saw_nonzero_experience,
            candidate.last_experience
        ));
    }

    // S1B EntityAttach presence & S2C SpawnGlobalEntity (e.g. LightningBolt) count
    if (reference.entity_attach_count > 0) != (candidate.entity_attach_count > 0) {
        mismatches.push(format!(
            "entity_attach (S1B) presence: ref={} vs candidate={}",
            reference.entity_attach_count, candidate.entity_attach_count
        ));
    }
    check!(global_entity_spawns, " (S2C)");

    // S35 BlockEntityData actions (scoped to scripted coords when scripted_rel_blocks is populated)
    {
        let scripted_union: BTreeSet<&String> = reference
            .scripted_rel_blocks
            .iter()
            .chain(candidate.scripted_rel_blocks.iter())
            .collect();
        let filter_s35 = |events: &[BlockEntityDataEvent]| -> BTreeSet<(Option<String>, u8)> {
            events
                .iter()
                .filter(|ev| {
                    scripted_union.is_empty()
                        || ev.rel_pos.as_ref().is_none_or(|rp| scripted_union.contains(rp))
                })
                .map(|ev| (ev.rel_pos.clone(), ev.action))
                .collect()
        };
        let ref_s35 = filter_s35(&reference.block_entity_data_events);
        let candidate_s35 = filter_s35(&candidate.block_entity_data_events);
        if ref_s35 != candidate_s35 {
            mismatches.push(format!(
                "block_entity_data (S35) actions: ref={ref_s35:?} vs candidate={candidate_s35:?}"
            ));
        }

        // S33 UpdateSign & S36 SignEditorOpen
        check!(sign_editor_opens, " (S36)");
        fn filter_signs<'a>(
            events: &'a [SignUpdateEvent],
            scripted_union: &BTreeSet<&String>,
        ) -> Vec<&'a SignUpdateEvent> {
            events
                .iter()
                .filter(|ev| {
                    scripted_union.is_empty()
                        || ev.rel_pos.as_ref().is_none_or(|rp| scripted_union.contains(rp))
                })
                .collect()
        }
        let ref_signs = filter_signs(&reference.sign_updates, &scripted_union);
        let candidate_signs = filter_signs(&candidate.sign_updates, &scripted_union);
        if ref_signs != candidate_signs {
            mismatches.push(format!(
                "sign_updates (S33): ref={ref_signs:?} vs candidate={candidate_signs:?}"
            ));
        }
    }

    // Exact final S2F hotbar/inventory slot item IDs & counts on verified checkpoints
    if reference.slot_checkpoints.len() != candidate.slot_checkpoints.len() {
        mismatches.push(format!(
            "slot_checkpoints count: ref={} vs candidate={}",
            reference.slot_checkpoints.len(),
            candidate.slot_checkpoints.len()
        ));
    } else if !reference.slot_checkpoints.is_empty() {
        for (rcp, hcp) in reference
            .slot_checkpoints
            .iter()
            .zip(candidate.slot_checkpoints.iter())
        {
            if rcp.name != hcp.name {
                mismatches.push(format!(
                    "slot_checkpoint name mismatch: ref={:?} vs candidate={:?}",
                    rcp.name, hcp.name
                ));
                continue;
            }
            let slots: BTreeSet<i16> = rcp.slots.keys().chain(hcp.slots.keys()).copied().collect();
            for slot in slots {
                let r_item = rcp.slots.get(&slot).and_then(|o| o.as_ref());
                let h_item = hcp.slots.get(&slot).and_then(|o| o.as_ref());
                if r_item != h_item {
                    mismatches.push(format!(
                        "slot_checkpoint {:?} slot {slot} (S2F): ref={r_item:?} vs candidate={h_item:?}",
                        rcp.name
                    ));
                }
            }
        }
    } else if !reference.final_s2f_slots.is_empty() || !candidate.final_s2f_slots.is_empty() {
        let slots: BTreeSet<i16> = reference
            .final_s2f_slots
            .keys()
            .chain(candidate.final_s2f_slots.keys())
            .copied()
            .collect();
        for slot in slots {
            let r_item = reference.final_s2f_slots.get(&slot).and_then(|o| o.as_ref());
            let h_item = candidate.final_s2f_slots.get(&slot).and_then(|o| o.as_ref());
            if r_item != h_item {
                mismatches.push(format!(
                    "final_s2f_slot {slot}: ref={r_item:?} vs candidate={h_item:?}"
                ));
            }
        }
    }

    // Strict wire-parity verification (0x26 MapChunkBulk, chat.type.text JSON, incremental S2F vs S30 flood)
    if reference.chunks_received >= 2 && reference.bulk_chunk_packets == 0 {
        mismatches.push("reference did not stream chunks via 0x26 MapChunkBulk".to_owned());
    }
    if candidate.chunks_received >= 2 && candidate.bulk_chunk_packets == 0 {
        mismatches.push("candidate did not stream chunks via 0x26 MapChunkBulk".to_owned());
    }
    let has_chat_ping = reference
        .chat_messages
        .iter()
        .chain(candidate.chat_messages.iter())
        .any(|m| m.contains("lockstep_ping_189"));
    if has_chat_ping {
        if !has_vanilla_chat_type_text(&reference.chat_messages, "lockstep_ping_189") {
            mismatches.push(format!(
                "reference missing vanilla chat.type.text JSON component: {:?}",
                reference.chat_messages
            ));
        }
        if !has_vanilla_chat_type_text(&candidate.chat_messages, "lockstep_ping_189") {
            mismatches.push(format!(
                "candidate missing vanilla chat.type.text JSON component: {:?}",
                candidate.chat_messages
            ));
        }
    }
    if !reference.confirm_transactions.is_empty()
        && reference.confirm_transactions.iter().all(|tx| tx.accepted)
        && reference.open_windows.is_empty()
        && candidate.open_windows.is_empty()
    {
        if reference.window_items_count > 1 {
            mismatches.push(format!(
                "reference flooded S30 WindowItems (count={}) on accepted C0E clicks",
                reference.window_items_count
            ));
        }
        if candidate.window_items_count > 1 {
            mismatches.push(format!(
                "candidate flooded S30 WindowItems (count={}) on accepted C0E clicks",
                candidate.window_items_count
            ));
        }
        if reference.set_slots.is_empty() || candidate.set_slots.is_empty() {
            mismatches.push(format!(
                "expected incremental S2F SetSlot deltas: ref={} vs candidate={}",
                reference.set_slots.len(),
                candidate.set_slots.len()
            ));
        }
    }

    compare_blocks(&reference, &candidate, &mut mismatches, &mut notes);

    DualServerDiffReport {
        reference,
        candidate,
        mismatches,
        notes,
    }
}

fn compare_blocks(
    reference: &ServerLockstepSummary,
    candidate: &ServerLockstepSummary,
    mismatches: &mut Vec<String>,
    notes: &mut Vec<String>,
) {
    // When a script names coordinates, only those and the origin affect the verdict.
    let mut coords_to_diff = BTreeSet::new();
    let scripted = !reference.scripted_rel_blocks.is_empty() || !candidate.scripted_rel_blocks.is_empty();
    for summary in [reference, candidate] {
        if scripted {
            coords_to_diff.extend(summary.scripted_rel_blocks.iter().map(String::as_str));
            if summary.relative_block_history.contains_key("0,0,0") {
                coords_to_diff.insert("0,0,0");
            }
        } else {
            coords_to_diff.extend(summary.relative_block_history.keys().map(String::as_str));
        }
    }

    for &rel_pos in &coords_to_diff {
        let ref_target = reference.relative_block_history.get(rel_pos);
        let candidate_target = candidate.relative_block_history.get(rel_pos);
        match (ref_target, candidate_target) {
            (Some(rh), Some(hh)) => {
                if rh == hh {
                    continue;
                }
                // A placement and a dirty chunk can send the same S23 twice.
                let rd = dedup_consecutive(rh);
                let hd = dedup_consecutive(hh);
                if rd != hd {
                    mismatches.push(format!(
                        "rel_block@{rel_pos:?}: ref transitions={rd:?} vs candidate transitions={hd:?}"
                    ));
                } else {
                    notes.push(format!(
                        "rel_block@{rel_pos:?} raw S23 count differs (dedup identical {rd:?}): ref={rh:?} vs candidate={hh:?}"
                    ));
                }
            }
            (Some(_), None) | (None, Some(_)) => {
                mismatches.push(format!(
                    "rel_block@{rel_pos:?}: ref={ref_target:?} vs candidate={candidate_target:?}"
                ));
            }
            (None, None) => {}
        }
    }

    if !scripted {
        return;
    }
    for (side, summary) in [("reference", reference), ("candidate", candidate)] {
        let mut extra = 0;
        for (pos, history) in &summary.relative_block_history {
            if !coords_to_diff.contains(pos.as_str()) {
                extra += 1;
                if extra <= 5 {
                    notes.push(format!(
                        "extra {side} world block update at rel {pos}: {history:?}"
                    ));
                }
            }
        }
        if extra > 5 {
            notes.push(format!(
                "... and {} more ambient {side} world-settling block updates omitted",
                extra - 5
            ));
        }
    }
}
