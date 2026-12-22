//! Per-pad hysteresis and a four-sample peak window. Pressure stays out of the edge FIFO.
use super::events::Events;
use crate::performance_protocol::{PAD_NOTES, Thresholds};

#[derive(Default, Clone, Copy)]
enum Phase {
    #[default]
    Suppressed,
    Ready,
    Attack {
        peak: u16,
        count: u8,
    },
    Sounding,
    Releasing,
}

#[derive(Default)]
pub(super) struct Pads {
    phase: [Phase; 8],
    raw: [u16; 8],
    pressure: [u8; 8],
    down: u8,
}

fn scale(sample: u16) -> u8 {
    (sample >> 5) as u8
}

impl Pads {
    pub fn scan(
        &mut self,
        channels: [u16; 8],
        thresholds: Thresholds,
        now: u32,
        events: &mut Events,
    ) {
        use Phase::*;
        for (index, channel) in [0, 1, 2, 3, 7, 6, 5, 4].into_iter().enumerate() {
            let value = channels[channel];
            self.raw[index] = value;
            let note = PAD_NOTES[index];
            let released = value <= thresholds.release;
            self.phase[index] = match self.phase[index] {
                Suppressed if released => Ready,
                Ready if value >= thresholds.attack => Attack {
                    peak: value,
                    count: 1,
                },
                Attack { peak, count } => {
                    let peak = peak.max(value);
                    if count == 3 || released {
                        self.down |= 1 << index;
                        events.push(now, [0x99, note, scale(peak).max(1)], peak);
                        if released { Releasing } else { Sounding }
                    } else {
                        Attack {
                            peak,
                            count: count + 1,
                        }
                    }
                }
                Sounding if released => Releasing,
                Releasing if released => {
                    self.down &= !(1 << index);
                    events.push(now, [0x89, note, 0], 0);
                    Ready
                }
                Releasing => Sounding,
                previous => previous,
            };
            self.pressure[index] = if self.down & (1 << index) == 0 {
                0
            } else {
                scale(value)
            };
        }
    }

    pub fn silence(&mut self, now: u32, events: &mut Events) {
        for (index, note) in PAD_NOTES.into_iter().enumerate() {
            if self.down & (1 << index) != 0 {
                events.push(now, [0x89, note, 0], 0);
            }
        }
        *self = Self::default();
    }

    pub fn snapshot(&self, out: &mut [u8]) {
        for (slot, value) in out[..16].chunks_exact_mut(2).zip(self.raw) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
        out[16..24].copy_from_slice(&self.pressure);
        out[24] = self.down;
    }
}
