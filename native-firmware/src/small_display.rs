//! The USB interrupt queues EP1 packets. Only the foreground touches this state or SPI.
use crate::{bulk, panel::Panel, small_wire::*, terminal::Terminal, waiting};

struct DisplayLink {
    terminal: Terminal,
    wire: [u8; MAX_SYSEX],
    packet: [u8; MAX_PACKET],
    used: usize,
    last_complete: u32,
    #[cfg(small_panel)]
    panel: crate::small_panel::PanelSession,
}

static mut DISPLAY: Option<DisplayLink> = None;

pub fn initialize() {
    // SAFETY: called once while interrupts are masked.
    unsafe {
        DISPLAY = Some(DisplayLink {
            terminal: Terminal::new(),
            wire: [0; MAX_SYSEX],
            packet: [0; MAX_PACKET],
            used: 0,
            last_complete: 0,
            #[cfg(small_panel)]
            panel: Default::default(),
        });
    }
}

impl DisplayLink {
    fn disconnect(&mut self, now: u32) {
        #[cfg(small_panel)]
        self.panel.disconnect();
        if self.terminal.active() {
            let _ = Panel::default().frame(&waiting::render().bytes, 255);
        }
        self.terminal = Terminal::new();
        self.used = 0;
        self.last_complete = now;
    }

    fn receive(&mut self, data: &[u8], reply: &mut [u8; 64], now: u32) -> Option<usize> {
        if data.len() % 4 != 0 {
            return None;
        }
        for (i, event) in data.chunks_exact(4).enumerate() {
            let count = match event[0] {
                4 => 3,
                5..=7 => (event[0] - 4) as usize,
                _ => {
                    self.used = 0;
                    continue;
                }
            };
            if event[1] == 0xf0 {
                self.used = 0;
            }
            if self.used == 0 && event[1] != 0xf0 {
                continue;
            }
            self.wire
                .get_mut(self.used..self.used + count)?
                .copy_from_slice(&event[1..=count]);
            self.used += count;
            if event[0] == 4 {
                continue;
            }
            let len = core::mem::take(&mut self.used);
            if !self.wire[..len].starts_with(b"\xf0\x7dRF") {
                continue;
            }
            if (i + 1) * 4 != data.len() {
                return None;
            }
            let size = decode_packet(&self.wire[..len], &mut self.packet)?;
            if self.packet[..size] == *b"RF\x01\x01\0\0" {
                self.disconnect(now);
            }
            #[cfg(small_panel)]
            {
                let mut response = [0; 36];
                let count =
                    self.panel
                        .exchange(&mut self.terminal, &self.packet[..size], &mut response)?;
                self.last_complete = now;
                return send(&response[..count], reply);
            }
            #[cfg(not(small_panel))]
            {
                let mut response = [0; 16];
                self.terminal.exchange(
                    &self.packet[..size],
                    |lcd, mask, _| Panel::default().frame(&lcd.bytes, mask).ok(),
                    |kind, body| {
                        response[..6].copy_from_slice(&[b'R', b'F', 1, kind, body.len() as u8, 0]);
                        if kind == 2 {
                            // This profile has a display only. It does not drive unverified pins.
                            response[6..12].copy_from_slice(&[128, 64, 1, 0, 0, 15]);
                        } else if body.len() == 4 {
                            response[6..10].copy_from_slice(body);
                        }
                    },
                )?;
                self.last_complete = now;
                return send(&response[..6 + response[4] as usize], reply);
            }
        }
        Some(0)
    }
}

fn send(packet: &[u8], reply: &mut [u8; 64]) -> Option<usize> {
    let mut wire = [0; 48];
    let len = encode(packet, &mut wire)?;
    usb_events(&wire[..len], reply)
}

pub fn service(now: u32) {
    // SAFETY: exclusive access in the foreground after initialization.
    let Some(link) = (unsafe { &mut *(&raw mut DISPLAY) }) else {
        return;
    };
    if now.wrapping_sub(link.last_complete) >= 2000 {
        bulk::expire_reply();
        link.disconnect(now);
    }
    match bulk::take() {
        bulk::Work::Idle => {}
        bulk::Work::Reset => link.disconnect(now),
        bulk::Work::Packet(bytes, count) => {
            let mut reply = [0; 64];
            let len = bytes
                .get(..count)
                .and_then(|data| link.process_packet(data, &mut reply, now))
                .unwrap_or_else(|| {
                    link.disconnect(now);
                    send(b"RF\x01\xff\0\0", &mut reply).unwrap_or_default()
                });
            bulk::finish(&reply[..len]);
        }
    }
}

impl DisplayLink {
    #[inline(always)]
    fn process_packet(&mut self, data: &[u8], reply: &mut [u8; 64], now: u32) -> Option<usize> {
        #[cfg(streaming_midi)]
        if data.len() == 64 && self.used != 0 && self.used + 48 <= MAX_SYSEX {
            // A continuation carries sixteen three-byte groups. Keep the
            // generic parser for restarts, the first packet and all endings.
            let destination = &mut self.wire[self.used..self.used + 48];
            for (event, bytes) in data.chunks_exact(4).zip(destination.chunks_exact_mut(3)) {
                if event[0] != 4 || event[1] == 0xf0 {
                    // The prefix is still untouched. Replay from the original cursor.
                    return self.receive(data, reply, now);
                }
                bytes.copy_from_slice(&event[1..4]);
            }
            self.used += 48;
            return Some(0);
        }
        self.receive(data, reply, now)
    }
}

#[cfg(display_dma)]
use crate::frame_timing::decode_packet;
#[cfg(not(display_dma))]
use crate::small_wire::decode as decode_packet;
