//! Native row selection and active-low sampling, based on build 746 descriptors.
use crate::{
    keys::*,
    panel::{modify, read, write},
};
const A: usize = 0x5000_0000;
const B: usize = 0x5000_0400;
const C: usize = 0x5000_0800;
const BUTTON_ROW: u32 = 1 << 14;
const DIAL_ROW: u32 = 1 << 11;

pub fn configure() {
    #[cfg(not(small_panel))]
    configure_keybed();
    #[cfg(small_panel)]
    {
        modify(0x4002_1034, 0, 7);
        let _ = read(0x4002_1034);
    }
    configure_panel();
}

pub(crate) fn configure_keybed() {
    modify(0x4002_1034, 0, 15);
    let _ = read(0x4002_1034);
    // The 61-key scanner uses PC0..3 and PC5 as address outputs.
    // PD0..6 and PD8 are pulled up. PD9 belongs to other controls.
    modify(C, 0xcff, 0x455);
    modify(C + 4, 0x2f, 0);
    modify(0x5000_0c00, 0x33fff, 0);
    modify(0x5000_0c0c, 0x33fff, 0x11555);
}

fn configure_panel() {
    for (port, mask) in [(A, 0xc03c_0000), (B, 0x000f_0000), (C, 0x003c_0000)] {
        modify(port, mask, 0);
        modify(port + 12, mask, mask & 0x5555_5555);
    }
    for (port, bit, shift) in [(B, BUTTON_ROW, 28), (C, DIAL_ROW, 22)] {
        write(port + 0x18, bit);
        modify(port + 4, bit, 0);
        modify(port, 3 << shift, 1 << shift);
    }
}

fn select(port: usize, row: u32) {
    write(port + 0x28, row);
    for _ in 0..16 {
        // SAFETY: fixed settling delay without register or memory effects.
        unsafe { core::arch::asm!("nop", options(nostack, nomem, preserves_flags)) }
    }
}

pub fn contacts() -> [u16; 16] {
    // One BSRR write drives all five lines. PC5 alternates between contacts.
    let mut samples = [0u16; 16];
    for (row, level) in [2u32, 10, 6, 0, 8, 4, 12, 14].into_iter().enumerate() {
        for contact in 0..2 {
            let high = level | (contact as u32) << 5;
            write(C + 0x18, high | ((high ^ 0x2f) << 16));
            // SAFETY: fixed settling interval without a loop or memory access.
            unsafe {
                core::arch::asm!(
                    ".rept 16",
                    "nop",
                    ".endr",
                    options(nostack, preserves_flags)
                )
            }
            samples[row * 2 + contact] = !read(0x5000_0c10) as u16;
        }
    }
    samples
}

fn sample() -> (u32, u32) {
    select(B, BUTTON_ROW);
    let a = !read(A + 16);
    let b = !read(B + 16);
    write(B + 0x18, BUTTON_ROW);
    let keys = [
        (a, 9, BACK),
        (a, 10, PREVIOUS),
        (a, 15, NEXT),
        (b, 8, ACCEPT),
        (b, 9, PUSH),
    ];
    let mut down = 0;
    for (pins, index, button) in keys {
        if pins & (1 << index) != 0 {
            down |= button;
        }
    }
    select(C, DIAL_ROW);
    let phase = (read(C + 16) >> 9) & 3;
    write(C + 0x18, DIAL_ROW);
    (down, phase)
}

#[derive(Default)]
pub struct Inputs {
    previous: [u32; 2],
    stable: u32,
    phase: Option<u32>,
    motion: i8,
}

impl Inputs {
    pub fn scan(&mut self) -> (u32, i32) {
        self.scan_steps(2)
    }

    pub fn scan_steps(&mut self, transitions: i8) -> (u32, i32) {
        let (raw, phase) = sample();
        let changed = (raw ^ self.previous[0]) | (raw ^ self.previous[1]);
        self.stable = (self.stable & changed) | (raw & !changed);
        self.previous = [raw, self.previous[0]];
        if let Some(old) = self.phase.replace(phase) {
            // 3 -> 2 -> 0 -> 1 -> 3 is clockwise. Reject diagonal jumps.
            match (old << 2) | phase {
                14 | 8 | 1 | 7 => self.motion += 1,
                11 | 2 | 4 | 13 => self.motion -= 1,
                _ if old != phase => self.motion = 0,
                _ => {}
            }
        }
        let detent = self.motion / transitions;
        self.motion %= transitions;
        (self.stable, detent as i32)
    }

    pub fn acquire(&mut self) -> u32 {
        self.motion = 0;
        self.stable |= self.previous[0];
        self.stable
    }
}

#[cfg(full_panel)]
const D: usize = 0x5000_0c00;

#[cfg(full_panel)]
pub fn configure_matrix() {
    modify(0x4002_1034, 0, 8);
    let _ = read(0x4002_1034);
    modify(D, 3 << 18, 0);
    modify(D + 12, 3 << 18, 1 << 18);
    // Preload high and make unselected rows high impedance, including PB14.
    write(B + 0x18, 0xf800);
    modify(B + 4, 0, 0xf800);
    modify(B, 0xffc0_0000, 0x5540_0000);
}

#[cfg(full_panel)]
impl Inputs {
    pub fn matrix_sample(&self) -> u32 {
        // PB14 was already sampled by scan_steps. Its bits 1..5 are keys 24..28.
        let mut mask = (self.previous[0] >> 1) << 24;
        for row in [0usize, 1, 2, 4] {
            let selector = 1 << (11 + row);
            select(B, selector);
            let a = !read(A + 16);
            let b = !read(B + 16);
            let d = !read(D + 16);
            write(B + 0x18, selector);
            let columns = [a >> 9, a >> 10, a >> 15, b >> 8, b >> 9, d >> 9];
            for (column, value) in columns.into_iter().enumerate() {
                mask |= (value & 1) << crate::panel_protocol::SWITCH_ROUTES[row * 6 + column];
            }
        }
        mask
    }
}
