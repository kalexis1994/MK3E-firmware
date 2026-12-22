//! SysTick captures raw pins. The foreground decodes chords with the original tick.
use super::{ACTIVE, pad_adc, settling::sample_rows};
use crate::{bulk::critical, settling_protocol::DEFAULT_US};

const DEPTH: usize = 16;

#[derive(Clone, Copy)]
struct Frame {
    tick: u32,
    rows: [u16; 16],
    cycles: u16,
    pads: Option<[u16; 8]>,
    #[cfg(aux_controls)]
    controls: super::controls::Sample,
}

struct Capture {
    frames: [Option<Frame>; DEPTH],
    head: usize,
    count: usize,
    missed: u16,
    timeouts: u16,
    delay_us: u8,
    sample_pads: bool,
}

static mut CAPTURE: Option<Capture> = None;

fn access<T>(operation: impl FnOnce(&mut Option<Capture>) -> T) -> T {
    // SAFETY: foreground only, excludes the sole producer for the duration of the borrow.
    critical(|| unsafe { operation(&mut *(&raw mut CAPTURE)) })
}

pub(super) fn start(sample_pads: bool) {
    access(|slot| {
        #[cfg(aux_controls)]
        super::controls::configure();
        *slot = Some(Capture {
            frames: [None; DEPTH],
            head: 0,
            count: 0,
            missed: 0,
            timeouts: 0,
            delay_us: DEFAULT_US,
            sample_pads,
        })
    });
}

pub(super) fn stop() {
    access(|slot| *slot = None);
}

pub(super) fn try_delay(delay_us: u8) -> bool {
    access(|slot| {
        let Some(buffer) = slot else { return false };
        if buffer.count != 0 {
            return false;
        }
        buffer.delay_us = delay_us;
        true
    })
}

pub fn scan(tick: u32) {
    // SAFETY: called only from SysTick. All other accesses mask interrupts.
    let Some(buffer) = (unsafe { &mut *(&raw mut CAPTURE) }) else {
        return;
    };
    if buffer.count == DEPTH {
        buffer.missed = buffer.missed.saturating_add(1);
        return;
    }
    #[cfg(aux_controls)]
    pad_adc::select_faders(buffer.sample_pads);
    let Some((rows, cycles)) = sample_rows(buffer.delay_us) else {
        #[cfg(aux_controls)]
        pad_adc::select_faders(false);
        buffer.timeouts = buffer.timeouts.saturating_add(1);
        return;
    };
    #[cfg(aux_controls)]
    let (controls, pads) = super::controls::sample(buffer.sample_pads);
    #[cfg(not(aux_controls))]
    let pads = if buffer.sample_pads {
        pad_adc::sample()
    } else {
        None
    };
    buffer.sample_pads = pads.is_some();
    let index = (buffer.head + buffer.count) % DEPTH;
    buffer.frames[index] = Some(Frame {
        tick,
        rows,
        cycles,
        pads,
        #[cfg(aux_controls)]
        controls,
    });
    buffer.count += 1;
}

impl Capture {
    fn take(&mut self) -> (Option<Frame>, u16, u16) {
        let frame = self.frames[self.head].take();
        if frame.is_some() {
            self.head = (self.head + 1) % DEPTH;
            self.count -= 1;
        }
        (frame, core::mem::take(&mut self.missed), self.timeouts)
    }
}

pub fn service() {
    // SAFETY: this profile uses ACTIVE only from non-reentrant foreground code.
    let Some(scanner) = (unsafe { &mut *(&raw mut ACTIVE) }) else {
        return;
    };
    for _ in 0..DEPTH {
        let Some((frame, missed, timeouts)) = access(|slot| slot.as_mut().map(Capture::take))
        else {
            return;
        };
        scanner.events.lost = scanner.events.lost.saturating_add(missed);
        scanner.timing.timeouts = timeouts;
        let Some(frame) = frame else { break };
        scanner.tick = frame.tick;
        #[cfg(aux_controls)]
        scanner.controls.observe(frame.controls);
        scanner
            .keys
            .scan(frame.rows, frame.tick, &mut scanner.events);
        scanner.timing.observe(&scanner.keys, frame.cycles);
        if let Some(samples) = frame.pads {
            scanner
                .pads
                .scan(samples, scanner.thresholds, frame.tick, &mut scanner.events);
        } else if scanner.adc_fault == 0 {
            scanner.adc_fault = 2;
            scanner.pads.silence(frame.tick, &mut scanner.events);
        }
    }
}
