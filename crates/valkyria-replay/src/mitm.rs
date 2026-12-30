//! Protocol 47 (Minecraft 1.8.9) MITM `.mctrace` recording proxy.
//!
//! Transparently forwards a single offline-mode 1.8.9 client session to an upstream
//! 1.8.9 server while dynamically tracking:
//! - Handshake (`0x00`) -> `Status` (1) or `Login` (2)
//! - Login `S03 SetCompression` (id `0x03`) threshold
//! - Login `S02 LoginSuccess` (id `0x02`) -> `Play`
//! - Play `S46 SetCompression` (id `0x46`) threshold
//! - Play `C03..C06` client physics tick boundaries
//!
//! Every Play-state `C2S` and `S2C` packet is recorded uncompressed into an [`McTrace`].

use std::io::{self, Cursor, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use valkyria_protocol::{read_packet, read_string, read_varint, write_packet_compressed};

use crate::trace::{Direction, McTrace, is_c2s_tick_boundary};

/// Proxy session result for a single proxied Play connection.
#[derive(Debug)]
pub struct MitmSessionSummary {
    pub trace: McTrace,
    pub c2s_count: usize,
    pub s2c_count: usize,
    pub ticks: u32,
}

/// Accept one TCP connection on `listener`, proxy it to `upstream`, and return the recorded [`McTrace`].
pub fn proxy_single_connection(
    listener: &TcpListener,
    upstream_addr: SocketAddr,
) -> io::Result<MitmSessionSummary> {
    let (mut client_stream, _peer) = listener.accept()?;
    let mut server_stream = TcpStream::connect(upstream_addr)?;
    client_stream.set_nodelay(true)?;
    server_stream.set_nodelay(true)?;

    // 1. Handshake packet (C->S, uncompressed, id 0x00)
    let (hs_id, hs_payload) = read_packet(&mut client_stream, None)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("handshake read: {e}")))?;
    write_packet_compressed(&mut server_stream, hs_id, &hs_payload, None)?;
    server_stream.flush()?;

    let next_state = parse_handshake_next_state(&hs_payload).unwrap_or(2);
    if next_state == 1 {
        // Status ping passthrough (uncompressed)
        let _ = proxy_status_passthrough(client_stream, server_stream);
        return Ok(MitmSessionSummary {
            trace: McTrace::new(""),
            c2s_count: 0,
            s2c_count: 0,
            ticks: 0,
        });
    }

    // 2. Login Start (C->S, uncompressed, id 0x00)
    let (ls_id, ls_payload) = read_packet(&mut client_stream, None)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("login start: {e}")))?;
    let username = if ls_id == 0x00 {
        let mut cur = Cursor::new(&ls_payload);
        read_string(&mut cur).unwrap_or_else(|_| "Player".to_owned())
    } else {
        "Player".to_owned()
    };
    write_packet_compressed(&mut server_stream, ls_id, &ls_payload, None)?;
    server_stream.flush()?;

    // 3. Login response loop (S->C) until LoginSuccess (0x02) or Disconnect (0x00)
    let mut compression: Option<i32> = None;
    loop {
        let (pkt_id, payload) = read_packet(&mut server_stream, compression).map_err(|e| {
            io::Error::new(io::ErrorKind::InvalidData, format!("login s2c read: {e}"))
        })?;
        // Forward using the compression state active BEFORE this packet takes effect.
        write_packet_compressed(&mut client_stream, pkt_id, &payload, compression)?;
        client_stream.flush()?;

        match pkt_id {
            0x00 => {
                // Login Disconnect
                return Ok(MitmSessionSummary {
                    trace: McTrace::new(username),
                    c2s_count: 0,
                    s2c_count: 0,
                    ticks: 0,
                });
            }
            0x01 => {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "online-mode encryption (S01 EncryptionRequest) is unsupported by MITM recorder; use offline-mode test server",
                ));
            }
            0x03 => {
                // Login SetCompression: VarInt threshold
                let mut cur = Cursor::new(&payload);
                let threshold = read_varint(&mut cur).map_err(|e| {
                    io::Error::new(io::ErrorKind::InvalidData, format!("S03 threshold: {e}"))
                })?;
                compression = if threshold >= 0 { Some(threshold) } else { None };
            }
            0x02 => {
                // LoginSuccess -> Play state begins.
                break;
            }
            _ => {}
        }
    }

    // 4. Play state bidirectional recording
    let start = Instant::now();
    let trace = Arc::new(Mutex::new(McTrace::new(username)));
    let current_tick = Arc::new(AtomicU32::new(0));
    // Store compression threshold as AtomicI32 (-1 = disabled)
    let comp_atomic = Arc::new(AtomicI32::new(compression.unwrap_or(-1)));
    let stop = Arc::new(AtomicBool::new(false));

    let mut c_reader = client_stream.try_clone()?;
    let mut s_writer = server_stream.try_clone()?;
    let mut s_reader = server_stream;
    let mut c_writer = client_stream;

    let _ = c_reader.set_read_timeout(Some(Duration::from_millis(250)));
    let _ = s_reader.set_read_timeout(Some(Duration::from_millis(250)));

    let trace_c2s = Arc::clone(&trace);
    let tick_c2s = Arc::clone(&current_tick);
    let comp_c2s = Arc::clone(&comp_atomic);
    let stop_c2s = Arc::clone(&stop);

    let c2s_thread = thread::Builder::new()
        .name("mitm-c2s".to_owned())
        .spawn(move || {
            while !stop_c2s.load(Ordering::Relaxed) {
                let comp_val = comp_c2s.load(Ordering::Acquire);
                let comp_opt = if comp_val >= 0 { Some(comp_val) } else { None };
                match read_packet(&mut c_reader, comp_opt) {
                    Ok((pkt_id, payload)) => {
                        let tick = if is_c2s_tick_boundary(pkt_id) {
                            tick_c2s.fetch_add(1, Ordering::AcqRel) + 1
                        } else {
                            tick_c2s.load(Ordering::Acquire)
                        };
                        let elapsed_us = start.elapsed().as_micros() as u64;
                        if let Ok(mut guard) = trace_c2s.lock() {
                            guard.push(Direction::C2S, tick, elapsed_us, pkt_id, payload.clone());
                        }
                        if write_packet_compressed(&mut s_writer, pkt_id, &payload, comp_opt)
                            .is_err()
                            || s_writer.flush().is_err()
                        {
                            stop_c2s.store(true, Ordering::Release);
                            break;
                        }
                    }
                    Err(valkyria_protocol::ProtoError::Io(ref e))
                        if e.kind() == io::ErrorKind::TimedOut
                            || e.kind() == io::ErrorKind::WouldBlock =>
                    {
                        continue;
                    }
                    Err(_) => {
                        stop_c2s.store(true, Ordering::Release);
                        break;
                    }
                }
            }
        })?;

    // S2C loop on current thread
    while !stop.load(Ordering::Relaxed) {
        let comp_val = comp_atomic.load(Ordering::Acquire);
        let comp_opt = if comp_val >= 0 { Some(comp_val) } else { None };
        match read_packet(&mut s_reader, comp_opt) {
            Ok((pkt_id, payload)) => {
                let tick = current_tick.load(Ordering::Acquire);
                let elapsed_us = start.elapsed().as_micros() as u64;
                if let Ok(mut guard) = trace.lock() {
                    guard.push(Direction::S2C, tick, elapsed_us, pkt_id, payload.clone());
                }
                if write_packet_compressed(&mut c_writer, pkt_id, &payload, comp_opt).is_err()
                    || c_writer.flush().is_err()
                {
                    stop.store(true, Ordering::Release);
                    break;
                }
                // Play S46 SetCompression takes effect AFTER forwarding this packet
                if pkt_id == 0x46 {
                    let mut cur = Cursor::new(&payload);
                    if let Ok(threshold) = read_varint(&mut cur) {
                        comp_atomic.store(if threshold >= 0 { threshold } else { -1 }, Ordering::Release);
                    }
                }
            }
            Err(valkyria_protocol::ProtoError::Io(ref e))
                if e.kind() == io::ErrorKind::TimedOut
                    || e.kind() == io::ErrorKind::WouldBlock =>
            {
                continue;
            }
            Err(_) => {
                stop.store(true, Ordering::Release);
                break;
            }
        }
    }

    let _ = c2s_thread.join();
    let final_trace = Arc::try_unwrap(trace)
        .expect("trace arc unique")
        .into_inner()
        .expect("trace mutex");
    let c2s_count = final_trace.c2s_packets().count();
    let s2c_count = final_trace.s2c_packets().count();
    let ticks = final_trace.total_ticks();
    Ok(MitmSessionSummary {
        trace: final_trace,
        c2s_count,
        s2c_count,
        ticks,
    })
}

fn parse_handshake_next_state(payload: &[u8]) -> Option<i32> {
    let mut cur = Cursor::new(payload);
    let _proto_ver = read_varint(&mut cur).ok()?;
    let _host = read_string(&mut cur).ok()?;
    let mut port_buf = [0u8; 2];
    io::Read::read_exact(&mut cur, &mut port_buf).ok()?;
    read_varint(&mut cur).ok()
}

fn proxy_status_passthrough(mut c: TcpStream, mut s: TcpStream) -> io::Result<()> {
    let _ = c.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    for _ in 0..2 {
        let Ok((id, p)) = read_packet(&mut c, None) else {
            break;
        };
        write_packet_compressed(&mut s, id, &p, None)?;
        s.flush()?;
        let Ok((rid, rp)) = read_packet(&mut s, None) else {
            break;
        };
        write_packet_compressed(&mut c, rid, &rp, None)?;
        c.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use valkyria_protocol::{PROTOCOL_VERSION_189, write_string, write_varint};

    #[test]
    fn mitm_records_compressed_play_session_and_tick_boundaries() {
        // Spawn mock upstream Protocol 47 server with S03 SetCompression(256)
        let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
        let upstream_addr = upstream.local_addr().unwrap();

        let server_handle = thread::spawn(move || {
            let (mut s, _) = upstream.accept().unwrap();
            // Handshake + LoginStart
            let (hs_id, _) = read_packet(&mut s, None).unwrap();
            assert_eq!(hs_id, 0x00);
            let (ls_id, _) = read_packet(&mut s, None).unwrap();
            assert_eq!(ls_id, 0x00);

            // S03 SetCompression(threshold = 16)
            let mut s03 = Vec::new();
            write_varint(&mut s03, 16).unwrap();
            write_packet_compressed(&mut s, 0x03, &s03, None).unwrap();

            // S02 LoginSuccess (compressed because threshold=16 and len > 16!)
            let mut s02 = Vec::new();
            write_string(&mut s02, "00000000-0000-3000-8000-000000000001").unwrap();
            write_string(&mut s02, "TraceTester").unwrap();
            write_packet_compressed(&mut s, 0x02, &s02, Some(16)).unwrap();

            // Play S01 JoinGame (small payload -> uncompressed under threshold=16)
            write_packet_compressed(&mut s, 0x01, &[0, 0, 0, 7, 0, 0, 1, 20], Some(16)).unwrap();
            // Play S02 Chat (large payload -> zlib compressed!)
            let big_chat = vec![b'A'; 64];
            write_packet_compressed(&mut s, 0x02, &big_chat, Some(16)).unwrap();
            s.flush().unwrap();

            // Expect 2 C2S packets: C03 (tick 1) and C04 (tick 2)
            let (p1, _) = read_packet(&mut s, Some(16)).unwrap();
            let (p2, _) = read_packet(&mut s, Some(16)).unwrap();
            assert_eq!(p1, 0x03);
            assert_eq!(p2, 0x04);
        });

        // Start MITM proxy
        let proxy_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy_addr = proxy_listener.local_addr().unwrap();
        let mitm_handle =
            thread::spawn(move || proxy_single_connection(&proxy_listener, upstream_addr).unwrap());

        // Connect fake client to MITM
        let mut client = TcpStream::connect(proxy_addr).unwrap();
        let mut hs = Vec::new();
        write_varint(&mut hs, PROTOCOL_VERSION_189).unwrap();
        write_string(&mut hs, "127.0.0.1").unwrap();
        hs.extend_from_slice(&proxy_addr.port().to_be_bytes());
        write_varint(&mut hs, 2).unwrap();
        write_packet_compressed(&mut client, 0x00, &hs, None).unwrap();

        let mut ls = Vec::new();
        write_string(&mut ls, "TraceTester").unwrap();
        write_packet_compressed(&mut client, 0x00, &ls, None).unwrap();
        client.flush().unwrap();

        let (id3, _) = read_packet(&mut client, None).unwrap();
        assert_eq!(id3, 0x03);
        let (id2, _) = read_packet(&mut client, Some(16)).unwrap();
        assert_eq!(id2, 0x02);
        let (play1, _) = read_packet(&mut client, Some(16)).unwrap();
        assert_eq!(play1, 0x01);
        let (play2, p2_bytes) = read_packet(&mut client, Some(16)).unwrap();
        assert_eq!(play2, 0x02);
        assert_eq!(p2_bytes, vec![b'A'; 64]);

        write_packet_compressed(&mut client, 0x03, &[1], Some(16)).unwrap();
        write_packet_compressed(&mut client, 0x04, &[0u8; 25], Some(16)).unwrap();
        client.flush().unwrap();
        drop(client);

        server_handle.join().unwrap();
        let summary = mitm_handle.join().unwrap();
        assert_eq!(summary.trace.username, "TraceTester");
        assert_eq!(summary.c2s_count, 2);
        assert_eq!(summary.s2c_count, 2);
        assert_eq!(summary.ticks, 2);
    }
}
