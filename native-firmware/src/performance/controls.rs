//! Sample the two ADC banks and the nine auxiliary quadrature encoders.
use super::pad_adc;
use crate::{
    control_protocol::*,
    panel::{modify, read, write},
};

const PORT_C: usize = 0x5000_0800;
const ROWS: u32 = 0xf800;

pub(super) fn configure() {
    // PC7..10 pulled high, PC11..15 released open-drain. Leave PC6 (LED) alone.
    write(PORT_C + 0x18, ROWS);
    modify(PORT_C + 4, ROWS, ROWS);
    modify(PORT_C + 12, 0xffff_c000, 0x0015_4000);
    modify(PORT_C, 0xffff_c000, 0x5540_0000);
}

#[cfg_attr(fast_refresh, inline(never))]
fn read_phases() -> u32 {
    let mut packed = 0;
    for row in 0..5 {
        let select = 1 << (11 + row);
        write(PORT_C + 0x28, select);
        // SAFETY: fixed settling delay without stack or register effects.
        unsafe {
            core::arch::asm!(
                ".rept 32",
                "nop",
                ".endr",
                options(nostack, preserves_flags)
            )
        }
        let pins = read(PORT_C + 16);
        write(PORT_C + 0x18, select);
        let pair = ((pins >> 9) & 3) | ((pins >> 5) & 12);
        packed |= pair << (4 * row);
    }
    // Pair zero is the main encoder, handled separately by the panel.
    packed >> 2
}

#[derive(Clone, Copy)]
pub(super) struct Sample {
    phases: u32,
    analog: [u16; 12],
}

// PB10 has been high during the key sweep. Read bank 1 first and always
// return to bank 0 before the encoder scan, even if an ADC conversion fails.
pub(super) fn sample(enabled: bool) -> (Sample, Option<[u16; 8]>) {
    let sliders = if enabled { pad_adc::sequence() } else { None };
    pad_adc::select_faders(false);
    let phases = read_phases();
    let mut sample = Sample {
        phases,
        analog: [0; 12],
    };
    if let Some(bank_one) = sliders {
        if let Some(bank_zero) = pad_adc::sequence() {
            for (dest, src) in sample.analog[..9]
                .iter_mut()
                .zip(bank_one[..9].iter().rev())
            {
                *dest = *src;
            }
            sample.analog[9] = bank_one[9]; // Pitch
            sample.analog[10] = bank_zero[10]; // Modulation
            sample.analog[11] = bank_zero[8]; // Pedal
            let mut pads = [0; 8];
            pads.copy_from_slice(&bank_zero[..8]);
            return (sample, Some(pads));
        }
    }
    (sample, None)
}

#[derive(Default)]
pub(super) struct Controls {
    latest: Option<Sample>,
    transitions: [i16; 9],
    invalid: u16,
}

impl Controls {
    pub fn observe(&mut self, sample: Sample) {
        let Some(previous) = self.latest.replace(sample) else {
            return;
        };
        if cfg!(fast_refresh) && previous.phases == sample.phases {
            return;
        }
        for (index, total) in self.transitions.iter_mut().enumerate() {
            let shift = 2 * index;
            let old = (previous.phases >> shift) & 3;
            let new = (sample.phases >> shift) & 3;
            match old << 2 | new {
                14 | 8 | 1 | 7 => *total = total.wrapping_add(1),
                11 | 2 | 4 | 13 => *total = total.wrapping_sub(1),
                _ if old != new => self.invalid |= 1 << index,
                _ => {}
            }
        }
    }

    pub fn reply(&self, packet: &[u8], reply: &mut [u8; 36], fault: u8) -> Option<usize> {
        let sample = self.latest.unwrap_or(Sample {
            phases: 0,
            analog: [0; 12],
        });
        match packet {
            ANALOG => {
                for (out, value) in reply[10..34].chunks_exact_mut(2).zip(sample.analog) {
                    out.copy_from_slice(&value.to_le_bytes());
                }
                reply[34] = fault;
            }
            ROTARY => {
                for (out, value) in reply[10..28].chunks_exact_mut(2).zip(self.transitions) {
                    out.copy_from_slice(&value.to_le_bytes());
                }
                reply[28..30].copy_from_slice(&self.invalid.to_le_bytes());
                reply[30..34].copy_from_slice(&sample.phases.to_le_bytes());
                reply[34] = 0;
            }
            _ => return None,
        }
        reply[35] = u8::from(self.latest.is_some());
        Some(36)
    }
}
