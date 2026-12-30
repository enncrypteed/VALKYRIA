//! Binary `.mctrace` format for Protocol 47 (Minecraft 1.8.9) packet captures.
//!
//! Format:
//! - Magic: `b"MCTRACE1"` (8 bytes)
//! - Version: `u32` LE (`1`)
//! - Username: `u16` LE len + UTF-8 bytes
//! - Record count: `u32` LE
//! - Records (repeated):
//!   - `direction`: `u8` (`0` = C2S, `1` = S2C)
//!   - `tick`: `u32` LE (incremented on every Play C03/C04/C05/C06 client tick packet)
//!   - `elapsed_us`: `u64` LE (microseconds since recording start)
//!   - `packet_id`: `i32` LE (uncompressed Protocol 47 Play packet id)
//!   - `payload_len`: `u32` LE
//!   - `payload`: `[u8; payload_len]`

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const MCTRACE_MAGIC: &[u8; 8] = b"MCTRACE1";
pub const MCTRACE_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    C2S = 0,
    S2C = 1,
}

impl Direction {
    pub fn from_u8(v: u8) -> io::Result<Self> {
        match v {
            0 => Ok(Self::C2S),
            1 => Ok(Self::S2C),
            other => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("invalid .mctrace direction byte: {other}"),
            )),
        }
    }
}

/// Returns `true` if `packet_id` is a vanilla 1.8.9 client physics-tick packet
/// (`C03Player`, `C04PlayerPosition`, `C05PlayerLook`, `C06PlayerPosLook`).
pub fn is_c2s_tick_boundary(packet_id: i32) -> bool {
    matches!(packet_id, 0x03..=0x06)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TracePacket {
    pub direction: Direction,
    pub tick: u32,
    pub elapsed_us: u64,
    pub packet_id: i32,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McTrace {
    pub username: String,
    pub packets: Vec<TracePacket>,
}

impl McTrace {
    pub fn new(username: impl Into<String>) -> Self {
        Self {
            username: username.into(),
            packets: Vec::new(),
        }
    }

    pub fn push(
        &mut self,
        direction: Direction,
        tick: u32,
        elapsed_us: u64,
        packet_id: i32,
        payload: Vec<u8>,
    ) {
        self.packets.push(TracePacket {
            direction,
            tick,
            elapsed_us,
            packet_id,
            payload,
        });
    }

    pub fn total_ticks(&self) -> u32 {
        self.packets.iter().map(|p| p.tick).max().unwrap_or(0)
    }

    pub fn c2s_packets(&self) -> impl Iterator<Item = &TracePacket> {
        self.packets.iter().filter(|p| p.direction == Direction::C2S)
    }

    pub fn s2c_packets(&self) -> impl Iterator<Item = &TracePacket> {
        self.packets.iter().filter(|p| p.direction == Direction::S2C)
    }

    pub fn write_to<W: Write>(&self, w: &mut W) -> io::Result<()> {
        w.write_all(MCTRACE_MAGIC)?;
        w.write_all(&MCTRACE_VERSION.to_le_bytes())?;
        let user_bytes = self.username.as_bytes();
        let user_len = u16::try_from(user_bytes.len()).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "username too long for .mctrace")
        })?;
        w.write_all(&user_len.to_le_bytes())?;
        w.write_all(user_bytes)?;
        let count = u32::try_from(self.packets.len()).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "too many packets for .mctrace")
        })?;
        w.write_all(&count.to_le_bytes())?;
        for pkt in &self.packets {
            w.write_all(&[pkt.direction as u8])?;
            w.write_all(&pkt.tick.to_le_bytes())?;
            w.write_all(&pkt.elapsed_us.to_le_bytes())?;
            w.write_all(&pkt.packet_id.to_le_bytes())?;
            let plen = u32::try_from(pkt.payload.len()).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidInput, "packet payload too large")
            })?;
            w.write_all(&plen.to_le_bytes())?;
            w.write_all(&pkt.payload)?;
        }
        Ok(())
    }

    pub fn read_from<R: Read>(r: &mut R) -> io::Result<Self> {
        let mut magic = [0u8; 8];
        r.read_exact(&mut magic)?;
        if &magic != MCTRACE_MAGIC {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid .mctrace magic header",
            ));
        }
        let mut u32_buf = [0u8; 4];
        r.read_exact(&mut u32_buf)?;
        let version = u32::from_le_bytes(u32_buf);
        if version != MCTRACE_VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unsupported .mctrace version {version}"),
            ));
        }
        let mut u16_buf = [0u8; 2];
        r.read_exact(&mut u16_buf)?;
        let user_len = u16::from_le_bytes(u16_buf) as usize;
        let mut user_bytes = vec![0u8; user_len];
        r.read_exact(&mut user_bytes)?;
        let username = String::from_utf8(user_bytes).map_err(|e| {
            io::Error::new(io::ErrorKind::InvalidData, format!("invalid username utf8: {e}"))
        })?;

        r.read_exact(&mut u32_buf)?;
        let count = u32::from_le_bytes(u32_buf) as usize;
        let mut packets = Vec::with_capacity(count.min(65_536));
        for _ in 0..count {
            let mut dir_buf = [0u8; 1];
            r.read_exact(&mut dir_buf)?;
            let direction = Direction::from_u8(dir_buf[0])?;

            r.read_exact(&mut u32_buf)?;
            let tick = u32::from_le_bytes(u32_buf);

            let mut u64_buf = [0u8; 8];
            r.read_exact(&mut u64_buf)?;
            let elapsed_us = u64::from_le_bytes(u64_buf);

            r.read_exact(&mut u32_buf)?;
            let packet_id = i32::from_le_bytes(u32_buf);

            r.read_exact(&mut u32_buf)?;
            let plen = u32::from_le_bytes(u32_buf) as usize;
            if plen > 16 * 1024 * 1024 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("packet payload exceeds 16 MiB: {plen}"),
                ));
            }
            let mut payload = vec![0u8; plen];
            r.read_exact(&mut payload)?;

            packets.push(TracePacket {
                direction,
                tick,
                elapsed_us,
                packet_id,
                payload,
            });
        }

        Ok(Self { username, packets })
    }

    pub fn save_file(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let mut w = BufWriter::new(File::create(path)?);
        self.write_to(&mut w)?;
        w.flush()
    }

    pub fn load_file(path: &Path) -> io::Result<Self> {
        let mut r = BufReader::new(File::open(path)?);
        Self::read_from(&mut r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn mctrace_binary_roundtrip() {
        let mut trace = McTrace::new("ReplayBot");
        trace.push(Direction::S2C, 0, 100, 0x01, vec![0, 0, 0, 1, 0, 0, 1, 20]);
        trace.push(Direction::C2S, 1, 50_100, 0x04, vec![1, 2, 3, 4]);
        trace.push(Direction::S2C, 1, 50_900, 0x23, vec![0xAA, 0xBB]);
        let mut buf = Vec::new();
        trace.write_to(&mut buf).unwrap();
        let decoded = McTrace::read_from(&mut Cursor::new(&buf)).unwrap();
        assert_eq!(decoded, trace);
        assert_eq!(decoded.total_ticks(), 1);
        assert_eq!(decoded.c2s_packets().count(), 1);
        assert_eq!(decoded.s2c_packets().count(), 2);
    }
}
