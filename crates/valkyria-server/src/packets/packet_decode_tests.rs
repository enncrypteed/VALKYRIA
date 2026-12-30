use super::*;

#[test]
fn decode_c0f_c18_and_c19_play_packets_exact_protocol_47() {
    // 0x0F C0FPacketConfirmTransaction: (window_id: i8, action_number: i16, accepted: bool)
    let mut p_tx = Vec::new();
    p_tx.push(2u8);
    p_tx.extend_from_slice(&42i16.to_be_bytes());
    p_tx.push(1u8);
    match decode_client_packet(0x0F, &p_tx).unwrap() {
        DecodedClientPacket::ConfirmTransaction {
            window_id,
            action_number,
            accepted,
        } => {
            assert_eq!(window_id, 2);
            assert_eq!(action_number, 42);
            assert!(accepted);
        }
        other => panic!("expected ConfirmTransaction, got {:?}", other),
    }

    // 0x18 C18PacketSpectate: 16-byte UUID
    let uuid = [1u8, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    match decode_client_packet(0x18, &uuid).unwrap() {
        DecodedClientPacket::Spectate { target_uuid } => assert_eq!(target_uuid, uuid),
        other => panic!("expected Spectate, got {:?}", other),
    }

    // 0x19 C19PacketResourcePackStatus: (hash: String, status: VarInt)
    let mut p_rp = Vec::new();
    write_string(&mut p_rp, "deadbeef").unwrap();
    write_varint(&mut p_rp, 3).unwrap();
    match decode_client_packet(0x19, &p_rp).unwrap() {
        DecodedClientPacket::ResourcePackStatus { hash, status } => {
            assert_eq!(hash, "deadbeef");
            assert_eq!(status, 3);
        }
        other => panic!("expected ResourcePackStatus, got {:?}", other),
    }
}

#[test]
fn encode_vanilla_chat_player_and_map_chunk_bulk_roundtrip() {
    use valkyria_protocol::ServerPacket;

    // 1. Vanilla `chat.type.text` player chat component
    let pkt = pkt_chat_player(
        "Steve",
        "8667ba71-b85a-4004-af54-457a9734eed7",
        "hello \"world\"",
    );
    assert_eq!(pkt.id, 0x02);
    match ServerPacket::decode(pkt.id, &pkt.payload).unwrap() {
        ServerPacket::Chat { json, position } => {
            assert_eq!(position, 0);
            let expected = r#"{"translate":"chat.type.text","with":[{"insertion":"Steve","clickEvent":{"action":"suggest_command","value":"/msg Steve "},"hoverEvent":{"action":"show_entity","value":"{id:\"8667ba71-b85a-4004-af54-457a9734eed7\",name:\"Steve\"}"},"text":"Steve"},"hello \"world\""]}"#;
            assert_eq!(json, expected);
        }
        other => panic!("expected Chat packet, got {:?}", other),
    }

    // 2. Vanilla `0x26 MapChunkBulk` roundtrip (Overworld has_sky=true & Nether has_sky=false)
    for has_sky in [true, false] {
        let mut c0 = ChunkColumnData::new(-2, 3);
        c0.set_block(0, 0, 0, block_states::BEDROCK);
        let mut c1 = ChunkColumnData::new(-1, 3);
        c1.set_block(1, 20, 2, block_states::STONE);
        let (m0, d0) = c0.encode_s21(has_sky);
        let (m1, d1) = c1.encode_s21(has_sky);
        let bulk = pkt_map_chunk_bulk(&[(-2, 3, m0, d0.clone()), (-1, 3, m1, d1.clone())], has_sky);
        assert_eq!(bulk.id, 0x26);
        match ServerPacket::decode(bulk.id, &bulk.payload).unwrap() {
            ServerPacket::MapChunkBulk {
                has_sky: dec_sky,
                chunks,
            } => {
                assert_eq!(dec_sky, has_sky);
                assert_eq!(chunks.len(), 2);
                assert_eq!(chunks[0].chunk_x, -2);
                assert_eq!(chunks[0].chunk_z, 3);
                assert_eq!(chunks[0].bitmask, m0);
                assert_eq!(chunks[0].data, d0);
                assert_eq!(chunks[1].chunk_x, -1);
                assert_eq!(chunks[1].chunk_z, 3);
                assert_eq!(chunks[1].bitmask, m1);
                assert_eq!(chunks[1].data, d1);
            }
            other => panic!("expected MapChunkBulk, got {:?}", other),
        }
    }
}

#[test]
fn metadata_wire_types_and_terminators() {
    // Entity 300 exercises a multi-byte VarInt. An empty stack occupies two bytes.
    let frame = pkt_entity_metadata_item_frame(300, None, 10);
    assert_eq!(frame.id, 0x1c);
    assert_eq!(frame.payload, [0xac, 2, 0xa8, 0xff, 0xff, 9, 2, 0x7f]);
    assert_eq!(
        pkt_entity_metadata_sheep(1, 0xff, true).payload,
        [1, 16, 31, 127]
    );
    assert_eq!(
        pkt_entity_metadata_air(1, -2).payload,
        [1, 33, 255, 254, 127]
    );
    assert_eq!(
        pkt_entity_metadata_health(1, 1.0).payload,
        [1, 102, 63, 128, 0, 0, 127]
    );
    assert_eq!(
        pkt_entity_metadata_tameable(1, true, true, None).payload,
        [1, 16, 5, 127]
    );
    assert_eq!(
        pkt_entity_metadata_tameable(1, true, false, Some("A")).payload,
        [1, 16, 4, 145, 1, 65, 127]
    );
}
