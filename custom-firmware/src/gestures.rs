use crate::keys::*;

/// Taps are emitted on release. A held key emits once at the threshold.
#[derive(Default)]
pub struct Gestures {
    down: u32,
    since: [u32; 4],
    held: u32,
    queue: [u8; 32],
    used: usize,
    overflow: bool,
}

impl Gestures {
    /// A key held across acquisition must be released before it can trigger.
    pub fn suppress_held(&mut self, buttons: u32) {
        self.down = buttons;
        self.held = buttons;
    }

    fn push(&mut self, event: u8) {
        if self.used == self.queue.len() {
            self.overflow = true;
            return;
        }
        self.queue[self.used] = event;
        self.used += 1;
    }

    pub fn scan(&mut self, buttons: u32, detents: i32, now: u32) {
        self.scan_with_hold(buttons, detents, now, 650)
    }

    pub fn scan_with_hold(&mut self, buttons: u32, detents: i32, now: u32, hold_ms: u32) {
        let pressed = buttons & !self.down;
        for (i, key) in [BACK, PREVIOUS, NEXT, ACCEPT].into_iter().enumerate() {
            if pressed & key != 0 {
                self.since[i] = now;
            }
            if self.down & key != 0 && self.held & key == 0 {
                if now.wrapping_sub(self.since[i]) >= hold_ms {
                    self.push(5 + i as u8);
                    self.held |= key;
                } else if buttons & key == 0 {
                    self.push(1 + i as u8);
                }
            }
        }
        self.held &= buttons;
        self.down = buttons;
        if pressed & PUSH != 0 {
            self.push(9);
        }
        for _ in 0..detents.unsigned_abs().min(33) {
            self.push(if detents < 0 { 10 } else { 11 });
        }
    }

    pub fn drain(&mut self, output: &mut [u8]) -> Option<usize> {
        if self.overflow {
            return None;
        }
        output[..self.used].copy_from_slice(&self.queue[..self.used]);
        let count = self.used;
        self.used = 0;
        Some(count)
    }

    #[cfg(small_panel)]
    pub fn drain_batch(&mut self, output: &mut [u8]) -> Option<usize> {
        if self.overflow {
            return None;
        }
        let count = self.used.min(output.len());
        output[..count].copy_from_slice(&self.queue[..count]);
        if count < self.used {
            self.queue.copy_within(count..self.used, 0);
        }
        self.used -= count;
        Some(count)
    }
}
