use crate::{geometry::DISPLAY_BYTES, panel::Panel, terminal::Terminal, waiting};

static mut SESSION: Option<Session> = None;
const MAX: usize = 6 + 17 + DISPLAY_BYTES;
struct Session {
    terminal: Terminal,
    inputs: crate::inputs::Inputs,
    packet: [u8; MAX],
    used: usize,
    last_scan: u32,
    last_request: u32,
    showing_banks: bool,
}

pub fn initialize() {
    // SAFETY: called once, before any callback, with interrupts masked.
    unsafe {
        SESSION = Some(Session {
            terminal: Terminal::new(),
            inputs: Default::default(),
            packet: [0; MAX],
            used: 0,
            last_scan: 0,
            last_request: 0,
            showing_banks: false,
        })
    }
}

fn reply(packet: &mut [u8; 42], kind: u8, data: &[u8]) -> usize {
    packet[..6].copy_from_slice(&[b'R', b'F', 1, kind, data.len() as u8, 0]);
    packet[6..6 + data.len()].copy_from_slice(data);
    6 + data.len()
}

impl Session {
    fn reset(&mut self) {
        crate::lights::soft([[0; 3]; 4]);
        if self.terminal.active() {
            let _ = Panel::default().frame(&waiting::render().bytes, 255);
        }
        self.used = 0;
        self.terminal = Terminal::new();
    }

    fn accept(&mut self, bytes: &[u8], output: &mut [u8; 42]) -> Option<usize> {
        if bytes.is_empty() {
            return None;
        }
        let end = self.used + bytes.len();
        self.packet.get_mut(self.used..end)?.copy_from_slice(bytes);
        self.used = end;
        if end < 6 {
            return Some(0);
        }
        let expected = 6 + u16::from_le_bytes([self.packet[4], self.packet[5]]) as usize;
        if expected > MAX || end > expected || &self.packet[..3] != b"RF\x01" {
            return None;
        }
        if end < expected {
            return Some(0);
        }
        self.used = 0;
        let was_active = self.terminal.active();
        let mut size = 0;
        self.terminal.exchange(
            &self.packet[..end],
            |lcd, mask, lights| {
                Panel::default().frame(&lcd.bytes, mask).ok()?;
                crate::lights::soft(lights);
                Some(())
            },
            |kind, data| size = reply(output, kind, data),
        )?;
        if !was_active && self.terminal.active() {
            self.showing_banks = false;
            self.terminal.gestures.suppress_held(self.inputs.acquire());
        }
        Some(size)
    }
}

pub fn service(now: u32) {
    use crate::bulk::{self, Work};
    let work = bulk::take();
    // SAFETY: only the foreground loop owns SESSION after startup.
    let Some(session) = (unsafe { &mut *(&raw mut SESSION) }) else {
        if matches!(work, Work::Packet(..)) {
            bulk::finish(b"RF\x01\xff\0\0");
        }
        return;
    };
    if matches!(work, Work::Reset) {
        session.reset();
        session.last_request = now;
    }
    if now != session.last_scan {
        session.last_scan = now;
        if now.wrapping_sub(session.last_request) >= 2000 {
            bulk::expire_reply();
            session.reset();
            session.last_request = now;
        }
        let (buttons, detents) = session.inputs.scan();
        if session.terminal.active() {
            session.terminal.gestures.scan(buttons, detents, now);
        } else {
            let show = buttons == crate::keys::PUSH;
            if show != session.showing_banks {
                let screen = if show {
                    crate::diagnostics::bank_page()
                } else {
                    waiting::render()
                };
                if Panel::default().frame(&screen.bytes, 255).is_ok() {
                    session.showing_banks = show;
                }
            }
        }
    }
    if let Work::Packet(data, count) = work {
        let mut output = [0; 42];
        let size = data
            .get(..count)
            .and_then(|bytes| session.accept(bytes, &mut output))
            .unwrap_or_else(|| {
                session.reset();
                reply(&mut output, 255, &[])
            });
        if size != 0 {
            session.last_request = now;
        }
        bulk::finish(&output[..size]);
    }
}
