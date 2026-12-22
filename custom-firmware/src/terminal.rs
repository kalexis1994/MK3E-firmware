use crate::{geometry::WIDTH, gestures::Gestures, lcd::Lcd};

pub struct Terminal {
    display: Lcd,
    sequence: u32,
    acquired: bool,
    pub gestures: Gestures,
}

impl Terminal {
    pub fn new() -> Self {
        Self {
            display: Lcd::new(),
            sequence: 0,
            acquired: false,
            gestures: Gestures::default(),
        }
    }

    pub fn active(&self) -> bool {
        self.sequence != 0
    }

    pub fn exchange(
        &mut self,
        packet: &[u8],
        present: impl FnOnce(&Lcd, u8, [[u8; 3]; 4]) -> Option<()>,
        send: impl FnOnce(u8, &[u8]),
    ) -> Option<()> {
        if packet.len() < 6
            || packet[..3] != *b"RF\x01"
            || u16::from_le_bytes([packet[4], packet[5]]) as usize != packet.len() - 6
        {
            return None;
        }
        let body = &packet[6..];
        match packet[3] {
            1 if body.is_empty() && !self.acquired => {
                self.acquired = true;
                // Width, height, vertical mono pages, RGB keys, encoder, refresh limit.
                send(2, &[128, 64, 1, 4, 1, 30]);
                return Some(());
            }
            3 if self.acquired => {
                let (mask, colors) = self.frame(body)?;
                present(&self.display, mask, colors)?;
            }
            4 if self.active() && body.is_empty() => {}
            _ => return None,
        }
        let mut reply = [0; 36];
        reply[..4].copy_from_slice(&self.sequence.to_le_bytes());
        let count = self.gestures.drain(&mut reply[4..])?;
        send(5, &reply[..4 + count]);
        Some(())
    }

    fn frame(&mut self, body: &[u8]) -> Option<(u8, [[u8; 3]; 4])> {
        let seq = u32::from_le_bytes(body.get(..4)?.try_into().ok()?);
        let mask = *body.get(4)?;
        if seq != self.sequence.checked_add(1)?
            || (self.sequence == 0 && mask != 255)
            || body.len() != 17 + mask.count_ones() as usize * WIDTH
        {
            return None;
        }
        if body[5..17].iter().any(|&channel| channel > 63) {
            return None;
        }
        let mut colors = [[0; 3]; 4];
        for (color, bytes) in colors.iter_mut().zip(body[5..17].chunks_exact(3)) {
            color.copy_from_slice(bytes);
        }
        let mut pages = body[17..].chunks_exact(WIDTH);
        for (page, dest) in self.display.bytes.chunks_exact_mut(WIDTH).enumerate() {
            if mask & (1 << page) != 0 {
                dest.copy_from_slice(pages.next()?);
            }
        }
        self.sequence = seq;
        Some((mask, colors))
    }

    /// Only a committed screen is a valid base for a differential update.
    #[allow(dead_code)] // Only the physical refresh profile reads the base.
    pub fn committed_pixels(&self) -> Option<&[u8; 1024]> {
        self.active().then_some(&self.display.bytes)
    }
}
