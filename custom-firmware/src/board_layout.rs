//! Virtual board contract shared by the ARM guest and the desktop emulator.
//! These registers exist only in the lab.
pub const PORT: u32 = 0x4000_0000;
pub const PRESSED_BUTTONS: u32 = PORT;
pub const ENCODER_DELTA: u32 = PORT + 4;
pub const SOFT_KEY_RGB: u32 = PORT + 8;
pub const LCD: u32 = PORT + 0x400;
#[path = "geometry.rs"]
pub(crate) mod geometry;
pub use geometry::*;

pub const HOME: u32 = 1;
#[path = "keys.rs"]
pub(crate) mod keys;
pub use keys::*;
pub const LOCAL: u32 = 64;

pub const WAKE: u32 = PORT + 20;
pub const TIME_MS: u32 = PORT + 24;
pub const RX_SIZE: u32 = PORT + 28;
pub const TX_SIZE: u32 = PORT + 32;
pub const MODE: u32 = PORT + 36;
pub const TX: u32 = PORT + 64;
pub const RX: u32 = PORT + 0x800;
pub const MAX_PACKET: usize = 6 + 17 + DISPLAY_BYTES;
pub const MAX_REPLY: usize = 6 + 4 + 32;

pub const PANEL: u32 = 1;
pub const RECEIVE: u32 = 2;
pub const DETACH: u32 = 3;
pub const WAITING: u32 = 0;
pub const STANDALONE: u32 = 1;
pub const LINKED: u32 = 2;
