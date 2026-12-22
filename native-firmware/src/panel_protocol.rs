//! Private SMALL v1 extensions. All counts and indices are logical, never GPIO addresses.
pub const SWITCH_COUNT: usize = 29;
pub const LAMP_COUNT: usize = 36;
pub const PAGE_SIZE: usize = 6;
pub const SNAPSHOT: &[u8] = b"RF\x01\x08\0\0";
pub const CAPABILITIES: &[u8] = b"RF\x01\x02\x0a\0\x80\x40\x01\x04\x01\x0f\x0b\x1d\x24\x01";
pub const INHERIT: [u8; 3] = [255; 3];
pub const HOLD: u8 = 0x40;
pub const RELEASE: u8 = 0x80;
pub const EVENT_BYTES: usize = 12;
pub const FRAME_BYTES: usize = LAMP_COUNT * 3;
pub const SWITCH_ROUTES: [u8; 30] = [
    2, 4, 5, 3, 1, 0, 16, 20, 21, 17, 13, 12, 18, 22, 23, 19, 15, 14, 24, 25, 26, 27, 28, 255, 11,
    10, 8, 9, 7, 6,
];

pub fn valid_frame(payload: &[u8]) -> bool {
    payload.len() == FRAME_BYTES
        && payload
            .chunks_exact(3)
            .all(|rgb| rgb == INHERIT || rgb.iter().all(|&c| c <= 63))
}

pub fn page_request(page: u8) -> [u8; 7] {
    [b'R', b'F', 1, 12, 1, 0, page]
}
