//! Preserve note edges across slower host polls. Never overwrite an older release.
#[derive(Default, Clone, Copy)]
struct Event {
    tick: u32,
    message: [u8; 3],
    measurement: u16,
}

pub(super) struct Events {
    queue: [Event; 128],
    head: usize,
    used: usize,
    pub lost: u16,
}

impl Default for Events {
    fn default() -> Self {
        Self {
            queue: [Event::default(); 128],
            head: 0,
            used: 0,
            lost: 0,
        }
    }
}

impl Events {
    pub fn push(&mut self, tick: u32, message: [u8; 3], measurement: u16) {
        if self.used == self.queue.len() {
            self.lost = self.lost.saturating_add(1);
            return;
        }
        let index = (self.head + self.used) % self.queue.len();
        self.queue[index] = Event {
            tick,
            message,
            measurement,
        };
        self.used += 1;
    }

    pub fn drain(&mut self, now: u32, out: &mut [u8]) -> usize {
        out[..2].copy_from_slice(&self.lost.to_le_bytes());
        let count = self.used.min(4);
        for slot in out[2..].chunks_exact_mut(6).take(count) {
            let event = self.queue[self.head];
            slot[..3].copy_from_slice(&event.message);
            // Apply the curve in foreground, at most four notes per request.
            if event.message[0] == 0x90 {
                slot[2] = crate::midi::velocity(
                    (event.message[1] - 36) as usize,
                    event.measurement.into(),
                );
            }
            slot[3] = now.wrapping_sub(event.tick).min(255) as u8;
            slot[4..].copy_from_slice(&event.measurement.to_le_bytes());
            self.head = (self.head + 1) % self.queue.len();
        }
        self.used -= count;
        2 + count * 6
    }
}
