//! Protocol 47 entity metadata (S1C). Each header combines the field type
//! in the high three bits with a five-bit DataWatcher index.

use super::{ItemStack, ServerArmorStand, WirePacket, write_item_stack, write_string, write_varint};
use Value::*;

enum Value<'a> {
    Byte(u8),
    Short(i16),
    Int(i32),
    Float(f32),
    Text(&'a str),
    Item(Option<&'a ItemStack>),
    Rotation([f32; 3]),
}

fn metadata(entity_id: i32, capacity: usize, entries: &[(u8, Value<'_>)]) -> WirePacket {
    let mut buf = Vec::with_capacity(capacity);
    let _ = write_varint(&mut buf, entity_id);
    for (index, value) in entries {
        let kind = match value {
            Byte(_) => 0,
            Short(_) => 1,
            Int(_) => 2,
            Float(_) => 3,
            Text(_) => 4,
            Item(_) => 5,
            Rotation(_) => 7,
        };
        buf.push((kind << 5) | (index & 0x1f));
        match value {
            Byte(v) => buf.push(*v),
            Short(v) => buf.extend_from_slice(&v.to_be_bytes()),
            Int(v) => buf.extend_from_slice(&v.to_be_bytes()),
            Float(v) => buf.extend_from_slice(&v.to_be_bytes()),
            Text(v) => {
                let _ = write_string(&mut buf, v);
            }
            Item(v) => {
                let _ = write_item_stack(&mut buf, *v);
            }
            Rotation(angles) => {
                for angle in angles {
                    buf.extend_from_slice(&angle.to_be_bytes());
                }
            }
        }
    }
    buf.push(0x7f);
    WirePacket::new(0x1c, buf)
}

pub(crate) fn pkt_entity_metadata_byte(entity_id: i32, index: u8, value: u8) -> WirePacket {
    metadata(entity_id, 8, &[(index, Byte(value))])
}

pub(crate) fn pkt_md_short(entity_id: i32, index: u8, value: i16) -> WirePacket {
    metadata(entity_id, 10, &[(index, Short(value))])
}

pub(crate) fn pkt_md_int(entity_id: i32, index: u8, value: i32) -> WirePacket {
    metadata(entity_id, 12, &[(index, Int(value))])
}

pub(crate) fn pkt_md_float(entity_id: i32, index: u8, value: f32) -> WirePacket {
    metadata(entity_id, 12, &[(index, Float(value))])
}

pub(crate) fn pkt_entity_metadata_string(entity_id: i32, index: u8, val: &str) -> WirePacket {
    metadata(entity_id, 12 + val.len(), &[(index, Text(val))])
}

pub(crate) fn pkt_entity_metadata_item(entity_id: i32, item: &ItemStack) -> WirePacket {
    metadata(entity_id, 20, &[(10, Item(Some(item)))])
}

pub(crate) fn pkt_entity_metadata_firework(entity_id: i32, item: &ItemStack) -> WirePacket {
    metadata(entity_id, 24, &[(8, Item(Some(item)))])
}

pub(crate) fn pkt_entity_metadata_item_frame(
    entity_id: i32,
    item: Option<&ItemStack>,
    rotation: u8,
) -> WirePacket {
    metadata(entity_id, 24, &[(8, Item(item)), (9, Byte(rotation % 8))])
}

pub(crate) fn pkt_entity_metadata_flags(entity_id: i32, flags: u8) -> WirePacket {
    pkt_entity_metadata_byte(entity_id, 0, flags)
}

pub(crate) fn pkt_entity_metadata_air(entity_id: i32, air: i16) -> WirePacket {
    pkt_md_short(entity_id, 1, air)
}

pub(crate) fn pkt_entity_metadata_health(entity_id: i32, health: f32) -> WirePacket {
    pkt_md_float(entity_id, 6, health)
}

pub(crate) fn pkt_entity_metadata_absorption(entity_id: i32, absorption: f32) -> WirePacket {
    pkt_md_float(entity_id, 17, absorption)
}

pub(crate) fn pkt_entity_metadata_sheep(entity_id: i32, color: u8, sheared: bool) -> WirePacket {
    pkt_entity_metadata_byte(entity_id, 16, (color & 15) | (u8::from(sheared) << 4))
}

pub(crate) fn pkt_entity_metadata_age(entity_id: i32, age_byte: i8) -> WirePacket {
    pkt_entity_metadata_byte(entity_id, 12, age_byte as u8)
}

pub(crate) fn pkt_entity_metadata_wolf_collar(entity_id: i32, collar_color: u8) -> WirePacket {
    pkt_entity_metadata_byte(entity_id, 20, collar_color & 15)
}

pub(crate) fn pkt_entity_metadata_pig_saddled(entity_id: i32, saddled: bool) -> WirePacket {
    pkt_entity_metadata_byte(entity_id, 16, u8::from(saddled))
}

pub(crate) fn pkt_entity_metadata_tameable(
    entity_id: i32,
    tamed: bool,
    sitting: bool,
    owner_uuid: Option<&str>,
) -> WirePacket {
    let flags = (u8::from(tamed) << 2) | u8::from(sitting);
    match owner_uuid {
        Some(owner) => metadata(entity_id, 48, &[(16, Byte(flags)), (17, Text(owner))]),
        None => pkt_entity_metadata_byte(entity_id, 16, flags),
    }
}

pub(crate) fn pkt_entity_metadata_custom_name(entity_id: i32, name: &str) -> WirePacket {
    pkt_entity_metadata_custom_name_visible(entity_id, name, false)
}

pub(crate) fn pkt_entity_metadata_custom_name_visible(
    entity_id: i32,
    name: &str,
    always_show: bool,
) -> WirePacket {
    metadata(
        entity_id,
        name.len() + 16,
        &[(2, Text(name)), (3, Byte(always_show.into()))],
    )
}

pub(crate) fn pkt_entity_metadata_horse(
    entity_id: i32,
    flags: i32,
    horse_type: u8,
    variant: i32,
    owner_uuid: &str,
    armor: i32,
) -> WirePacket {
    metadata(
        entity_id,
        32 + owner_uuid.len(),
        &[
            (16, Int(flags)),
            (19, Byte(horse_type)),
            (20, Int(variant)),
            (21, Text(owner_uuid)),
            (22, Int(armor)),
        ],
    )
}

pub(crate) fn pkt_entity_metadata_armor_stand(ast: &ServerArmorStand) -> WirePacket {
    let flags = u8::from(ast.small)
        | (u8::from(ast.no_gravity) << 1)
        | (u8::from(ast.show_arms) << 2)
        | (u8::from(ast.no_base_plate) << 3)
        | (u8::from(ast.marker) << 4);
    metadata(
        ast.entity_id,
        96,
        &[
            // Always send index zero so clearing invisibility restores the model.
            (0, Byte(if ast.invisible { 0x20 } else { 0 })),
            (10, Byte(flags)),
            (11, Rotation(ast.head_pose)),
            (12, Rotation(ast.body_pose)),
            (13, Rotation(ast.left_arm_pose)),
            (14, Rotation(ast.right_arm_pose)),
            (15, Rotation(ast.left_leg_pose)),
            (16, Rotation(ast.right_leg_pose)),
        ],
    )
}

pub(crate) fn pkt_entity_metadata_minecart_display(
    entity_id: i32,
    display_tile: i32,
    display_data: i32,
    display_offset: i32,
) -> WirePacket {
    let packed = (display_tile & 0xffff) | ((display_data & 0xffff) << 16);
    metadata(
        entity_id,
        24,
        &[(20, Int(packed)), (21, Int(display_offset)), (22, Byte(1))],
    )
}

pub(crate) fn pkt_entity_metadata_vehicle_wobble(
    entity_id: i32,
    shaking_power: i32,
    shaking_dir: i32,
    damage_taken: f32,
) -> WirePacket {
    metadata(
        entity_id,
        24,
        &[
            (17, Int(shaking_power)),
            (18, Int(shaking_dir)),
            (19, Float(damage_taken)),
        ],
    )
}
