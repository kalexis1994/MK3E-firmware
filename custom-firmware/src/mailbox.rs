//! One bounded request and response per supervisor call. No host pointers.
use crate::board_layout::*;
use core::ptr::{read_volatile, write_volatile};

pub fn wait(mode: u32) -> u32 {
    // SAFETY: all register addresses are aligned within the board's single page.
    unsafe {
        write_volatile(MODE as *mut u32, mode);
        core::arch::asm!("svc #0");
        write_volatile(TX_SIZE as *mut u32, 0);
        read_volatile(WAKE as *const u32)
    }
}

pub fn panel() -> (u32, i32, u32) {
    // SAFETY: these three input words are latched while the guest runs.
    unsafe {
        (
            read_volatile(PRESSED_BUTTONS as *const u32),
            read_volatile(ENCODER_DELTA as *const i32),
            read_volatile(TIME_MS as *const u32),
        )
    }
}

pub fn receive(buffer: &mut [u8; MAX_PACKET]) -> &[u8] {
    // SAFETY: the receive window holds MAX_PACKET bytes and cannot change before SVC.
    unsafe {
        let size = read_volatile(RX_SIZE as *const u32) as usize;
        if size > buffer.len() {
            return &[];
        }
        for (index, byte) in buffer[..size].iter_mut().enumerate() {
            *byte = read_volatile((RX as *const u8).add(index));
        }
        &buffer[..size]
    }
}

pub fn send(kind: u8, payload: &[u8]) {
    let size = payload.len() + 6;
    if size > MAX_REPLY {
        return;
    }
    let header = [b'R', b'F', 1, kind, payload.len() as u8, 0];
    // SAFETY: the TX range is disjoint from the LCD and RX windows.
    unsafe {
        for (index, byte) in header.iter().chain(payload).enumerate() {
            write_volatile((TX as *mut u8).add(index), *byte);
        }
        write_volatile(TX_SIZE as *mut u32, size as u32);
    }
}
