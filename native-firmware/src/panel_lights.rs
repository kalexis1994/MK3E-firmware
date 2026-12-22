//! One foreground writer. DMA reads only the separately encoded waveform.
use crate::{led_bus, panel_protocol::*};
use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

const ORDER: [usize; LAMP_COUNT] = [
    6, 7, 11, 9, 10, 8, 27, 26, 25, 24, 23, 22, 21, 20, 16, 17, 18, 19, 15, 14, 13, 12, 31, 30, 29,
    28, 0, 1, 2, 3, 4, 5, 32, 33, 34, 35,
];
static OUTPUT: [AtomicU8; FRAME_BYTES] = [const { AtomicU8::new(0) }; FRAME_BYTES];

// Keep the aggregate channel value within four full white soft keys.
// This is a conservative software ceiling, not a measured current limit.
const CHANNEL_BUDGET: u32 = 4 * 3 * 63;
pub struct Lighting {
    overrides: [[u8; 3]; LAMP_COUNT],
    revision: u32,
}
impl Default for Lighting {
    fn default() -> Self {
        Self {
            overrides: [INHERIT; LAMP_COUNT],
            revision: 0,
        }
    }
}
impl Lighting {
    pub fn refresh(&self, soft: [[u8; 3]; 4], brightness: u8) {
        let mut next = [0u8; FRAME_BYTES];
        let mut total = 0;
        for (i, rgb) in self.overrides.iter().enumerate() {
            let color = if *rgb != INHERIT {
                *rgb
            } else if (24..28).contains(&i) {
                soft[i - 24]
            } else {
                [0; 3]
            };
            for (dst, c) in next[3 * i..].iter_mut().zip(color) {
                *dst = ((c as u32 * brightness as u32 + 31) / 63) as u8;
                total += *dst as u32;
            }
        }
        let mut changed = false;
        for (cell, c) in OUTPUT.iter().zip(next) {
            let value = if total > CHANNEL_BUDGET {
                (c as u32 * CHANNEL_BUDGET / total) as u8
            } else {
                c
            };
            if cell.load(Relaxed) != value {
                cell.store(value, Relaxed);
                changed = true;
            }
        }
        if changed {
            led_bus::PENDING.store(true, Relaxed);
        }
    }

    pub fn replace(&mut self, payload: &[u8], reply: &mut [u8; 36]) -> Option<usize> {
        if !valid_frame(payload) {
            return None;
        }
        for (color, bytes) in self.overrides.iter_mut().zip(payload.chunks_exact(3)) {
            color.copy_from_slice(bytes);
        }
        self.revision = self.revision.wrapping_add(1);
        reply[..6].copy_from_slice(b"RF\x01\x0b\x04\0");
        reply[6..10].copy_from_slice(&self.revision.to_le_bytes());
        Some(10)
    }

    pub fn read(&self, page: u8, brightness: u8, reply: &mut [u8; 36]) -> Option<usize> {
        let first = page as usize * PAGE_SIZE * 3;
        let cells = OUTPUT.get(first..first + PAGE_SIZE * 3)?;
        reply[..8].copy_from_slice(&[b'R', b'F', 1, 13, 24, 0, page, brightness]);
        reply[8..12].copy_from_slice(&self.revision.to_le_bytes());
        for (dest, cell) in reply[12..30].iter_mut().zip(cells) {
            *dest = cell.load(Relaxed);
        }
        Some(30)
    }
}

pub fn encode(wave: &mut [u16], _legacy_planes: &[u16; 18]) {
    for (slot, lamp) in ORDER.into_iter().enumerate() {
        for (channel, component) in [1, 0, 2].into_iter().enumerate() {
            let value = OUTPUT[3 * lamp + component].load(Relaxed);
            for bit in 0..6 {
                if value & (1 << bit) != 0 {
                    wave[slot * 24 + channel * 8 + 7 - bit] = 10;
                }
            }
        }
    }
}
