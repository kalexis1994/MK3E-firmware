//! Copy complete continuation packets before releasing PMA to the USB controller.
//! Short, final and malformed packets stay in PMA under NAK, exactly as in 0.0.15.
use super::*;

pub(super) const DEPTH: usize = (crate::small_wire::MAX_SYSEX - 1) / 48;
struct Burst {
    packets: [[u32; 16]; DEPTH],
    head: usize,
    count: usize,
    processing_copy: bool,
}

static mut QUEUE: Burst = Burst {
    packets: [[0; 16]; DEPTH],
    head: 0,
    count: 0,
    processing_copy: false,
};

fn access<T>(operation: impl FnOnce(&mut Burst) -> T) -> T {
    // SAFETY: all calls are from the USB IRQ or bulk's masked foreground
    // sections. No borrow escapes and no operation calls back into the queue.
    unsafe { operation(&mut *(&raw mut QUEUE)) }
}

pub(super) fn reset() {
    access(|queue| {
        queue.count = 0;
        queue.processing_copy = false;
    });
}

pub(super) fn accept_continuation() -> bool {
    let length = (read(PMA + 12) >> 16) & 1023;
    let first = read(PMA + RX);
    let accepted = length == 64
        && access(|queue| {
            if queue.count == DEPTH {
                return false;
            }
            let mut tail = queue.head + queue.count;
            if tail >= DEPTH {
                tail -= DEPTH;
            }
            let packet = &mut queue.packets[tail];
            packet[0] = first;
            let mut mismatch = first ^ 4;
            for (index, word) in packet.iter_mut().enumerate().skip(1) {
                *word = read(PMA + RX + index * 4);
                mismatch |= *word ^ 4;
            }
            // Only CIN 4 on cable zero can be consumed without an IN reply.
            if mismatch & 255 != 0 {
                return false;
            }
            queue.count += 1;
            true
        });
    crate::frame_timing::receive(first, accepted);
    accepted
}

pub(super) fn pending() -> bool {
    access(|queue| queue.count != 0)
}

pub(super) fn next() -> Option<[u8; 64]> {
    access(|queue| {
        if queue.count == 0 {
            return None;
        }
        let words = queue.packets[queue.head];
        queue.head = if queue.head + 1 == DEPTH {
            0
        } else {
            queue.head + 1
        };
        queue.count -= 1;
        queue.processing_copy = true;
        // SAFETY: the target is little endian. Both arrays are 64 bytes
        // without padding and every byte pattern is valid.
        Some(unsafe { core::mem::transmute::<[u32; 16], [u8; 64]>(words) })
    })
}

pub(super) fn already_armed(reply: &[u8]) -> bool {
    access(|queue| {
        if !core::mem::take(&mut queue.processing_copy) {
            return false;
        }
        if reply.is_empty() {
            return true;
        }
        // An overlong SysEx failed validation. Discard the remaining
        // continuations and close the OUT window before the error reply.
        queue.count = 0;
        RECEIVED.store(false, Relaxed);
        status(NAK, false);
        false
    })
}
