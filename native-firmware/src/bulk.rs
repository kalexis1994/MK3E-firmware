//! One SMALL transaction at a time. EP1 shares a number for both directions.
use crate::panel::{read, write};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

const EP: usize = 0x4000_5c04;
const PMA: usize = 0x4000_9800;
const TX: usize = 0xc0;
const RX: usize = 0x100;
const RX_READY: u32 = 0x3020;
const TX_READY: u32 = 0x2030;
const NAK: u32 = 0x2020;
const RESET_RX: u32 = 0x8400_0000 | RX as u32;

static RESET: AtomicBool = AtomicBool::new(false);
static ENABLED: AtomicBool = AtomicBool::new(false);
static RECEIVED: AtomicBool = AtomicBool::new(false);

fn status(target: u32, clear_toggle: bool) {
    let mask = if clear_toggle { 0x7070 } else { 0x3030 };
    write(EP, 1 | ((read(EP) ^ target) & mask));
}

pub fn configure(enabled: bool) {
    #[cfg(streaming_midi)]
    burst::reset();
    ENABLED.store(enabled, Relaxed);
    RESET.store(true, Relaxed);
    RECEIVED.store(false, Relaxed);
    write(PMA + 8, TX as u32);
    write(PMA + 12, RESET_RX);
    status(if enabled { NAK } else { 0 }, true);
}

pub fn complete() {
    let ep = read(EP);
    if !ENABLED.load(Relaxed) {
        status(0, true);
    } else if ep & 0x8000 != 0 {
        #[cfg(streaming_midi)]
        if burst::accept_continuation() {
            write(PMA + 12, RESET_RX);
            status(RX_READY, false);
            return;
        }
        status(NAK, false);
        RECEIVED.store(true, Relaxed);
    } else if ep & 0x80 != 0 {
        write(PMA + 8, TX as u32);
        status(RX_READY, false);
    }
}

pub enum Work {
    Idle,
    Reset,
    Packet([u8; 64], usize),
}

// Only called from privileged foreground with interrupts enabled. Keep the
// masked section bounded to a PMA copy. LCD updates run with IRQs enabled.
pub(crate) fn critical<T>(f: impl FnOnce() -> T) -> T {
    // SAFETY: service runs in thread mode and never nests critical sections.
    unsafe { core::arch::asm!("cpsid i", options(nostack)) }
    let result = f();
    // SAFETY: restore the entry interrupt state.
    unsafe { core::arch::asm!("cpsie i", options(nostack)) }
    result
}

pub fn take() -> Work {
    critical(|| {
        if RESET.load(Relaxed) {
            RESET.store(false, Relaxed);
            if ENABLED.load(Relaxed) {
                status(RX_READY, false);
            }
            return Work::Reset;
        }
        #[cfg(streaming_midi)]
        if let Some(packet) = burst::next() {
            return Work::Packet(packet, 64);
        }
        if !RECEIVED.load(Relaxed) {
            return Work::Idle;
        }
        RECEIVED.store(false, Relaxed);
        let count = ((read(PMA + 12) >> 16) & 1023) as usize;
        let mut data = [0; 64];
        for (index, chunk) in data
            .chunks_exact_mut(4)
            .take(count.min(64).div_ceil(4))
            .enumerate()
        {
            chunk.copy_from_slice(&read(PMA + RX + index * 4).to_le_bytes());
        }
        Work::Packet(data, count)
    })
}

// Only retract an unconsumed IN. Never disturb a pending OUT or a reset.
pub fn expire_reply() {
    critical(|| {
        if ENABLED.load(Relaxed) && !RESET.load(Relaxed) && read(EP) & 0x30 == 0x30 {
            status(RX_READY, false);
            write(PMA + 8, TX as u32);
        }
    });
}

pub fn finish(reply: &[u8]) {
    critical(|| {
        // A reset during rendering invalidates the old host's reply.
        if RESET.load(Relaxed) || !ENABLED.load(Relaxed) {
            return;
        }
        #[cfg(streaming_midi)]
        if burst::already_armed(reply) {
            return;
        }
        write(PMA + 12, RESET_RX);
        for (i, chunk) in reply.chunks(4).enumerate() {
            let mut word = [0; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            write(PMA + TX + i * 4, u32::from_le_bytes(word));
        }
        write(PMA + 8, TX as u32 | ((reply.len() as u32) << 16));
        status(if reply.is_empty() { RX_READY } else { TX_READY }, false);
    })
}

#[cfg(streaming_midi)]
mod burst;

#[cfg(streaming_midi)]
pub fn drain_burst() {
    // One wake can represent an entire frame. Bound work per wake even
    // under continuous traffic and yield to scan processing between groups.
    for index in 0..burst::DEPTH {
        if !critical(|| RECEIVED.load(Relaxed) || burst::pending()) {
            break;
        }
        if index % 4 == 3 {
            crate::performance::service();
        }
        crate::small_display::service(crate::TICKS.load(Relaxed));
    }
}
