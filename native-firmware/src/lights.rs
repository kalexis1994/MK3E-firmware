//! Logical LED output for the emulator. Six weighted planes per channel.
//! Bits 0..3 are the four soft keys and bits 4..11 the eight pads.
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};

#[unsafe(no_mangle)]
static mut LED_PLANES: [u16; 18] = [0; 18];
static PADS: [AtomicU8; 8] = [const { AtomicU8::new(0) }; 8];
static DIRTY: AtomicBool = AtomicBool::new(false);

pub fn clear_pads() {
    for pad in &PADS {
        pad.store(0, Relaxed);
    }
    DIRTY.store(true, Relaxed);
}

// Host feedback on channel 10. Note order follows the stock pad matrix.
pub fn feedback([cin, status, note, velocity]: [u8; 4]) {
    if velocity > 127 || !(36..=43).contains(&note) {
        return;
    }
    let level = match (cin, status) {
        (9, 0x99) => ((velocity as u16 * 63 + 63) / 127) as u8,
        (8, 0x89) => 0,
        _ => return,
    };
    PADS[((note - 36) ^ 4) as usize].store(level, Relaxed);
    DIRTY.store(true, Relaxed);
}

fn update<const N: usize>(first: usize, colors: [[u8; 3]; N]) {
    // SAFETY: only thread mode owns the planes. The lab samples after service.
    let mut planes = unsafe { core::ptr::read_volatile(&raw const LED_PLANES) };
    let previous = planes;
    let mask = ((1u16 << N) - 1) << first;
    for (idx, plane) in planes.iter_mut().enumerate() {
        *plane &= !mask;
        for (lamp, rgb) in colors.iter().enumerate() {
            if rgb[idx % 3] & (1 << (idx / 3)) != 0 {
                *plane |= 1 << (first + lamp);
            }
        }
    }
    if planes != previous {
        unsafe { core::ptr::write_volatile(&raw mut LED_PLANES, planes) };
        crate::led_bus::PENDING.store(true, Relaxed);
    }
}

pub fn soft(colors: [[u8; 3]; 4]) {
    update(0, colors);
}

pub fn service() {
    if DIRTY.load(Relaxed) {
        DIRTY.store(false, Relaxed);
        update::<8>(
            4,
            core::array::from_fn(|i| {
                let level = PADS[i].load(Relaxed);
                [0, level, level]
            }),
        );
    }
    // SAFETY: this is the sole foreground owner of the logical frame.
    crate::led_bus::service(unsafe { &*(&raw const LED_PLANES) });
}
