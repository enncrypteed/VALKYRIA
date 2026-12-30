//! Headless Protocol 47 `.mctrace` verification and C2S byte-diff engine.
//!
//! Provides:
//! 1. `audit_trace_s2c_decode(&McTrace)`: decodes every recorded Play `S2C` packet through
//!    [`valkyria_protocol::ServerPacket::decode`] and flags any unknown or malformed packets.
//! 2. `diff_c2s_streams(expected, actual)`: exact tick-by-tick byte comparison between
//!    reference (vanilla client) C2S packets and client C2S packets, ignoring
//!    keep-alive tokens (`C00`) when requested.
//! 3. `feed_trace_via_in_memory_protocol`: pumps recorded `S2C` packets into a
//!    [`valkyria_protocol::ProtocolClient::in_memory_pair`] and captures outgoing `C2S` packets
//!    synchronously with zero TCP sockets.

use std::collections::BTreeMap;

use valkyria_protocol::{ClientPacket, LoginInfo, ProtocolClient, ServerPacket};
use serde::{Deserialize, Serialize};

use crate::trace::{Direction, McTrace, TracePacket};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct S2cAuditReport {
    pub total_s2c: usize,
    pub decoded_ok: usize,
    pub unknown_packets: Vec<(usize, i32, usize)>,
    pub decode_errors: Vec<(usize, i32, String)>,
    pub histogram: BTreeMap<String, usize>,
}

impl S2cAuditReport {
    pub fn is_clean(&self) -> bool {
        self.unknown_packets.is_empty() && self.decode_errors.is_empty()
    }
}

/// Decode every Play `S2C` packet in `trace` using our Protocol 47 decoder.
pub fn audit_trace_s2c_decode(trace: &McTrace) -> S2cAuditReport {
    let mut report = S2cAuditReport {
        total_s2c: 0,
        decoded_ok: 0,
        unknown_packets: Vec::new(),
        decode_errors: Vec::new(),
        histogram: BTreeMap::new(),
    };
    for (idx, pkt) in trace.packets.iter().enumerate() {
        if pkt.direction != Direction::S2C {
            continue;
        }
        report.total_s2c += 1;
        *report
            .histogram
            .entry(format!("0x{:02X}", pkt.packet_id))
            .or_insert(0) += 1;
        match ServerPacket::decode(pkt.packet_id, &pkt.payload) {
            Ok(ServerPacket::Unknown { id, len }) => {
                report.unknown_packets.push((idx, id, len));
            }
            Ok(_) => {
                report.decoded_ok += 1;
            }
            Err(e) => {
                report.decode_errors.push((idx, pkt.packet_id, e.to_string()));
            }
        }
    }
    report
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct C2sDiffEntry {
    pub index: usize,
    pub tick: u32,
    pub expected_id: Option<i32>,
    pub actual_id: Option<i32>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct C2sDiffReport {
    pub expected_count: usize,
    pub actual_count: usize,
    pub exact_matches: usize,
    pub diffs: Vec<C2sDiffEntry>,
}

impl C2sDiffReport {
    pub fn is_exact(&self) -> bool {
        self.diffs.is_empty()
    }
}

/// Compare recorded vanilla C2S packets against captured client C2S packets byte-for-byte.
///
/// Set `ignore_keepalive = true` to skip `C00KeepAlive` (0x00) timing jitter.
pub fn diff_c2s_streams(
    expected: &[&TracePacket],
    actual: &[(i32, Vec<u8>)],
    ignore_keepalive: bool,
) -> C2sDiffReport {
    let exp_filtered: Vec<&TracePacket> = expected
        .iter()
        .copied()
        .filter(|p| !(ignore_keepalive && p.packet_id == 0x00))
        .collect();
    let act_filtered: Vec<&(i32, Vec<u8>)> = actual
        .iter()
        .filter(|(id, _)| !(ignore_keepalive && *id == 0x00))
        .collect();

    let mut exact_matches = 0usize;
    let mut diffs = Vec::new();
    let max_len = exp_filtered.len().max(act_filtered.len());

    for i in 0..max_len {
        match (exp_filtered.get(i), act_filtered.get(i)) {
            (Some(e), Some((aid, apayload))) => {
                if e.packet_id == *aid && e.payload == *apayload {
                    exact_matches += 1;
                } else if e.packet_id != *aid {
                    diffs.push(C2sDiffEntry {
                        index: i,
                        tick: e.tick,
                        expected_id: Some(e.packet_id),
                        actual_id: Some(*aid),
                        reason: format!(
                            "packet id mismatch: expected 0x{:02X}, got 0x{:02X}",
                            e.packet_id, aid
                        ),
                    });
                } else {
                    let first_diff = e
                        .payload
                        .iter()
                        .zip(apayload.iter())
                        .position(|(a, b)| a != b)
                        .unwrap_or(e.payload.len().min(apayload.len()));
                    diffs.push(C2sDiffEntry {
                        index: i,
                        tick: e.tick,
                        expected_id: Some(e.packet_id),
                        actual_id: Some(*aid),
                        reason: format!(
                            "payload mismatch at byte {} (expected {} bytes, got {} bytes)",
                            first_diff,
                            e.payload.len(),
                            apayload.len()
                        ),
                    });
                }
            }
            (Some(e), None) => {
                diffs.push(C2sDiffEntry {
                    index: i,
                    tick: e.tick,
                    expected_id: Some(e.packet_id),
                    actual_id: None,
                    reason: format!("missing C2S packet 0x{:02X}", e.packet_id),
                });
            }
            (None, Some((aid, _))) => {
                diffs.push(C2sDiffEntry {
                    index: i,
                    tick: 0,
                    expected_id: None,
                    actual_id: Some(*aid),
                    reason: format!("extra C2S packet 0x{:02X}", aid),
                });
            }
            (None, None) => unreachable!(),
        }
    }

    C2sDiffReport {
        expected_count: exp_filtered.len(),
        actual_count: act_filtered.len(),
        exact_matches,
        diffs,
    }
}

/// Construct a zero-TCP in-memory [`ProtocolClient`] preloaded with all decoded `S2C` packets
/// from `trace` plus a `LoginInfo`, returning `(client, login_info, outgoing_c2s_rx)`.
pub fn build_in_memory_replay_channel(
    trace: &McTrace,
) -> (
    ProtocolClient,
    LoginInfo,
    std::sync::mpsc::Receiver<ClientPacket>,
    usize,
) {
    let (client, s2c_tx, c2s_rx, _connected) = ProtocolClient::in_memory_pair();
    let mut injected = 0usize;
    for pkt in trace.s2c_packets() {
        if let Ok(decoded) = ServerPacket::decode(pkt.packet_id, &pkt.payload) {
            let _ = s2c_tx.send(decoded);
            injected += 1;
        }
    }
    let info = LoginInfo {
        uuid: "00000000-0000-3000-8000-000000000001".to_owned(),
        username: trace.username.clone(),
    };
    (client, info, c2s_rx, injected)
}

/// Encode a `ClientPacket` into `(packet_id, payload)` for trace recording or diffing.
pub fn encode_c2s(pkt: &ClientPacket) -> (i32, Vec<u8>) {
    pkt.encode().expect("encode ClientPacket")
}

/// Combined S2C decode audit, zero-TCP in-memory channel verification, and C2S stream diff report
/// produced by `valkyria-replay diff-c2s <trace.mctrace> [actual.mctrace]`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceDiffC2sReport {
    pub mode: String,
    pub username: String,
    pub total_ticks: u32,
    pub ignore_keepalive: bool,
    pub s2c_audit: S2cAuditReport,
    pub actual_s2c_audit: Option<S2cAuditReport>,
    pub in_memory_s2c_injected: usize,
    pub in_memory_s2c_drained: usize,
    pub c2s_histogram: BTreeMap<String, usize>,
    pub c2s_diff: C2sDiffReport,
}

impl TraceDiffC2sReport {
    pub fn is_clean(&self) -> bool {
        self.s2c_audit.is_clean()
            && self
                .actual_s2c_audit
                .as_ref()
                .is_none_or(S2cAuditReport::is_clean)
            && self.in_memory_s2c_injected == self.in_memory_s2c_drained
            && self.c2s_diff.is_exact()
    }
}

/// Execute the `diff-c2s` audit and C2S stream byte-diff pipeline on `expected` and optional `actual`.
///
/// - Audits all `S2C` packets in `expected` (and `actual`, if provided) with [`audit_trace_s2c_decode`].
/// - Pumps all decoded `S2C` packets through [`build_in_memory_replay_channel`] and verifies delivery.
/// - Runs [`diff_c2s_streams`] comparing `expected`'s recorded `C2S` packets against `actual`'s
///   `C2S` packets (or against `expected`'s own `C2S` stream for single-trace self-audit).
pub fn run_diff_c2s_pipeline(
    expected: &McTrace,
    actual: Option<&McTrace>,
    ignore_keepalive: bool,
) -> TraceDiffC2sReport {
    let s2c_audit = audit_trace_s2c_decode(expected);
    let actual_s2c_audit = actual.map(audit_trace_s2c_decode);

    let (client, _login, _c2s_rx, in_memory_s2c_injected) = build_in_memory_replay_channel(expected);
    let mut in_memory_s2c_drained = 0usize;
    while client.try_recv().is_some() {
        in_memory_s2c_drained += 1;
    }

    let expected_c2s: Vec<&TracePacket> = expected.c2s_packets().collect();
    let mut c2s_histogram: BTreeMap<String, usize> = BTreeMap::new();
    for pkt in &expected_c2s {
        *c2s_histogram
            .entry(format!("0x{:02X}", pkt.packet_id))
            .or_insert(0) += 1;
    }

    let (mode, actual_c2s): (String, Vec<(i32, Vec<u8>)>) = match actual {
        Some(other) => (
            "two-trace-diff".to_owned(),
            other
                .c2s_packets()
                .map(|p| (p.packet_id, p.payload.clone()))
                .collect(),
        ),
        None => (
            "self-replay-audit".to_owned(),
            expected_c2s
                .iter()
                .map(|p| (p.packet_id, p.payload.clone()))
                .collect(),
        ),
    };

    let c2s_diff = diff_c2s_streams(&expected_c2s, &actual_c2s, ignore_keepalive);

    TraceDiffC2sReport {
        mode,
        username: expected.username.clone(),
        total_ticks: expected.total_ticks(),
        ignore_keepalive,
        s2c_audit,
        actual_s2c_audit,
        in_memory_s2c_injected,
        in_memory_s2c_drained,
        c2s_histogram,
        c2s_diff,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_memory_replay_and_c2s_diff_are_exact() {
        let mut trace = McTrace::new("ReplayBot");
        // S00 KeepAlive(42)
        let mut ka = Vec::new();
        valkyria_protocol::write_varint(&mut ka, 42).unwrap();
        trace.push(Direction::S2C, 0, 0, 0x00, ka);
        let (c03_id, c03_bytes) = encode_c2s(&ClientPacket::PlayerOnGround(true));
        trace.push(Direction::C2S, 1, 50_000, c03_id, c03_bytes);

        let audit = audit_trace_s2c_decode(&trace);
        assert!(audit.is_clean(), "audit errors: {audit:?}");
        assert_eq!(audit.decoded_ok, 1);

        let (client, _info, c2s_rx, injected) = build_in_memory_replay_channel(&trace);
        assert_eq!(injected, 1);
        let mut received = Vec::new();
        while let Some(p) = client.try_recv() {
            received.push(p);
        }
        assert_eq!(received.len(), 1);
        client.send(ClientPacket::PlayerOnGround(true)).unwrap();
        let sent: Vec<(i32, Vec<u8>)> = c2s_rx.try_iter().map(|p| encode_c2s(&p)).collect();

        let expected: Vec<&TracePacket> = trace.c2s_packets().collect();
        let diff = diff_c2s_streams(&expected, &sent, true);
        assert!(diff.is_exact(), "unexpected C2S diff: {diff:?}");
        assert_eq!(diff.exact_matches, 1);
    }

    #[test]
    fn diff_c2s_pipeline_self_audit_and_two_trace_diff() {
        let mut expected = McTrace::new("DiffBot");
        let mut ka = Vec::new();
        valkyria_protocol::write_varint(&mut ka, 99).unwrap();
        expected.push(Direction::S2C, 0, 0, 0x00, ka.clone());
        let (c00_id, c00_bytes) = encode_c2s(&ClientPacket::KeepAlive(99));
        expected.push(Direction::C2S, 0, 100, c00_id, c00_bytes);
        let (c03_id, c03_bytes) = encode_c2s(&ClientPacket::PlayerOnGround(true));
        expected.push(Direction::C2S, 1, 50_000, c03_id, c03_bytes);
        let (c01_id, c01_bytes) = encode_c2s(&ClientPacket::ChatMessage("hello".to_owned()));
        expected.push(Direction::C2S, 2, 100_000, c01_id, c01_bytes);

        let self_report = run_diff_c2s_pipeline(&expected, None, true);
        assert!(self_report.is_clean(), "self-audit failed: {self_report:?}");
        assert_eq!(self_report.mode, "self-replay-audit");
        assert_eq!(self_report.in_memory_s2c_injected, 1);
        assert_eq!(self_report.in_memory_s2c_drained, 1);
        assert_eq!(self_report.c2s_diff.exact_matches, 2); // C00 ignored

        // Two-trace diff with different KeepAlive token still passes when ignore_keepalive=true
        let mut actual_ok = McTrace::new("DiffBot");
        actual_ok.push(Direction::S2C, 0, 0, 0x00, ka.clone());
        let (c00_other_id, c00_other_bytes) = encode_c2s(&ClientPacket::KeepAlive(777));
        actual_ok.push(Direction::C2S, 0, 100, c00_other_id, c00_other_bytes);
        let (c03_id2, c03_bytes2) = encode_c2s(&ClientPacket::PlayerOnGround(true));
        actual_ok.push(Direction::C2S, 1, 50_000, c03_id2, c03_bytes2);
        let (c01_id2, c01_bytes2) = encode_c2s(&ClientPacket::ChatMessage("hello".to_owned()));
        actual_ok.push(Direction::C2S, 2, 100_000, c01_id2, c01_bytes2);

        let ok_report = run_diff_c2s_pipeline(&expected, Some(&actual_ok), true);
        assert!(ok_report.is_clean(), "expected clean two-trace diff: {ok_report:?}");
        assert_eq!(ok_report.mode, "two-trace-diff");

        // Including KeepAlive flags the C00 token mismatch
        let ka_diff_report = run_diff_c2s_pipeline(&expected, Some(&actual_ok), false);
        assert!(!ka_diff_report.is_clean());
        assert_eq!(ka_diff_report.c2s_diff.diffs.len(), 1);

        // Payload divergence in C01 chat message is caught cleanly
        let mut actual_bad = McTrace::new("DiffBot");
        actual_bad.push(Direction::S2C, 0, 0, 0x00, ka);
        let (c03_id3, c03_bytes3) = encode_c2s(&ClientPacket::PlayerOnGround(true));
        actual_bad.push(Direction::C2S, 1, 50_000, c03_id3, c03_bytes3);
        let (c01_bad_id, c01_bad_bytes) = encode_c2s(&ClientPacket::ChatMessage("world".to_owned()));
        actual_bad.push(Direction::C2S, 2, 100_000, c01_bad_id, c01_bad_bytes);

        let bad_report = run_diff_c2s_pipeline(&expected, Some(&actual_bad), true);
        assert!(!bad_report.is_clean());
        assert_eq!(bad_report.c2s_diff.diffs.len(), 1);
        assert_eq!(bad_report.c2s_diff.diffs[0].expected_id, Some(0x01));
    }
}
