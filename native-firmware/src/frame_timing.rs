//! Cumulative frame intervals in SysTick units. Reading telemetry never
//! changes the counters or adds an exchange to a measured frame.
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

static FIRST_OUT: AtomicU32 = AtomicU32::new(0);
static LAST_OUT: AtomicU32 = AtomicU32::new(0);
static FRAMES: AtomicU32 = AtomicU32::new(0);
static RECEIVE: AtomicU32 = AtomicU32::new(0);
static PREPARE: AtomicU32 = AtomicU32::new(0);
static DISPLAY: AtomicU32 = AtomicU32::new(0);

fn now() -> u32 {
    crate::TICKS.load(Relaxed)
}

pub fn receive(first: u32, continuation: bool) {
    if first.to_le_bytes() == [4, 0xf0, 0x7d, b'R'] {
        FIRST_OUT.store(now(), Relaxed);
    }
    if !continuation {
        LAST_OUT.store(now(), Relaxed);
    }
}

pub fn paint<T, E>(operation: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    let first = FIRST_OUT.load(Relaxed);
    let last = LAST_OUT.load(Relaxed);
    let start = now();
    let result = operation()?;
    let end = now();
    // Foreground is the sole writer. Thumbv6-M needs no atomic RMW.
    for (counter, delta) in [
        (&RECEIVE, last.wrapping_sub(first)),
        (&PREPARE, start.wrapping_sub(last)),
        (&DISPLAY, end.wrapping_sub(start)),
        (&FRAMES, 1),
    ] {
        counter.store(counter.load(Relaxed).wrapping_add(delta), Relaxed);
    }
    Ok(result)
}

pub fn report(reply: &mut [u8; 36]) -> usize {
    reply[..6].copy_from_slice(b"RF\x01\x1e\x10\0");
    for (field, value) in reply[6..22]
        .chunks_exact_mut(4)
        .zip([&FRAMES, &RECEIVE, &PREPARE, &DISPLAY])
    {
        field.copy_from_slice(&value.load(Relaxed).to_le_bytes());
    }
    22
}

#[cfg(display_dma)]
pub use details::*;

#[cfg(display_dma)]
mod details {
    use super::*;
    static DECODE: AtomicU32 = AtomicU32::new(0);
    static SPANS: AtomicU32 = AtomicU32::new(0);
    static BYTES: AtomicU32 = AtomicU32::new(0);
    static FALLBACKS: AtomicU32 = AtomicU32::new(0);
    static ERRORS: AtomicU32 = AtomicU32::new(0);

    fn add(counter: &AtomicU32, n: u32) {
        counter.store(counter.load(Relaxed).wrapping_add(n), Relaxed);
    }

    pub fn decode_packet(wire: &[u8], output: &mut [u8]) -> Option<usize> {
        let start = now();
        let len = crate::packed_frame::decode_packet(wire, output)?;
        if matches!(output[3], 3 | crate::refresh_protocol::PATCH) {
            add(&DECODE, now().wrapping_sub(start));
        }
        Some(len)
    }

    pub fn dma_span(n: u32) {
        add(&SPANS, 1);
        add(&BYTES, n);
    }
    pub fn fallback() {
        add(&FALLBACKS, 1);
    }
    pub fn dma_error() {
        add(&ERRORS, 1);
    }

    pub fn dma_report(reply: &mut [u8; 36]) -> usize {
        reply[..6].copy_from_slice(b"RF\x01\x20\x14\0");
        for (field, counter) in reply[6..26]
            .chunks_exact_mut(4)
            .zip([&DECODE, &SPANS, &BYTES, &FALLBACKS, &ERRORS])
        {
            field.copy_from_slice(&counter.load(Relaxed).to_le_bytes());
        }
        26
    }
}
