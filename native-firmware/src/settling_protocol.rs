//! RF v1 row timing control for the 61-key scanner. Values are microseconds.
pub const CAPABILITIES: &[u8] =
    b"RF\x01\x02\x0e\0\x80\x40\x01\x04\x01\x0f\x0d\x1d\x24\x01\x3d\x08\x01\x01";
pub const READ_TIMING: &[u8] = b"RF\x01\x16\0\0";
pub const MAX_US: u8 = 20;
pub const DEFAULT_US: u8 = 12;
pub const CYCLES_PER_US: u32 = 16;

pub fn write_timing(microseconds: u8) -> Option<[u8; 7]> {
    (1..=MAX_US)
        .contains(&microseconds)
        .then_some([b'R', b'F', 1, 22, 1, 0, microseconds])
}
