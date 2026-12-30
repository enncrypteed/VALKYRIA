//! Shared Play state after a successful offline or online login. The handshake
//! owns authentication and encryption. These workers only see packet streams.
use super::{ClientPacket, ClientSettings, ProtocolClient, ServerPacket};
use crate::{ProtoError, write_packet_compressed, write_string};
use std::io::{BufReader, BufWriter, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

pub(crate) trait SocketHalf: Send + 'static {
    fn socket(&self) -> &TcpStream;
}

impl SocketHalf for TcpStream {
    fn socket(&self) -> &TcpStream {
        self
    }
}

struct ConnectionGuard(Arc<AtomicBool>);

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl ProtocolClient {
    pub(crate) fn start_play(
        reader: impl Read + SocketHalf,
        writer: impl Write + SocketHalf,
        compression: Option<i32>,
        initial_settings: Option<ClientSettings>,
        thread_prefix: &str,
    ) -> Result<Self, ProtoError> {
        let threshold = Arc::new(AtomicI32::new(compression.unwrap_or(-1)));
        let connected = Arc::new(AtomicBool::new(true));
        let join_settings = Arc::new(Mutex::new(initial_settings));
        let (incoming, server_rx) = mpsc::channel();
        let (client_tx, outgoing) = mpsc::channel();
        // The receive worker must not keep the send queue alive on an idle
        // connection. Dropping the client lets the writer drain and close both halves.
        let client_tx = Arc::new(client_tx);
        let join_tx = Arc::downgrade(&client_tx);
        let settings = Arc::clone(&join_settings);
        let rx_threshold = Arc::clone(&threshold);
        let rx_alive = Arc::clone(&connected);
        thread::Builder::new()
            .name(format!("{thread_prefix}-rx"))
            .spawn(move || {
                let mut stream = BufReader::with_capacity(64 * 1024, reader);
                let guard = ConnectionGuard(rx_alive);
                read_packets(&mut stream, &rx_threshold, incoming, &join_tx, &settings);
                drop(guard);
                let _ = stream.get_ref().socket().shutdown(Shutdown::Both);
            })?;

        let transport_rtt = Arc::new(AtomicI32::new(0));
        let sample = Arc::clone(&transport_rtt);
        let tx_alive = Arc::clone(&connected);
        thread::Builder::new()
            .name(format!("{thread_prefix}-tx"))
            .spawn(move || {
                let guard = ConnectionGuard(tx_alive);
                write_packets(writer, &threshold, outgoing, &guard.0, &sample);
            })?;

        Ok(Self {
            server_rx: Mutex::new(server_rx),
            client_tx,
            connected,
            transport_rtt,
            join_client_settings: join_settings,
        })
    }

    pub(crate) fn recv_timeout(&self, timeout: std::time::Duration) -> Option<ServerPacket> {
        self.server_rx.lock().ok()?.recv_timeout(timeout).ok()
    }
}

fn current_threshold(threshold: &AtomicI32) -> Option<i32> {
    let value = threshold.load(Ordering::Acquire);
    (value >= 0).then_some(value)
}

// Every JoinGame, including proxy transfers, needs the latest C15 before MC|Brand.
// Queue both before exposing the join to the game thread.
fn send_join_packets(tx: &mpsc::Sender<ClientPacket>, settings: &Mutex<Option<ClientSettings>>) {
    let configured = settings
        .lock()
        .ok()
        .and_then(|s| s.as_ref().map(ClientSettings::to_packet));
    if let Some(packet) = configured {
        let _ = tx.send(packet);
    }
    let mut data = Vec::new();
    if write_string(&mut data, "vanilla").is_ok() {
        let _ = tx.send(ClientPacket::CustomPayload {
            channel: "MC|Brand".into(),
            data,
        });
    }
}

fn read_packets(
    reader: &mut impl std::io::BufRead,
    threshold: &AtomicI32,
    incoming: mpsc::Sender<ServerPacket>,
    join_tx: &std::sync::Weak<mpsc::Sender<ClientPacket>>,
    settings: &Mutex<Option<ClientSettings>>,
) {
    while let Ok(decoded) =
        crate::read_play_frame(reader, current_threshold(threshold), ServerPacket::decode)
    {
        let Ok(packet) = decoded else {
            continue;
        };
        match &packet {
            ServerPacket::SetCompression(limit) => {
                threshold.store((*limit).max(-1), Ordering::Release)
            }
            ServerPacket::JoinGame { .. } => {
                let Some(tx) = join_tx.upgrade() else { break };
                send_join_packets(&tx, settings);
            }
            _ => {}
        }
        let disconnect = matches!(packet, ServerPacket::Disconnect(_));
        if incoming.send(packet).is_err() || disconnect {
            break;
        }
    }
}

// Only drain packets already queued. Never wait for another one or for a timer.
// Bound each burst so steady traffic cannot postpone a flush indefinitely.
const BURST: usize = 16;

fn write_ready(
    writer: &mut impl Write,
    first: ClientPacket,
    outgoing: &mpsc::Receiver<ClientPacket>,
    threshold: &AtomicI32,
    payload: &mut Vec<u8>,
) -> std::io::Result<()> {
    for packet in std::iter::once(first)
        .chain(outgoing.try_iter())
        .take(BURST)
    {
        if packet.encode_into(payload).is_err() {
            continue;
        }
        write_packet_compressed(
            writer,
            packet.packet_id(),
            payload,
            current_threshold(threshold),
        )?;
    }
    writer.flush()
}

fn write_packets(
    stream: impl Write + SocketHalf,
    threshold: &AtomicI32,
    outgoing: mpsc::Receiver<ClientPacket>,
    connected: &AtomicBool,
    rtt: &AtomicI32,
) {
    let mut last_sample = None;
    let mut payload = Vec::with_capacity(64);
    let mut writer = BufWriter::with_capacity(16 * 1024, stream);
    while let Ok(packet) = outgoing.recv() {
        if !connected.load(Ordering::Acquire) {
            break;
        }
        // Query the live socket on the writer thread. No probes or additional connections.
        let now = std::time::Instant::now();
        if last_sample.is_none_or(|t| now.duration_since(t).as_millis() >= 500) {
            last_sample = Some(now);
            rtt.store(
                socket_rtt(writer.get_ref().socket()).unwrap_or_default(),
                Ordering::Relaxed,
            );
        }
        if write_ready(&mut writer, packet, &outgoing, threshold, &mut payload).is_err() {
            break;
        }
    }
    connected.store(false, Ordering::Release);
    match writer.into_inner() {
        Ok(stream) => {
            let _ = stream.socket().shutdown(Shutdown::Both);
        }
        Err(error) => {
            let _ = error
                .into_inner()
                .get_ref()
                .socket()
                .shutdown(Shutdown::Both);
        }
    }
}

impl ProtocolClient {
    pub fn transport_rtt_ms(&self) -> Option<i32> {
        let value = self.transport_rtt.load(Ordering::Relaxed);
        (value > 0 && self.connected.load(Ordering::Acquire)).then_some(value)
    }
}

#[cfg(not(windows))]
fn socket_rtt(_: &TcpStream) -> Option<i32> {
    None
}

#[cfg(windows)]
fn socket_rtt(stream: &TcpStream) -> Option<i32> {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{SIO_TCP_INFO, TCP_INFO_v0, WSAIoctl};
    let version = 0u32;
    let mut info = TCP_INFO_v0::default();
    let mut written = 0u32;
    // SAFETY: the connected stream owns the handle for the entire synchronous call.
    // The version and result buffers are sized to match the Winsock v0 ABI.
    let result = unsafe {
        WSAIoctl(
            stream.as_raw_socket() as _,
            SIO_TCP_INFO,
            (&raw const version).cast(),
            size_of_val(&version) as u32,
            (&raw mut info).cast(),
            size_of_val(&info) as u32,
            &mut written,
            std::ptr::null_mut(),
            None,
        )
    };
    if result != 0 || written < size_of_val(&info) as u32 || matches!(info.RttUs, 0 | u32::MAX) {
        return None;
    }
    Some(((info.RttUs.saturating_add(500) / 1000).max(1)) as i32)
}

#[cfg(all(test, windows))]
#[test]
fn connected_windows_socket_reports_round_trip_time() {
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut app = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (mut peer, _) = listener.accept().unwrap();
    for _ in 0..8 {
        app.write_all(b"ping").unwrap();
        peer.read_exact(&mut [0u8; 4]).unwrap();
        peer.write_all(b"pong").unwrap();
        app.read_exact(&mut [0u8; 4]).unwrap();
        if socket_rtt(&app).is_some_and(|ms| ms > 0) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("Missing RTT on a connected local Windows socket");
}

#[cfg(test)]
mod transport_tests {
    use super::*;
    use crate::{read_packet, write_varint};

    #[derive(Default)]
    struct Sink {
        bytes: Vec<u8>,
        writes: usize,
    }
    impl Write for Sink {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            self.writes += 1;
            self.bytes.extend_from_slice(data);
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn ready_bursts_match_single_packet_writes_and_flush_at_idle() {
        for limit in [-1, 0, 16, 256] {
            let threshold = AtomicI32::new(limit);
            let (tx, rx) = mpsc::channel();
            let mut reference = Vec::new();
            let mut out = BufWriter::with_capacity(16384, Sink::default());
            let mut payload = Vec::new();
            for i in 0..BURST * 4 + 1 {
                let packet = match i % 3 {
                    0 => ClientPacket::KeepAlive(i as i32),
                    1 => ClientPacket::PlayerPosition {
                        x: i as f64,
                        y: 64.,
                        z: -22.,
                        on_ground: true,
                    },
                    _ => ClientPacket::PlayerOnGround(false),
                };
                let (id, body) = packet.encode().unwrap();
                write_packet_compressed(&mut reference, id, &body, current_threshold(&threshold))
                    .unwrap();
                tx.send(packet).unwrap();
            }
            while let Ok(packet) = rx.try_recv() {
                write_ready(&mut out, packet, &rx, &threshold, &mut payload).unwrap();
                assert!(out.buffer().is_empty());
            }
            assert_eq!(out.get_ref().bytes, reference);
            assert_eq!(out.get_ref().writes, 5);
            write_ready(
                &mut out,
                ClientPacket::KeepAlive(77),
                &rx,
                &threshold,
                &mut payload,
            )
            .unwrap();
            assert_eq!(out.get_ref().writes, 6);
        }
    }

    #[test]
    fn dropping_idle_client_drains_final_packet_and_closes_socket() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut peer, _) = listener.accept().unwrap();
        peer.set_read_timeout(Some(std::time::Duration::from_secs(2)))
            .unwrap();
        let client =
            ProtocolClient::start_play(socket.try_clone().unwrap(), socket, None, None, "test")
                .unwrap();
        client.send(ClientPacket::KeepAlive(7)).unwrap();
        drop(client);
        assert_eq!(read_packet(&mut peer, None).unwrap(), (0, vec![7]));
        assert_eq!(peer.read(&mut [0]).unwrap(), 0);
    }

    #[test]
    fn malformed_payload_does_not_consume_next_frame() {
        let mut bytes = Vec::new();
        for (limit, id, payload) in [
            (None, 0x46, vec![1]),
            (Some(1), 0x15, vec![7]),
            (Some(1), 0, vec![42]),
        ] {
            write_packet_compressed(&mut bytes, id, &payload, limit).unwrap();
        }
        let (tx, rx) = mpsc::channel();
        let join = std::sync::Weak::new();
        read_packets(
            &mut bytes.as_slice(),
            &AtomicI32::new(-1),
            tx,
            &join,
            &Mutex::new(None),
        );
        assert_eq!(
            rx.into_iter().collect::<Vec<_>>(),
            vec![ServerPacket::SetCompression(1), ServerPacket::KeepAlive(42)]
        );
    }

    #[test]
    #[ignore = "Local CPU microbenchmark. Run with --profile fast and --nocapture."]
    fn play_frame_cost() {
        use std::{hint::black_box, time::Instant};
        let mut chunk = vec![0; 11];
        chunk[8] = 1;
        chunk[9] = 255;
        chunk[10] = 255;
        let size = 16 * 12288 + 256;
        write_varint(&mut chunk, size).unwrap();
        chunk.resize(chunk.len() + size as usize, 42);
        for (name, id, data, count, limit) in [
            ("entity", 0x15, &[1, 2, 3, 4, 1][..], 300_000, Some(256)),
            ("chunk", 0x21, chunk.as_slice(), 1500, None),
            ("zlib_chunk", 0x21, chunk.as_slice(), 250, Some(256)),
        ] {
            let mut frame = vec![];
            write_packet_compressed(&mut frame, id, data, limit).unwrap();
            let decode = |direct| {
                let mut src = black_box(frame.as_slice());
                if direct {
                    crate::read_frame_with(&mut src, limit, ServerPacket::decode)
                        .unwrap()
                        .unwrap()
                } else {
                    let (id, body) = read_packet(&mut src, limit).unwrap();
                    ServerPacket::decode(id, &body).unwrap()
                }
            };
            assert_eq!(decode(false), decode(true));
            let mut times = [Vec::new(), Vec::new()];
            for trial in 0..14 {
                let direct = trial % 2 == 1;
                let start = Instant::now();
                for _ in 0..count {
                    black_box(decode(direct));
                }
                times[direct as usize].push(start.elapsed().as_nanos() / count);
            }
            for samples in &mut times {
                samples.sort_unstable();
            }
            println!(
                "{name}: copied {} ns, direct {} ns",
                times[0][3], times[1][3]
            );
        }
    }
}
