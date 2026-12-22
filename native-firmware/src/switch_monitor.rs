//! SysTick collects switch edges independently of the SMALL display queue.
use crate::panel_protocol::{EVENT_BYTES, HOLD, RELEASE, SWITCH_COUNT};

#[derive(Default)]
pub struct SwitchMonitor {
    tick: u32,
    raw: u32,
    previous: u32,
    stable: u32,
    held: u32,
    since: [u32; SWITCH_COUNT],
    queue: [[u8; 32]; 2],
    head: usize,
    used: usize,
    dropped: u16,
}

impl SwitchMonitor {
    pub fn resync(&mut self) {
        self.head = 0;
        self.used = 0;
        self.dropped = 0;
    }

    fn push(&mut self, code: u8) {
        if self.used == 64 {
            self.dropped = self.dropped.saturating_add(1);
        } else {
            let i = (self.head + self.used) % 64;
            self.queue[i / 32][i % 32] = code;
            self.used += 1;
        }
    }

    pub fn scan(&mut self, raw: u32, now: u32, hold_ms: u16) {
        self.tick = now;
        let bouncing = (self.raw ^ raw) | (self.previous ^ raw);
        self.previous = self.raw;
        self.raw = raw;
        let down = (self.stable & bouncing) | (raw & !bouncing);
        let mut pending = (down ^ self.stable) | (down & !self.held);
        while pending != 0 {
            let index = pending.trailing_zeros() as usize;
            pending &= pending - 1;
            let bit = 1 << index;
            let code = index as u8 + 1;
            if self.stable & bit == 0 {
                self.since[index] = now;
                self.push(code);
            } else {
                if self.held & bit == 0 && now.wrapping_sub(self.since[index]) >= hold_ms as u32 {
                    self.held |= bit;
                    self.push(HOLD | code);
                }
                if down & bit == 0 {
                    self.held &= !bit;
                    self.push(RELEASE | code);
                }
            }
        }
        self.stable = down;
    }

    pub fn snapshot(&mut self, reply: &mut [u8; 36]) -> usize {
        let count = self.used.min(EVENT_BYTES);
        reply[..6].copy_from_slice(&[b'R', b'F', 1, 9, 18 + count as u8, 0]);
        for (chunk, value) in
            reply[6..22]
                .chunks_exact_mut(4)
                .zip([self.tick, self.raw, self.stable, self.held])
        {
            chunk.copy_from_slice(&value.to_le_bytes());
        }
        reply[22..24].copy_from_slice(&core::mem::take(&mut self.dropped).to_le_bytes());
        for byte in &mut reply[24..24 + count] {
            *byte = self.queue[self.head / 32][self.head % 32];
            self.head = (self.head + 1) % 64;
        }
        self.used -= count;
        24 + count
    }
}
