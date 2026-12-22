//! Dual contacts on PD0..6 and PD8, grouped in physical key order.
use super::events::Events;
const ROWS: [usize; 8] = [4, 2, 0, 12, 10, 8, 6, 14];
// PD8 maps to bit zero. PD6..0 map to bits 1..7.
fn contacts(pins: u16, valid: u8) -> u8 {
    (((pins as u8 & 0x7f).reverse_bits()) | ((pins >> 8) as u8 & 1)) & valid
}

pub(super) struct Keybed {
    first: [u8; 8],
    second: [u8; 8],
    down: [u8; 8],
    blocked: [u8; 8],
    releasing: [u8; 8],
    started: [u32; 64],
    #[cfg(fast_refresh)]
    previous_rows: Option<[u16; 16]>,
}

impl Default for Keybed {
    fn default() -> Self {
        Self {
            first: [0; 8],
            second: [0; 8],
            down: [0; 8],
            blocked: [255; 8],
            releasing: [0; 8],
            started: [0; 64],
            #[cfg(fast_refresh)]
            previous_rows: None,
        }
    }
}

impl Keybed {
    pub fn scan(&mut self, rows: [u16; 16], now: u32, events: &mut Events) {
        // Identical pin samples still matter during the second release tick.
        // Always run the first sample to establish held-at-start suppression.
        #[cfg(fast_refresh)]
        {
            if self.previous_rows.as_ref() == Some(&rows) && self.releasing == [0; 8] {
                return;
            }
            self.previous_rows = Some(rows);
        }
        for (group, row) in ROWS.into_iter().enumerate() {
            let valid = if group == 7 { 0x1f } else { 0xff };
            let first = contacts(rows[row], valid);
            let second = contacts(rows[row + 1], valid);
            let closed = first | second;
            let new = first & !self.first[group];
            let sounding = self.down[group];
            // Ignore keys held at session start and impossible second-only starts.
            self.blocked[group] = (self.blocked[group] | (second & !first)) & closed;
            let attack = first & second & !(sounding | self.blocked[group]);
            let open = sounding & !closed;
            let release = self.releasing[group] & open;
            self.releasing[group] = open & !release;
            self.down[group] = (sounding | attack) & !release;
            self.first[group] = first;
            self.second[group] = second;
            // Bound per-key work to the edges, even when a chord is sustained.
            let mut changed = new | attack | release;
            while changed != 0 {
                let offset = changed.trailing_zeros();
                let bit = 1u8 << offset;
                changed &= changed - 1;
                let key = group * 8 + offset as usize;
                let note = 36 + key as u8;
                if new & bit != 0 {
                    self.started[key] = now;
                }
                if attack & bit != 0 {
                    let travel = now.wrapping_sub(self.started[key]).min(65535) as u16;
                    events.push(now, [0x90, note, 0], travel);
                } else if release & bit != 0 {
                    events.push(now, [0x80, note, 0], 0);
                }
            }
        }
    }

    #[cfg(adjustable_settling)]
    pub(super) fn contact_masks(&self) -> (u64, u64, u64) {
        (
            u64::from_le_bytes(self.first),
            u64::from_le_bytes(self.second),
            u64::from_le_bytes(self.down),
        )
    }

    pub fn snapshot(&self, out: &mut [u8]) {
        out[..8].copy_from_slice(&self.first);
        out[8..16].copy_from_slice(&self.second);
        out[16..24].copy_from_slice(&self.down);
    }
}
