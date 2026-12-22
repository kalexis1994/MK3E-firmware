//! Fixed RF v1 performance messages shared by the MCU, emulator and host.
pub const CAPABILITIES: &[u8] =
    b"RF\x01\x02\x0d\0\x80\x40\x01\x04\x01\x0f\x0c\x1d\x24\x01\x3d\x08\x01";
pub const CONTACTS: &[u8] = b"RF\x01\x10\0\0";
pub const PADS: &[u8] = b"RF\x01\x12\0\0";
pub const EVENTS: &[u8] = b"RF\x01\x14\0\0";
pub const PAD_NOTES: [u8; 8] = [40, 41, 42, 43, 36, 37, 38, 39];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Thresholds {
    pub attack: u16,
    pub release: u16,
}

impl Thresholds {
    pub fn packet(self) -> [u8; 10] {
        let [a, b] = self.attack.to_le_bytes();
        let [c, d] = self.release.to_le_bytes();
        [b'R', b'F', 1, 14, 4, 0, a, b, c, d]
    }
    pub fn parse(packet: &[u8]) -> Option<Self> {
        let [b'R', b'F', 1, 14, 4, 0, a, b, c, d] = *packet else {
            return None;
        };
        let attack = u16::from_le_bytes([a, b]);
        let release = u16::from_le_bytes([c, d]);
        (release < attack && attack <= 4095).then_some(Self { attack, release })
    }
}
