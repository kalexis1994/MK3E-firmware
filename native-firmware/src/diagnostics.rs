//! EP0 callback contract only. No physical USB endpoint or arbitrary memory access.
use crate::panel::{Fault, Panel};

#[unsafe(no_mangle)]
static mut DIAGNOSTIC_REPLY: [u8; 16] = [0; 16];
#[unsafe(no_mangle)]
static mut CONFIG_REPLY: [u32; 4] = [0; 4];
#[unsafe(no_mangle)]
static mut BANK_REPLY: [u8; 16] = [0; 16];

// Candidate G0B1 fields only. Never expose the complete option or package word.
fn bank_snapshot() -> [u8; 16] {
    use crate::panel::read;
    let kib = read(0x1fff_75e0) as u16;
    let sales = ((read(0x1fff_7500) >> 24) & 3) as u8;
    let options = read(0x4002_2020);
    let dual = ((options >> 21) & 1) as u8;
    let unswapped = ((options >> 20) & 1) as u8;
    let banks = match (kib, sales) {
        (256, 1) => 1 + dual,
        (512, 2) => 2,
        _ => 0,
    };
    let mut data = [0; 16];
    data[..4].copy_from_slice(b"RF\x01B");
    data[4..6].copy_from_slice(&kib.to_le_bytes());
    data[6..10].copy_from_slice(&[sales, dual, unswapped, banks]);
    data
}

pub fn finish(panel: &Panel, result: Result<(), Fault>) {
    let mut report = [0; 16];
    report[..4].copy_from_slice(b"RF\x01\x00");
    report[3] = result.err().map_or(0, |f| f as u8);
    report[4] = panel.transactions;
    report[5] = 1; // SPI1
    report[6..8].copy_from_slice(&panel.bytes.to_le_bytes());
    report[8..12].copy_from_slice(&panel.polls.to_le_bytes());
    report[12..].copy_from_slice(&panel.last_status.to_le_bytes());
    // Only capture known configuration registers. No reads from data FIFOs,
    // settings, flash contents or caller-supplied addresses.
    let config = if result.is_ok() {
        crate::panel::configuration()
    } else {
        [0; 4]
    };
    // SAFETY: single initialization before the first control request.
    unsafe {
        core::ptr::write_volatile(&raw mut DIAGNOSTIC_REPLY, report);
        core::ptr::write_volatile(&raw mut CONFIG_REPLY, config);
        core::ptr::write_volatile(&raw mut BANK_REPLY, bank_snapshot());
    }
}

fn frozen_banks() -> [u8; 16] {
    // SAFETY: initialized before the foreground starts, then immutable.
    unsafe { core::ptr::read_volatile(&raw const BANK_REPLY) }
}

// Short, fixed USB configuration names. No device serial or raw option bytes.
#[cfg(private_usb_test)]
pub fn bank_label() -> &'static [u8] {
    let d = frozen_banks();
    match (u16::from_le_bytes([d[4], d[5]]), d[9], d[8]) {
        (256, 1, _) => b"SMALL 256 KiB single",
        (256, 2, 1) => b"SMALL 256 KiB dual 1-2",
        (256, 2, 0) => b"SMALL 256 KiB dual 2-1",
        (512, 2, 1) => b"SMALL 512 KiB dual 1-2",
        (512, 2, 0) => b"SMALL 512 KiB dual 2-1",
        _ => b"SMALL geometry unknown",
    }
}

// Read the same startup snapshot as EP0, even if there is no USB clock.
#[cfg_attr(bank_display, inline(never))]
pub fn bank_page() -> crate::lcd::Lcd {
    let data = frozen_banks();
    let mut lcd = crate::lcd::Lcd::new();
    lcd.invert(0, 0, 128, 12);
    lcd.text(5, 2, b"RF / FLASH", 1);
    lcd.text(105, 2, b"LAB", 1);
    let kib = u16::from_le_bytes([data[4], data[5]]);
    if data[9] == 0 {
        lcd.text(5, 18, b"UNKNOWN", 2);
        lcd.text(5, 38, b"NO BANK MAP", 1);
    } else {
        lcd.text(5, 17, if kib == 256 { b"256" } else { b"512" }, 2);
        lcd.text(44, 24, b"KIB", 1);
        lcd.invert(69, 16, 1, 17);
        lcd.text(78, 17, if data[9] == 1 { b"1" } else { b"2" }, 2);
        lcd.text(94, 24, if data[9] == 1 { b"BANK" } else { b"BANKS" }, 1);
        let order: &[u8] = match (data[9], data[8]) {
            (1, _) => b"MAP  SINGLE BANK",
            (2, 1) => b"MAP  BANK 1 > 2",
            _ => b"MAP  BANK 2 > 1",
        };
        lcd.text(5, 38, order, 1);
    }
    lcd.invert(5, 50, 118, 1);
    let state: &[u8] = if crate::panel::read(0x4002_102c) & 0x2000 != 0 {
        b"USB CLOCK TIMEOUT"
    } else if crate::panel::read(0x4000_5c58) & 0x8000 != 0 {
        b"USB TEST  1209/0001"
    } else {
        b"USB DETACHED"
    };
    lcd.text(5, 55, state, 1);
    lcd
}

// Three read-only device requests with exact lengths and zero value/index.
// A future USB stack can transmit this fixed response or stall on null.
#[unsafe(no_mangle)]
pub extern "C" fn diagnostic_setup(header: u32, parameters: u32) -> *const u8 {
    match (header, parameters) {
        (0x51c0, 0x0010_0000) => (&raw const DIAGNOSTIC_REPLY).cast(),
        (0x52c0, 0x0010_0000) => (&raw const CONFIG_REPLY).cast(),
        (0x53c0, 0x0010_0000) => (&raw const BANK_REPLY).cast(),
        _ => core::ptr::null(),
    }
}
