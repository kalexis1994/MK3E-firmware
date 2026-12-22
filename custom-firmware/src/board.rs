//! The virtual board is the only source of volatile I/O in this build.
use crate::{board_layout::*, lcd::Lcd};
use core::ptr::write_volatile;

pub fn local(display: &Lcd, editing: bool) {
    let mint = [10, 63, 47];
    let white = [28, 34, 40];
    let amber = [63, 32, 5];
    let colors = [if editing { amber } else { white }, white, white, mint];
    present(display, colors);
}

pub fn present(display: &Lcd, colors: [[u8; 3]; 4]) {
    let _ = pages(display, 255, colors);
}

pub fn pages(display: &Lcd, mask: u8, colors: [[u8; 3]; 4]) -> Option<()> {
    // SAFETY: The virtual board maps 4 KiB at PORT. Both ranges fit this page.
    unsafe {
        for (page, bytes) in display.bytes.chunks_exact(WIDTH).enumerate() {
            if mask & (1 << page) != 0 {
                for (column, byte) in bytes.iter().enumerate() {
                    write_volatile((LCD as *mut u8).add(page * WIDTH + column), *byte);
                }
            }
        }
        for (index, byte) in colors.as_flattened().iter().enumerate() {
            write_volatile((SOFT_KEY_RGB as *mut u8).add(index), *byte);
        }
    }
    Some(())
}
