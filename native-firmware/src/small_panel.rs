//! Dedicated SMALL panel. SysTick owns sampling, the foreground owns SPI and DMA.
use crate::{
    bulk::critical, gestures::Gestures, inputs::Inputs, led_bus, lights, panel::Panel,
    panel_settings::PanelSettings, terminal::Terminal,
};

#[derive(Default)]
struct Scanner {
    #[cfg(full_panel)]
    switches: crate::switch_monitor::SwitchMonitor,
    inputs: Inputs,
    gestures: Gestures,
    settings: PanelSettings,
    enabled: bool,
}

static mut SCANNER: Option<Scanner> = None;

pub fn initialize() {
    crate::inputs::configure();
    #[cfg(full_panel)]
    crate::inputs::configure_matrix();
    #[cfg(performance)]
    crate::inputs::configure_keybed();
    led_bus::configure();
    lights::service();
    // SAFETY: reset has interrupts masked until initialization is complete.
    unsafe {
        SCANNER = Some(Scanner::default());
    }
}

pub fn scan(now: u32) {
    // SAFETY: only SysTick calls scan. All foreground access masks interrupts.
    let Some(scanner) = (unsafe { &mut *(&raw mut SCANNER) }) else {
        return;
    };
    #[cfg(performance)]
    crate::performance::scan(now);
    let options = scanner.settings;
    let (buttons, steps) = scanner.inputs.scan_steps(options.transitions as i8);
    #[cfg(full_panel)]
    scanner
        .switches
        .scan(scanner.inputs.matrix_sample(), now, options.hold_ms);
    if scanner.enabled {
        let motion = if options.reverse { -steps } else { steps };
        scanner
            .gestures
            .scan_with_hold(buttons, motion, now, options.hold_ms.into());
    }
}

fn with_scanner<T>(operation: impl FnOnce(&mut Scanner) -> T) -> T {
    critical(|| {
        // SAFETY: only called by foreground code with SysTick masked until return.
        let scanner = unsafe { &mut *(&raw mut SCANNER) };
        operation(scanner.as_mut().expect("Panel initialized before USB"))
    })
}

fn arm(settings: PanelSettings, enabled: bool) {
    with_scanner(|s| {
        s.settings = settings;
        s.enabled = enabled;
        s.gestures = Gestures::default();
        s.gestures.suppress_held(s.inputs.acquire());
        #[cfg(full_panel)]
        s.switches.resync();
    });
}

#[derive(Default)]
pub struct PanelSession {
    #[cfg(full_panel)]
    lighting: crate::panel_lights::Lighting,
    linked: bool,
    settings: PanelSettings,
    colors: [[u8; 3]; 4],
}

impl PanelSession {
    pub fn disconnect(&mut self) {
        *self = Self::default();
        arm(self.settings, false);
        #[cfg(performance)]
        crate::performance::stop();
        #[cfg(not(full_panel))]
        lights::soft(self.colors);
        #[cfg(full_panel)]
        self.refresh_lights();
    }

    #[cfg(not(full_panel))]
    fn refresh_lights(&self) {
        let scale = self.settings.brightness as u16;
        lights::soft(
            self.colors
                .map(|rgb| rgb.map(|value| ((value as u16 * scale + 31) / 63) as u8)),
        );
    }

    #[cfg(full_panel)]
    fn refresh_lights(&self) {
        self.lighting.refresh(self.colors, self.settings.brightness);
    }

    fn configure(&mut self, packet: &[u8], reply: &mut [u8; 36]) -> Option<usize> {
        if !self.linked {
            return None;
        }
        let next = PanelSettings::parse(packet)?;
        let old = self.settings;
        if next.hold_ms != old.hold_ms
            || next.transitions != old.transitions
            || next.reverse != old.reverse
        {
            arm(next, true);
        }
        self.settings = next;
        self.refresh_lights();
        reply[..11].copy_from_slice(&next.packet());
        reply[3] = 7;
        Some(11)
    }

    pub fn exchange(
        &mut self,
        terminal: &mut Terminal,
        packet: &[u8],
        reply: &mut [u8; 36],
    ) -> Option<usize> {
        if packet[3] == 6 {
            return self.configure(packet, reply);
        }
        #[cfg(full_panel)]
        if self.linked {
            use crate::panel_protocol::*;
            #[cfg(performance)]
            if packet[3] >= 14 && !(cfg!(fast_refresh) && packet[3] == 28) {
                return performance_request(packet, reply);
            }
            match packet[3] {
                8 if packet == SNAPSHOT => {
                    return Some(with_scanner(|s| s.switches.snapshot(reply)));
                }
                10 => {
                    let size = self.lighting.replace(&packet[6..], reply)?;
                    self.refresh_lights();
                    return Some(size);
                }
                12 if packet.len() == 7 => {
                    return self
                        .lighting
                        .read(packet[6], self.settings.brightness, reply);
                }
                _ => {}
            }
        }
        #[cfg(fast_refresh)]
        let mut expanded = [0; crate::small_wire::MAX_PACKET];
        #[cfg(fast_refresh)]
        let mut spans = crate::refresh_protocol::FULL_WIDTH;
        #[cfg(fast_refresh)]
        let packet = if packet[3] == crate::refresh_protocol::PATCH {
            let size = crate::refresh_protocol::expand(
                packet,
                terminal.committed_pixels()?,
                &mut expanded,
                &mut spans,
            )?;
            &expanded[..size]
        } else {
            packet
        };
        let was_active = terminal.active();
        terminal.exchange(
            packet,
            |lcd, mask, colors| {
                if mask != 0 {
                    #[cfg(fast_refresh)]
                    refresh_display(&lcd.bytes, mask, spans)?;
                    #[cfg(not(fast_refresh))]
                    Panel::default().frame(&lcd.bytes, mask).ok()?;
                }
                if !cfg!(fast_refresh) || self.colors != colors {
                    self.colors = colors;
                    self.refresh_lights();
                }
                Some(())
            },
            |kind, body| {
                reply[..6].copy_from_slice(&[b'R', b'F', 1, kind, body.len() as u8, 0]);
                reply[6..6 + body.len()].copy_from_slice(body);
            },
        )?;
        if reply[3] == 2 {
            reply[11] = 15;
            self.linked = true;
            #[cfg(full_panel)]
            {
                #[cfg(performance)]
                let caps = crate::performance::CAPABILITIES;
                #[cfg(not(performance))]
                let caps = crate::panel_protocol::CAPABILITIES;
                reply[..caps.len()].copy_from_slice(caps);
                return Some(caps.len());
            }
            #[cfg(not(full_panel))]
            return Some(12);
        }
        if !was_active {
            arm(self.settings, true);
        }
        // 36 raw bytes pack to at most 48 SysEx bytes, one USB IN transfer.
        // Leave up to six more gestures queued for the next poll.
        let count = with_scanner(|s| s.gestures.drain_batch(&mut reply[10..]))?;
        reply[4] = 4 + count as u8;
        Some(10 + count)
    }
}

#[cfg(all(performance, not(streaming_midi)))]
use crate::performance::exchange as performance_request;
#[cfg(streaming_midi)]
fn performance_request(packet: &[u8], reply: &mut [u8; 36]) -> Option<usize> {
    #[cfg(display_dma)]
    if packet == crate::refresh_protocol::DMA_TIMING {
        return Some(crate::frame_timing::dma_report(reply));
    }
    if packet == crate::refresh_protocol::FRAME_TIMING {
        return Some(crate::frame_timing::report(reply));
    }
    crate::performance::exchange(packet, reply)
}

#[cfg(fast_refresh)]
#[inline(always)]
fn refresh_display(pixels: &[u8; 1024], mask: u8, spans: [(u8, u8); 8]) -> Option<()> {
    #[cfg(streaming_midi)]
    return crate::frame_timing::paint(|| Panel::default().refresh(pixels, mask, spans)).ok();
    #[cfg(not(streaming_midi))]
    Panel::default().refresh(pixels, mask, spans).ok()
}
