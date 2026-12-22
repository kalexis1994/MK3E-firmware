use crate::{
    font,
    geometry::{DISPLAY_BYTES, HEIGHT, WIDTH},
};

pub struct Lcd {
    pub bytes: [u8; DISPLAY_BYTES],
}

impl Lcd {
    pub fn new() -> Self {
        Self {
            bytes: [0; DISPLAY_BYTES],
        }
    }

    // XOR lets the same lettering work against an inverted selection bar.
    pub fn invert(&mut self, x: usize, y: usize, width: usize, height: usize) {
        for row in y..(y + height).min(HEIGHT) {
            for column in x..(x + width).min(WIDTH) {
                self.bytes[row / 8 * WIDTH + column] ^= 1 << (row % 8);
            }
        }
    }

    pub fn text(&mut self, x: usize, y: usize, text: &[u8], scale: usize) {
        for (index, &glyph) in text.iter().enumerate() {
            for (column, bits) in font::columns(glyph).iter().enumerate() {
                for row in 0..7 {
                    if bits & (1 << row) != 0 {
                        self.invert(
                            x + (index * 6 + column) * scale,
                            y + row * scale,
                            scale,
                            scale,
                        );
                    }
                }
            }
        }
    }
}
