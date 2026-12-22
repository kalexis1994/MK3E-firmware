//! The performance scanner runs only after an explicit, negotiated USB request.
#[cfg(adjustable_settling)]
mod capture;
mod events;
mod keybed;
mod pad_adc;
mod pads;
#[cfg(adjustable_settling)]
mod settling;
#[cfg(not(adjustable_settling))]
pub use crate::performance_protocol::CAPABILITIES;
#[cfg(all(adjustable_settling, not(aux_controls)))]
pub use crate::settling_protocol::CAPABILITIES;
use crate::{bulk::critical, performance_protocol::*};
#[cfg(adjustable_settling)]
pub use capture::{scan, service};

struct Scanner {
    #[cfg(adjustable_settling)]
    timing: settling::RowTiming,
    keys: keybed::Keybed,
    pads: pads::Pads,
    events: events::Events,
    thresholds: Thresholds,
    adc_fault: u8,
    tick: u32,
    #[cfg(aux_controls)]
    controls: controls::Controls,
}

static mut ACTIVE: Option<Scanner> = None;

fn with_scanner<T>(f: impl FnOnce(&mut Option<Scanner>) -> T) -> T {
    critical(|| {
        // SAFETY: foreground access excludes SysTick and is never nested.
        unsafe { f(&mut *(&raw mut ACTIVE)) }
    })
}

pub fn stop() {
    #[cfg(adjustable_settling)]
    capture::stop();
    with_scanner(|active| *active = None);
}

#[cfg(not(adjustable_settling))]
pub fn scan(now: u32) {
    // SAFETY: SysTick is the only interrupt accessing the scanner.
    let Some(scanner) = (unsafe { &mut *(&raw mut ACTIVE) }) else {
        return;
    };
    scanner.tick = now;
    scanner
        .keys
        .scan(crate::inputs::contacts(), now, &mut scanner.events);
    if scanner.adc_fault == 0 {
        if let Some(samples) = pad_adc::sample() {
            scanner
                .pads
                .scan(samples, scanner.thresholds, now, &mut scanner.events);
        } else {
            scanner.adc_fault = 2;
            scanner.pads.silence(now, &mut scanner.events);
        }
    }
}

pub fn exchange(packet: &[u8], reply: &mut [u8; 36]) -> Option<usize> {
    if let Some(thresholds) = Thresholds::parse(packet) {
        stop();
        // Allow USB and SysTick during regulator startup and calibration.
        let adc_fault = u8::from(!pad_adc::initialize());
        with_scanner(|active| {
            *active = Some(Scanner {
                #[cfg(adjustable_settling)]
                timing: Default::default(),
                keys: Default::default(),
                pads: Default::default(),
                events: Default::default(),
                thresholds,
                adc_fault,
                tick: 0,
                #[cfg(aux_controls)]
                controls: Default::default(),
            })
        });
        #[cfg(adjustable_settling)]
        capture::start(adc_fault == 0);
        reply[..10].copy_from_slice(packet);
        reply[3] = 15;
        reply[4] = 5;
        reply[10] = adc_fault;
        return Some(11);
    }
    with_scanner(|active| {
        let scanner = active.as_mut()?;
        #[cfg(adjustable_settling)]
        if packet[3] == 22 {
            return scanner.timing.exchange(packet, reply);
        }
        reply[6..10].copy_from_slice(&scanner.tick.to_le_bytes());
        let size = match packet {
            CONTACTS => {
                scanner.keys.snapshot(&mut reply[10..34]);
                reply[34..].copy_from_slice(&scanner.events.lost.to_le_bytes());
                36
            }
            PADS => {
                scanner.pads.snapshot(&mut reply[10..35]);
                reply[35] = scanner.adc_fault;
                36
            }
            EVENTS => 10 + scanner.events.drain(scanner.tick, &mut reply[10..]),
            #[cfg(aux_controls)]
            _ => scanner.controls.reply(packet, reply, scanner.adc_fault)?,
            #[cfg(not(aux_controls))]
            _ => return None,
        };
        reply[..6].copy_from_slice(&[b'R', b'F', 1, packet[3] + 1, (size - 6) as u8, 0]);
        Some(size)
    })
}

#[cfg(aux_controls)]
mod controls;
#[cfg(all(aux_controls, not(fast_refresh)))]
pub use crate::control_protocol::CAPABILITIES;
#[cfg(all(fast_refresh, not(streaming_midi)))]
pub use crate::refresh_protocol::CAPABILITIES;
#[cfg(display_dma)]
pub use crate::refresh_protocol::DMA_CAPABILITIES as CAPABILITIES;
#[cfg(all(streaming_midi, not(display_dma)))]
pub use crate::refresh_protocol::STREAM_CAPABILITIES as CAPABILITIES;
