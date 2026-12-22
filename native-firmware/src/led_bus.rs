//! TIM3_CH1, PC6 AF1, DMA1 channel 4. The lab core runs at 16 MHz.
//! Period 20 and compares 5/10 approximate stock 80 and 19/39 at 64 MHz.
use crate::panel::{modify, read, write};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

const TIM: usize = 0x4000_0400;
const DMA: usize = 0x4002_0044;
const PC: usize = 0x5000_0800;
// The panel guest must leave PC6 low after the final data bit. DMA completion
// precedes the last preload, so include a full latch interval at zero duty.
const COUNT: usize = if cfg!(small_panel) { 1034 + 256 } else { 1034 };
static mut WAVE: [u16; COUNT] = [0; COUNT];
static READY: AtomicBool = AtomicBool::new(false);
pub static PENDING: AtomicBool = AtomicBool::new(false);

pub fn configure() {
    modify(0x4002_1038, 0, 1);
    modify(0x4002_103c, 0, 2);
    let _ = read(0x4002_103c);
    modify(PC + 0x20, 15 << 24, 1 << 24);
    modify(PC, 3 << 12, 2 << 12);
    write(TIM, 0);
    write(TIM + 0x28, 0);
    write(TIM + 0x2c, 19);
    write(TIM + 0x18, 0x68);
    write(TIM + 0x34, 0);
    write(TIM + 0x14, 1);
    write(TIM + 0x20, 1);
    write(0x4002_080c, 32);
    write(DMA, 0x590);
    write(DMA + 8, (TIM + 0x34) as u32);
    write(DMA + 12, (&raw const WAVE) as u32);
    PENDING.store(true, Relaxed);
    READY.store(true, Relaxed);
}

pub fn service(planes: &[u16; 18]) {
    if !READY.load(Relaxed) {
        return;
    }
    if read(DMA) & 1 != 0 {
        if read(0x4002_0000) & 0x2000 == 0 {
            return;
        }
        write(TIM, 0);
        write(DMA, 0x590);
    }
    if !PENDING.load(Relaxed) {
        return;
    }
    // SAFETY: only the foreground writes this buffer, with the DMA channel off.
    let wave = unsafe { &mut *(&raw mut WAVE) };
    wave[0] = 5;
    wave[1..170].fill(0);
    wave[170..1034].fill(5);
    #[cfg(full_panel)]
    crate::panel_lights::encode(&mut wave[170..1034], planes);
    // Physical positions of soft keys 1..4 and pads 1..8, zero based.
    #[cfg(not(full_panel))]
    for (lamp, slot) in [9, 8, 7, 6, 25, 24, 23, 22, 32, 33, 34, 35]
        .into_iter()
        .enumerate()
    {
        for (channel, component) in [1, 0, 2].into_iter().enumerate() {
            for bit in 0..6 {
                if planes[bit * 3 + component] & (1 << lamp) != 0 {
                    wave[170 + slot * 24 + channel * 8 + 7 - bit] = 10;
                }
            }
        }
    }
    core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::Release);
    write(0x4002_0004, 0xf000);
    write(DMA + 4, COUNT as u32);
    write(TIM + 0x24, 0);
    write(TIM + 0x0c, 0x200);
    write(DMA, 0x591);
    write(TIM, 1);
    PENDING.store(false, Relaxed);
}
