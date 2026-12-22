//! Candidate-board exercise, independent of the virtual guest and Arturia code.
#![no_std]
#![no_main]
// The display-only build shares the USB stack but omits interactive drivers.
#![cfg_attr(any(bank_display, small_midi), allow(dead_code))]

use core::{arch::global_asm, panic::PanicInfo};

mod bulk;
mod diagnostics;
mod endpoint;
#[path = "../../custom-firmware/src/font.rs"]
mod font;
#[path = "../../custom-firmware/src/geometry.rs"]
mod geometry;
#[path = "../../custom-firmware/src/gestures.rs"]
mod gestures;
mod inputs;
#[path = "../../custom-firmware/src/keys.rs"]
mod keys;
#[path = "../../custom-firmware/src/lcd.rs"]
mod lcd;
mod led_bus;
mod lights;
mod midi;
mod panel;
#[cfg(small_panel)]
mod panel_settings;
#[cfg(small_midi)]
mod small_display;
#[cfg(small_panel)]
mod small_panel;
#[cfg(small_midi)]
mod small_wire;
#[path = "../../custom-firmware/src/terminal.rs"]
mod terminal;
mod usb;
#[path = "../../custom-firmware/src/waiting.rs"]
mod waiting;

global_asm!(include_str!("../../startup-probe/src/reset.s"));

#[used]
#[unsafe(link_section = ".external_interrupts")]
static INTERRUPTS: [extern "C" fn(); 31] = {
    let mut table = [unhandled as extern "C" fn(); 31];
    table[8] = usb::irq;
    table
};

extern "C" fn unhandled() {
    unexpected_interrupt()
}

#[unsafe(link_section = ".ready")]
#[unsafe(no_mangle)]
pub extern "C" fn startup_complete() -> ! {
    // Reset has masked interrupts. Discard any inherited tick and NVIC state
    // before configuring our own interrupt sources on the candidate core.
    panel::write(0xe000_e010, 0); // SysTick CTRL
    panel::write(0xe000_e180, u32::MAX); // NVIC ICER
    // WFE must return to the foreground after an interrupt, including a USB reset.
    panel::modify(0xe000_ed10, 0x16, 0); // SCR: normal sleep, no sleep-on-exit or SEVONPEND
    // USB IRQ8 and SysTick share the MIDI endpoint. Neither may preempt the other.
    // Cortex-M0+ uses aligned word accesses for priority fields.
    panel::modify(0xe000_e408, 0xff, 0); // NVIC IPR2, interrupt 8
    panel::modify(0xe000_ed20, 0xff00_0000, 0); // SHPR3, SysTick
    // SAFETY: complete the core register writes before proceeding with startup.
    unsafe { core::arch::asm!("dsb", "isb", options(nostack, preserves_flags)) }
    usb::hold_reset();
    panel::write(0xe000_e280, u32::MAX); // NVIC ICPR
    panel::write(0xe000_ed04, (1 << 25) | (1 << 27)); // clear SysTick and PendSV
    let mut panel = panel::Panel::default();
    let result = panel.start();
    diagnostics::finish(&panel, result);
    #[cfg(bank_display)]
    {
        usb::start();
        if result.is_ok() {
            let _ = panel.frame(&diagnostics::bank_page().bytes, 255);
        }
        // SAFETY: reset established the stack and vector table. Only USB is enabled.
        unsafe { run() }
    }
    #[cfg(small_midi)]
    {
        if result.is_ok() {
            small_display::initialize();
            #[cfg(small_panel)]
            small_panel::initialize();
            panel::write(0xe000_e014, 15_999);
            panel::write(0xe000_e018, 0);
            panel::write(0xe000_e010, 7);
            usb::start();
        }
        // SAFETY: startup initialized the vector table and foreground state.
        unsafe { run() }
    }
    #[cfg(not(any(bank_display, small_midi)))]
    start_instrument(result)
}

#[cfg(not(bank_display))]
fn start_instrument(result: Result<(), panel::Fault>) -> ! {
    inputs::configure();
    if result.is_ok() {
        endpoint::initialize();
        led_bus::configure();
        lights::service();
    }
    // Model a 1 ms tick at a nominal 16 MHz. The board clock is unverified.
    panel::write(0xe000_e014, 15_999);
    panel::write(0xe000_e018, 0);
    panel::write(0xe000_e010, 7);
    usb::start();
    // SAFETY: reset established MSP and VTOR, all shared state is initialized.
    unsafe { run() }
}

// WFE consumes an event even when an interrupt fired just before sleeping.
global_asm!(
    r#"
    .syntax unified
    .thumb
    .section .text.run,"ax",%progbits
    .global run, park, wake
    .thumb_func
run:
    cpsie i
    isb
park:
    wfe
wake:
    bl service
    b park
"#
);

unsafe extern "C" {
    fn run() -> !;
}

static TICKS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

#[unsafe(no_mangle)]
pub extern "C" fn systick() {
    #[cfg(not(bank_display))]
    {
        use core::sync::atomic::Ordering::Relaxed;
        // Only SysTick writes the timebase.
        let now = TICKS.load(Relaxed).wrapping_add(1);
        TICKS.store(now, Relaxed);
        #[cfg(small_panel)]
        small_panel::scan(now);
        #[cfg(not(small_midi))]
        midi::tick(now);
        signal();
    }
}

fn signal() {
    // SAFETY: SEV only sets the event latch.
    unsafe { core::arch::asm!("sev", options(nostack)) }
}

#[unsafe(no_mangle)]
pub extern "C" fn service() {
    #[cfg(bank_display)]
    {
        // Keep the bank screen fixed. Drop application packets without parsing.
        if let bulk::Work::Packet(_, _) = bulk::take() {
            bulk::finish(&[]);
        }
    }
    #[cfg(adjustable_settling)]
    performance::service();
    #[cfg(small_midi)]
    small_display::service(TICKS.load(core::sync::atomic::Ordering::Relaxed));
    #[cfg(streaming_midi)]
    bulk::drain_burst();
    #[cfg(small_panel)]
    lights::service();
    #[cfg(not(any(bank_display, small_midi)))]
    {
        endpoint::service(TICKS.load(core::sync::atomic::Ordering::Relaxed));
        lights::service();
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn unexpected_interrupt() -> ! {
    loop {
        core::hint::spin_loop()
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unexpected_interrupt()
}

#[cfg(full_panel)]
mod panel_lights;
#[cfg(full_panel)]
mod panel_protocol;
#[cfg(full_panel)]
mod switch_monitor;
#[cfg(performance)]
mod performance;
#[cfg(performance)]
mod performance_protocol;
#[cfg(adjustable_settling)]
mod settling_protocol;
#[cfg(aux_controls)]
mod control_protocol;
#[cfg(fast_refresh)]
mod refresh_protocol;
#[cfg(streaming_midi)]
mod frame_timing;

#[cfg(display_dma)]
mod packed_frame;
