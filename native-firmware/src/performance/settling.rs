//! Wait for the selected row using the same 16 MHz downcounter as the 1 ms scan.
use super::keybed::Keybed;
use crate::{
    panel::{read, write},
    settling_protocol::*,
};

const SELECT_ROW: usize = 0x5000_0818;
const READ_COLUMNS: usize = 0x5000_0c10;
const SYSTICK_VALUE: usize = 0xe000_e018;
const PERIOD: u32 = CYCLES_PER_US * 1000;
const SELECTORS: [u32; 16] = [2, 34, 10, 42, 6, 38, 0, 32, 8, 40, 4, 36, 12, 44, 14, 46];

fn elapsed(start: u32, end: u32) -> u32 {
    if end <= start {
        start - end
    } else {
        start + PERIOD - end
    }
}

// Keep the polling loop small on Thumb-1. Include a bounded fallback for a stopped clock.
#[inline(never)]
fn wait_for_row(cycles: u32) -> bool {
    let start = read(SYSTICK_VALUE);
    for _ in 0..64 {
        if elapsed(start, read(SYSTICK_VALUE)) >= cycles {
            return true;
        }
    }
    false
}

pub(super) fn sample_rows(delay_us: u8) -> Option<([u16; 16], u16)> {
    let mut rows = [0; 16];
    let cycles = u32::from(delay_us) * CYCLES_PER_US;
    let begin = read(SYSTICK_VALUE);
    for (sample, high) in rows.iter_mut().zip(SELECTORS) {
        write(SELECT_ROW, high | ((high ^ 0x2f) << 16));
        // SAFETY: order the GPIO store before the first timestamp.
        unsafe { core::arch::asm!("dsb", options(nostack, preserves_flags)) }
        if !wait_for_row(cycles) {
            return None;
        }
        *sample = !read(READ_COLUMNS) as u16;
    }
    Some((rows, elapsed(begin, read(SYSTICK_VALUE)) as u16))
}

#[derive(Default)]
struct Observations {
    scans: u32,
    peak_cycles: u16,
    first_only: [u8; 8],
    second_only: [u8; 8],
}

pub(super) struct RowTiming {
    active: u8,
    requested: u8,
    pub(super) timeouts: u16,
    observed: Observations,
}

impl Default for RowTiming {
    fn default() -> Self {
        Self {
            active: DEFAULT_US,
            requested: DEFAULT_US,
            timeouts: 0,
            observed: Default::default(),
        }
    }
}

impl RowTiming {
    pub fn observe(&mut self, keys: &Keybed, duration: u16) {
        let (a, b, down) = keys.contact_masks();
        // Include the debounced release phase. A new delay never splits a strike.
        if self.requested != self.active
            && a | b | down == 0
            && super::capture::try_delay(self.requested)
        {
            self.active = self.requested;
            self.observed = Observations::default();
            return;
        }
        let stats = &mut self.observed;
        stats.scans = stats.scans.saturating_add(1);
        stats.peak_cycles = stats.peak_cycles.max(duration);
        stats.first_only = (u64::from_le_bytes(stats.first_only) | (a & !b)).to_le_bytes();
        stats.second_only = (u64::from_le_bytes(stats.second_only) | (b & !a)).to_le_bytes();
    }

    pub fn exchange(&mut self, packet: &[u8], reply: &mut [u8; 36]) -> Option<usize> {
        if packet != READ_TIMING {
            let us = *packet.get(6)?;
            if packet != write_timing(us)? {
                return None;
            }
            self.requested = us;
        }
        let stats = &self.observed;
        reply[..8].copy_from_slice(&[b'R', b'F', 1, 23, 26, 0, self.active, self.requested]);
        reply[8..10].copy_from_slice(&self.timeouts.to_le_bytes());
        reply[10..12].copy_from_slice(&stats.peak_cycles.to_le_bytes());
        reply[12..16].copy_from_slice(&stats.scans.to_le_bytes());
        reply[16..24].copy_from_slice(&stats.first_only);
        reply[24..32].copy_from_slice(&stats.second_only);
        Some(32)
    }
}
