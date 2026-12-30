//! Manual transport benchmark. The peer and the client run on loopback only.
use valkyria_protocol::{
    ClientPacket, ProtocolClient, ServerPacket, read_packet, write_packet_compressed, write_string,
    write_varint,
};
use std::io::Write;
use std::net::TcpListener;
use std::time::{Duration, Instant};

#[test]
#[ignore = "Timing varies by host. Run with --profile fast --ignored --nocapture."]
fn play_loopback_latency() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let peer = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket.set_nodelay(true).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        for id in [0, 0] {
            assert_eq!(read_packet(&mut socket, None).unwrap().0, id);
        }
        let mut login = Vec::new();
        write_string(&mut login, "00000000-0000-3000-8000-000000000002").unwrap();
        write_string(&mut login, "Steve").unwrap();
        write_packet_compressed(&mut socket, 3, &[128, 2], None).unwrap();
        let limit = Some(256);
        write_packet_compressed(&mut socket, 2, &login, limit).unwrap();
        for (name, entities, chunk) in [
            ("idle", 0, false),
            ("movement", 128, false),
            ("chunk+movement", 128, true),
        ] {
            let mut burst = Vec::new();
            if chunk {
                let mut data = vec![0; 11];
                data[8] = 1;
                data[10] = 15;
                let size = 4 * 12288 + 256;
                write_varint(&mut data, size).unwrap();
                for i in 0..size {
                    data.push(((i / 64 + i % 7) % 16) as u8);
                }
                write_packet_compressed(&mut burst, 0x21, &data, limit).unwrap();
            }
            for i in 0..entities {
                write_packet_compressed(&mut burst, 0x15, &[i as u8, 1, 2, 3, 1], limit).unwrap();
            }
            let mut samples = Vec::new();
            for id in 0..1100 {
                let mut body = Vec::new();
                write_varint(&mut body, id).unwrap();
                let len = burst.len();
                write_packet_compressed(&mut burst, 0, &body, limit).unwrap();
                let start = Instant::now();
                socket.write_all(&burst).unwrap();
                let response = read_packet(&mut socket, limit).unwrap();
                let elapsed = start.elapsed().as_nanos();
                assert_eq!(response, (0, body));
                if id >= 100 {
                    samples.push(elapsed);
                }
                burst.truncate(len);
            }
            samples.sort_unstable();
            println!(
                "{name}: p50/p95/p99 (us) {:.1}/{:.1}/{:.1}",
                samples[499] as f64 / 1000.,
                samples[949] as f64 / 1000.,
                samples[989] as f64 / 1000.
            );
        }
    });
    let (mut client, _) = ProtocolClient::connect_offline("127.0.0.1", port, "Steve").unwrap();
    let (mut count, mut moves, mut chunks) = (0, 0, 0);
    let deadline = Instant::now() + Duration::from_secs(30);
    while count < 3300 && Instant::now() < deadline {
        match client.try_recv_mut() {
            Some(ServerPacket::KeepAlive(id)) => {
                assert_eq!(id, count % 1100);
                assert_eq!(moves, if count >= 1100 { 128 } else { 0 });
                assert_eq!(chunks, if count >= 2200 { 1 } else { 0 });
                client.send(ClientPacket::KeepAlive(id)).unwrap();
                count += 1;
                moves = 0;
                chunks = 0;
            }
            Some(ServerPacket::EntityRelMove { entity_id, .. }) => {
                assert_eq!(entity_id, moves);
                moves += 1;
            }
            Some(ServerPacket::ChunkData { .. }) => chunks += 1,
            None if client.is_connected() => std::hint::spin_loop(),
            other => panic!("Unexpected {other:?}"),
        }
    }
    peer.join().unwrap();
    assert_eq!(count, 3300);
}
