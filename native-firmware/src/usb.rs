//! Diagnostic EP0 exercise for the STM32G0B1 candidate, with external USB
//! events supplied by the lab. The default image leaves D+ off.
use crate::{
    diagnostics::diagnostic_setup,
    panel::{read, write},
};
use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

// https://pid.codes/1209/0001/ is shared, not unique. In-house tests only.
// Never use this ID on devices for manufacture, sale or redistribution.
#[cfg(private_usb_test)]
const DEVICE: [u8; 18] = [18, 1, 0, 2, 0, 0, 0, 64, 9, 0x12, 1, 0, 0, 1, 1, 2, 0, 1];
#[cfg(not(private_usb_test))]
const DEVICE: [u8; 18] = [18, 1, 0, 2, 0, 0, 0, 64, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1];
#[cfg(small_midi)]
#[rustfmt::skip]
const CONFIGURATION: [u8; 101] = [
    9,2,101,0,2,1,0,0x80,50,
    9,4,0,0,0,1,1,0,0, 9,0x24,1,0,1,9,0,1,1,
    9,4,1,0,2,1,3,0,0, 7,0x24,1,0,1,65,0,
    6,0x24,2,1,1,0, 6,0x24,2,2,2,0,
    9,0x24,3,1,3,1,2,1,0, 9,0x24,3,2,4,1,1,1,0,
    9,5,1,2,64,0,0,0,0, 5,0x25,1,1,1,
    9,5,0x81,2,64,0,0,0,0, 5,0x25,1,1,3,
];
#[cfg(not(small_midi))]
#[rustfmt::skip]
const CONFIGURATION: [u8; 124] = [
    9,2,124,0,3,1,if cfg!(private_usb_test) {3} else {0},0x80,50,
    // Interface 0, SMALL.
    9,4,0,0,2,0xff,0,0,0,
    7,5,1,2,64,0,0, 7,5,0x81,2,64,0,0,
    // Audio Control and MIDI Streaming, one virtual cable.
    9,4,1,0,0,1,1,0,0, 9,0x24,1,0,1,9,0,1,2,
    9,4,2,0,2,1,3,0,0, 7,0x24,1,0,1,65,0,
    6,0x24,2,1,1,0, 6,0x24,2,2,2,0,
    9,0x24,3,1,3,1,2,1,0, 9,0x24,3,2,4,1,1,1,0,
    9,5,2,2,64,0,0,0,0, 5,0x25,1,1,1,
    9,5,0x82,2,64,0,0,0,0, 5,0x25,1,1,3,
];
static CONFIG_TAIL: AtomicU8 = AtomicU8::new(0);
// IRQ8 owns both values. Bit 7 distinguishes pending address 0 from no change.
static PENDING_ADDRESS: AtomicU8 = AtomicU8::new(0);
static CONFIGURED: AtomicU8 = AtomicU8::new(0);

const EP0: usize = 0x4000_5c00;
const ISTR: usize = EP0 + 0x44;
const DADDR: usize = EP0 + 0x4c;
const PMA: usize = 0x4000_9800;
const TX: u32 = 0x40;
const RX: u32 = 0x80;
const RESET: u32 = 1 << 10;
const CTR: u32 = 1 << 15;
const CONTROL: u32 = 0x200;
const SETUP: u32 = 0x800;
const RX_DONE: u32 = 0x8000;
const TX_DONE: u32 = 0x80;
const TX_NAK: u32 = 0x20;
const TX_VALID: u32 = 0x30;
const TX_STALL: u32 = 0x10;
const RX_VALID: u32 = 0x3000;
const TOGGLES: u32 = 0x3030;
// Two 32-byte blocks for EP0 OUT. Packet offsets follow the descriptor table.
const RX_BUFFER: u32 = 0x8400_0000 | RX;

// The incoming USB address and endpoint state may belong to another application.
// Keep the controller in reset through clock selection and on a clock timeout.
pub fn hold_reset() {
    use crate::panel::modify;
    modify(0x4002_102c, 0, 1 << 13);
    let _ = read(0x4002_102c);
    modify(0x4002_103c, 1 << 13, 0);
}

#[cfg_attr(any(bank_display, small_midi), inline(never))]
fn clock_ready() -> bool {
    use crate::panel::modify;
    let rcc = 0x4002_1000;
    // Select HSI48 explicitly, regardless of the simulated loader's mux.
    modify(rcc, 0, 1 << 22);
    for _ in 0..8192 {
        if read(rcc) & (1 << 23) != 0 {
            modify(rcc + 0x58, 0x3000, 0);
            modify(rcc + 0x3c, 0, 1 << 13);
            if read(rcc + 0x58) & 0x3000 != 0 || read(rcc + 0x3c) & (1 << 13) == 0 {
                return false;
            }
            modify(rcc + 0x2c, 1 << 13, 0);
            return read(rcc + 0x2c) & (1 << 13) == 0;
        }
    }
    false
}

#[cfg_attr(any(bank_display, small_midi), inline(never))]
pub fn start() {
    if !clock_ready() {
        return;
    }
    start_ready();
}

// Keep the conditional timeout branch short on ARMv6-M even with the inline PHY delay.
#[cfg_attr(any(bank_display, small_midi), inline(never))]
#[cfg_attr(not(any(bank_display, small_midi)), inline(always))]
fn start_ready() {
    // STM32G0B1 hypothesis. Trim HSI48 against USB SOF, one 48,000-cycle
    // interval per frame. Synchronization requires actual host traffic.
    let crs = 0x4000_6c00;
    crate::panel::modify(0x4002_103c, 0, 1 << 16);
    let _ = read(0x4002_103c);
    write(crs, 64 << 8);
    write(crs + 4, (2 << 28) | (0x22 << 16) | 47_999);
    write(crs + 12, 15);
    write(crs, (64 << 8) | 0x60);
    // RM0444 37.5.2 and DS13560. Leave power down with USBRST held.
    // 96 NOP instructions exceed the 1 us PHY startup time even at 64 MHz.
    let cntr = EP0 + 0x40;
    write(cntr, 1);
    let _ = read(cntr);
    // SAFETY: fixed delay with no memory or stack accesses.
    unsafe {
        core::arch::asm!(
            ".rept 96",
            "nop",
            ".endr",
            options(nostack, preserves_flags)
        )
    }
    write(cntr, 0);
    write(ISTR, 0);
    write(cntr, RESET | CTR);
    write(0xe000_e100, 1 << 8);
    // Never announce a device with the lab's placeholder IDs on startup.
    if DEVICE[8] | DEVICE[9] != 0 && DEVICE[10] | DEVICE[11] != 0 {
        #[cfg(bank_display)]
        // SAFETY: the vector table, EP0 and read-only diagnostic snapshot are
        // initialized. Only USB IRQ8 is enabled. The handler never uses SPI.
        // A reset can arrive during the final LCD refresh after attachment.
        unsafe {
            core::arch::asm!("cpsie i", "isb", options(nostack));
        }
        usb_pullup(true);
    }
}

// Local PHY driver only. The host cannot select it through a control request.
// The emulator exercises this function independently of the ID policy above.
#[unsafe(no_mangle)]
pub extern "C" fn usb_pullup(enable: bool) -> bool {
    let rcc = 0x4002_1000;
    if read(rcc + 0x2c) & 0x2000 != 0 || read(rcc + 0x3c) & 0x2000 == 0 {
        return false;
    }
    if enable
        && (read(rcc) & 0xc00000 != 0xc00000
            || read(rcc + 0x58) & 0x3000 != 0
            || read(EP0 + 0x40) & 0x8403 != 0x8400
            || read(0xe000_e100) & 256 == 0)
    {
        return false;
    }
    let bit = 1 << 15;
    crate::panel::modify(EP0 + 0x58, bit, if enable { bit } else { 0 });
    (read(EP0 + 0x58) & bit != 0) == enable
}

fn arm(ep: u32, tx: u32) {
    // Status bits toggle on write-one. A zero acknowledges a completed transfer.
    write(EP0, CONTROL | ((ep ^ (RX_VALID | tx)) & TOGGLES));
}

fn transmit(data: &[u8]) -> u32 {
    for (index, chunk) in data.chunks(4).enumerate() {
        let mut bytes = [0; 4];
        bytes[..chunk.len()].copy_from_slice(chunk);
        write(PMA + TX as usize + index * 4, u32::from_le_bytes(bytes));
    }
    write(PMA, TX | ((data.len() as u32) << 16));
    TX_VALID
}

#[cfg(private_usb_test)]
fn string_descriptor(index: u8, language: u16, length: u16) -> u32 {
    let mut data = [0u8; 64];
    let text: &[u8] = match (index, language) {
        (0, 0) => return transmit(&[4, 3, 9, 4][..usize::from(length).min(4)]),
        (1, 0x0409) => b"RackForge",
        #[cfg(small_midi)]
        (2, 0x0409) => b"RackForge SMALL MIDI",
        #[cfg(not(small_midi))]
        (2, 0x0409) => b"RackForge SMALL Lab",
        (3, 0x0409) => crate::diagnostics::bank_label(),
        _ => return TX_STALL,
    };
    let n = 2 + text.len() * 2;
    data[0] = n as u8;
    data[1] = 3;
    for (i, c) in text.iter().enumerate() {
        data[2 + i * 2] = *c;
    }
    transmit(&data[..usize::from(length).min(n)])
}

fn setup(packet: [u8; 8]) -> u32 {
    let addressed = read(DADDR) & 127 != 0;
    let configured = CONFIGURED.load(Relaxed);
    match packet {
        #[cfg(private_usb_test)]
        [0x80, 6, index, 3, a, b, lo, hi] if lo | hi != 0 => string_descriptor(
            index,
            u16::from_le_bytes([a, b]),
            u16::from_le_bytes([lo, hi]),
        ),
        [0x80, 6, 0, kind @ (1 | 2), 0, 0, lo, hi] if lo | hi != 0 => {
            let descriptor: &[u8] = if kind == 1 { &DEVICE } else { &CONFIGURATION };
            let length = usize::from(u16::from_le_bytes([lo, hi]));
            let count = length.min(descriptor.len());
            CONFIG_TAIL.store(count.saturating_sub(64) as u8, Relaxed);
            transmit(&descriptor[..count.min(64)])
        }
        [0, 5, address @ 0..=127, 0, 0, 0, 0, 0] if configured == 0 => {
            PENDING_ADDRESS.store(address | 128, Relaxed);
            transmit(&[])
        }
        [0, 9, value @ 0..=1, 0, 0, 0, 0, 0] if addressed => {
            CONFIGURED.store(value, Relaxed);
            crate::bulk::configure(value == 1);
            #[cfg(not(small_midi))]
            crate::midi::configure(value == 1);
            transmit(&[])
        }
        [0x80, 8, 0, 0, 0, 0, 1, 0] if addressed => transmit(&[configured]),
        [0x80, 0, 0, 0, 0, 0, 2, 0] if addressed => transmit(&[0, 0]),
        #[cfg(small_midi)]
        [0x81, 10, 0, 0, 0..=1, 0, 1, 0] if configured == 1 => transmit(&[0]),
        #[cfg(small_midi)]
        [1, 11, 0, 0, interface @ 0..=1, 0, 0, 0] if configured == 1 => {
            if interface == 1 {
                crate::bulk::configure(true);
            }
            transmit(&[])
        }
        #[cfg(not(small_midi))]
        [0x81, 10, 0, 0, 0..=2, 0, 1, 0] if configured == 1 => transmit(&[0]),
        #[cfg(not(small_midi))]
        [1, 11, 0, 0, interface @ 0..=2, 0, 0, 0] if configured == 1 => {
            match interface {
                0 => crate::bulk::configure(true),
                2 => crate::midi::configure(true),
                _ => {}
            }
            transmit(&[])
        }
        [a, b, c, d, e, f, g, h] if configured == 1 => {
            let data = diagnostic_setup(
                u32::from_le_bytes([a, b, c, d]),
                u32::from_le_bytes([e, f, g, h]),
            );
            if data.is_null() {
                TX_STALL
            } else {
                // SAFETY: both diagnostic buffers are immutable after startup.
                transmit(unsafe { core::slice::from_raw_parts(data, 16) })
            }
        }
        _ => TX_STALL,
    }
}

fn answer(ep: u32) {
    CONFIG_TAIL.store(0, Relaxed);
    PENDING_ADDRESS.store(0, Relaxed);
    let descriptor = read(PMA + 4);
    let mut tx = TX_STALL;
    write(PMA, TX);
    if descriptor & 0x03ff_ffff == (8 << 16) | RX {
        let start = PMA + RX as usize;
        let mut packet = [0; 8];
        packet[..4].copy_from_slice(&read(start).to_le_bytes());
        packet[4..].copy_from_slice(&read(start + 4).to_le_bytes());
        tx = setup(packet);
    }
    write(PMA + 4, RX_BUFFER);
    arm(ep, tx);
}

// Called through slot 16 + 8 by the emulated controller. Keep the handler
// bounded. Screen work and partial-message cleanup belong to the foreground.
pub extern "C" fn irq() {
    crate::signal();
    let flags = read(ISTR);
    if flags & RESET != 0 {
        PENDING_ADDRESS.store(0, Relaxed);
        CONFIGURED.store(0, Relaxed);
        CONFIG_TAIL.store(0, Relaxed);
        crate::bulk::configure(false);
        #[cfg(not(small_midi))]
        crate::midi::configure(false);
        write(ISTR, 0xffff ^ RESET);
        write(PMA, TX);
        write(PMA + 4, RX_BUFFER);
        arm(read(EP0), TX_NAK);
        write(DADDR, 0x80);
        return;
    }
    if flags & CTR == 0 {
        return;
    }
    #[cfg(not(small_midi))]
    if flags & 15 == 2 {
        crate::midi::complete();
        return;
    }
    if flags & 15 == 1 {
        crate::bulk::complete();
        return;
    }
    if flags & 15 != 0 {
        return;
    }
    let ep = read(EP0);
    if ep & RX_DONE != 0 && ep & SETUP != 0 {
        answer(ep);
    } else if ep & (TX_DONE | RX_DONE) != 0 {
        let tail = CONFIG_TAIL.load(Relaxed) as usize;
        CONFIG_TAIL.store(0, Relaxed);
        if tail > 0 && ep & TX_DONE != 0 && ep & RX_DONE == 0 {
            arm(ep, transmit(&CONFIGURATION[64..64 + tail]));
            return;
        }
        // SET_ADDRESS takes effect only after the status packet is ACKed.
        let address = PENDING_ADDRESS.load(Relaxed);
        if ep & TX_DONE != 0 && address != 0 {
            write(DADDR, address.into());
            PENDING_ADDRESS.store(0, Relaxed);
        }
        write(PMA + 4, RX_BUFFER);
        arm(ep, TX_NAK);
    }
}
