//! The framing used by the controller and the dock.
//!
//! ```text
//! byte: 0     1    2    3    4    5 ..          3+len
//!       RID   5A   A5   cmd  len  payload...    checksum
//! ```
//! `len` counts `cmd`, `len` and the payload (`payload.len() + 2`).
//! `checksum` = sum (u8, wrapping) of `buf[3 .. 3+len]`.
//! Real-time commands (force trigger, vibration) use neither checksum nor `len`.

pub const MAGIC: [u8; 2] = [0x5A, 0xA5];

/// Usual packet size.
pub const PACKET_SIZE: usize = 32;

/// A packet ready for `hid_write`. Byte 0 is the report ID, filled in by the transport.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    pub cmd: u8,
    pub bytes: Vec<u8>,
}

impl Packet {
    /// A packet with `len` + checksum (most configuration commands).
    pub fn framed(cmd: u8, payload: &[u8]) -> Self {
        Self::framed_sized(cmd, payload, PACKET_SIZE)
    }

    pub fn framed_sized(cmd: u8, payload: &[u8], size: usize) -> Self {
        let len = payload.len() + 2;
        assert!(3 + len < size, "payload too big for the packet");
        let mut b = vec![0u8; size];
        b[1] = MAGIC[0];
        b[2] = MAGIC[1];
        b[3] = cmd;
        b[4] = len as u8;
        b[5..5 + payload.len()].copy_from_slice(payload);
        b[3 + len] = checksum(&b[3..3 + len]);
        Packet { cmd, bytes: b }
    }

    /// A raw packet: `[RID][5A][A5][cmd][body...]`, no len/checksum.
    pub fn raw(cmd: u8, body: &[u8]) -> Self {
        let mut b = vec![0u8; PACKET_SIZE];
        b[1] = MAGIC[0];
        b[2] = MAGIC[1];
        b[3] = cmd;
        b[4..4 + body.len()].copy_from_slice(body);
        Packet { cmd, bytes: b }
    }

    pub fn with_report_id(mut self, rid: u8) -> Self {
        self.bytes[0] = rid;
        self
    }
}

pub fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |a, &b| a.wrapping_add(b))
}

/// The device's reply, already without the report ID: `[5A][A5][cmd][...]`.
#[derive(Debug, Clone, Copy)]
pub struct Ack<'a> {
    pub data: &'a [u8],
}

impl<'a> Ack<'a> {
    pub fn parse(data: &'a [u8]) -> Option<Self> {
        (data.len() >= 4 && data[0] == MAGIC[0] && data[1] == MAGIC[1]).then_some(Ack { data })
    }

    pub fn cmd(&self) -> u8 {
        self.data[2]
    }

    /// In "set" commands, `data[4] == 0` means success.
    pub fn status_ok(&self) -> bool {
        self.data.get(4) == Some(&0)
    }
}

/// Removes the report ID from the start, if there is one.
/// It is also removed when byte 0 isn't the magic but byte 1 is (unknown report ID).
pub fn strip_report_id(buf: &[u8], in_report_id: Option<u8>) -> &[u8] {
    let starts_with_rid = in_report_id.is_some() && buf.first().copied() == in_report_id;
    let magic_at_1 = buf.first() != Some(&MAGIC[0]) && buf.get(1) == Some(&MAGIC[0]);
    if starts_with_rid || magic_at_1 {
        &buf[1..]
    } else {
        buf
    }
}

/// Writes the version the way Space Station shows it: `a>>4 . a&F . b>>4 . b&F`.
pub fn version(a: u8, b: u8) -> Option<String> {
    let v = format!("{}.{}.{}.{}", a >> 4, a & 0xF, b >> 4, b & 0xF);
    (a != 0 || b != 0).then_some(v)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heartbeat_frame() {
        // heartbeat: cmd 1, len 2, crc in [5] = 1 + 2
        let p = Packet::framed(0x01, &[]);
        assert_eq!(&p.bytes[..7], &[0, 0x5A, 0xA5, 0x01, 0x02, 0x03, 0]);
        assert_eq!(p.bytes.len(), 32);
    }

    #[test]
    fn enable_raw_data_frame() {
        // command 0x11, the data streams: len 7, payload 5 bytes, crc in [10]
        let p = Packet::framed(0x11, &[0xFF, 1, 0xFF, 0xFF, 0xFF]);
        assert_eq!(p.bytes[4], 7);
        let expect = 0x11u8
            .wrapping_add(7)
            .wrapping_add(0xFF)
            .wrapping_add(1)
            .wrapping_add(0xFF)
            .wrapping_add(0xFF)
            .wrapping_add(0xFF);
        assert_eq!(p.bytes[10], expect);
    }

    #[test]
    fn strip_rid() {
        assert_eq!(strip_report_id(&[6, 0x5A, 0xA5, 1], Some(6)), &[0x5A, 0xA5, 1]);
        assert_eq!(strip_report_id(&[0x5A, 0xA5, 1], Some(6)), &[0x5A, 0xA5, 1]);
        assert_eq!(strip_report_id(&[0x5A, 0xA5, 1], None), &[0x5A, 0xA5, 1]);
    }

    #[test]
    fn versions() {
        assert_eq!(version(0x70, 0x30).as_deref(), Some("7.0.3.0"));
        assert_eq!(version(0, 0), None);
    }
}
