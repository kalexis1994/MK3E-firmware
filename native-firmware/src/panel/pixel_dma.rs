//! Paired SPI1 byte transfers on DMA1 channels 1 and 2. The LED waveform
//! owns channel 4. Do not reset the shared DMA controller or its other flags.
use super::*;
use core::sync::atomic::{AtomicBool, Ordering, compiler_fence};

pub(super) const MIN_SPAN: usize = 32;
const DMA: usize = 0x4002_0000;
const RX: usize = DMA + 0x08;
const TX: usize = DMA + 0x1c;
const MUX: usize = 0x4002_0800;
const RX_REQUEST: u32 = 16;
const TX_REQUEST: u32 = 17;
const RX_CONFIG: u32 = 2 << 12; // High priority. Discard every byte at the same location.
const TX_CONFIG: u32 = (1 << 12) | (1 << 7) | (1 << 4);
const COMPLETE: u32 = 0x22;
const ERROR: u32 = 0x88;
const SPI_MODE: u32 = 0x1700;

static DISABLED: AtomicBool = AtomicBool::new(false);
static mut DISCARD: u8 = 0;
// The controller never retains a pointer to the caller's framebuffer, even
// on a timeout. The staging area is never repurposed after a DMA error.
static mut PAGE: [u8; WIDTH] = [0; WIDTH];

pub(super) fn available() -> bool {
    let ready = !DISABLED.load(Ordering::Relaxed)
        && read(RCC + 0x38) & 1 != 0
        && (read(RX) | read(TX)) & 1 == 0;
    if !ready {
        crate::frame_timing::fallback();
    }
    ready
}

fn channel(base: usize, config: u32, buffer: u32, count: u32) {
    write(base, config);
    write(base + 4, count);
    write(base + 8, (SPI + 12) as u32);
    write(base + 12, buffer);
}

fn barrier() {
    compiler_fence(Ordering::SeqCst);
    // SAFETY: order the SRAM copy and peripheral accesses across DMA ownership.
    unsafe { core::arch::asm!("dsb", options(nostack, preserves_flags)) }
}

fn wait_for_both() -> Result<(), Fault> {
    for _ in 0..2048 {
        let flags = read(DMA);
        if flags & ERROR != 0 {
            return Err(Fault::Transmit);
        }
        if flags & COMPLETE == COMPLETE {
            return Ok(());
        }
    }
    Err(Fault::Receive)
}

pub(super) fn send(panel: &mut Panel, bytes: &[u8]) -> Result<(), Fault> {
    if !(MIN_SPAN..=WIDTH).contains(&bytes.len()) {
        return Err(Fault::Transmit);
    }
    let count = bytes.len() as u32;
    // SAFETY: only foreground rendering enters here, after both channels
    // were checked idle. PAGE is a distinct fixed-size staging buffer.
    unsafe {
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), (&raw mut PAGE).cast(), bytes.len());
    }
    write(MUX, RX_REQUEST);
    write(MUX + 4, TX_REQUEST);
    write(DMA + 4, 0xff);
    channel(RX, RX_CONFIG, (&raw mut DISCARD) as u32, count);
    channel(TX, TX_CONFIG, (&raw const PAGE) as u32, count);
    pin(DC, true);
    pin(CS, false);
    barrier();
    // Arm the sink before the first transmit request. Interrupts stay enabled.
    write(RX, RX_CONFIG | 1);
    write(SPI + 4, SPI_MODE | 1);
    write(TX, TX_CONFIG | 1);
    write(SPI + 4, SPI_MODE | 3);
    let transfer = wait_for_both();
    write(SPI + 4, SPI_MODE);
    write(TX, TX_CONFIG);
    write(RX, RX_CONFIG);
    barrier();
    let complete = (read(TX) | read(RX)) & 1 == 0 && read(TX + 4) == 0 && read(RX + 4) == 0;
    write(DMA + 4, 0xff);
    let idle = panel.wait(BUSY, 0, Fault::Busy);
    pin(CS, true);
    pin(DC, false);
    if transfer.is_err() || idle.is_err() || !complete || read(SPI + 8) & 0x41 != 0 {
        // Never acknowledge or resume a partial page. Drain at most the
        // four-byte RX FIFO, then read SR to clear a possible overrun.
        DISABLED.store(true, Ordering::Relaxed);
        crate::frame_timing::dma_error();
        for _ in 0..4 {
            if read(SPI + 8) & RXNE == 0 {
                break;
            }
            // SAFETY: same byte-wide receive register as the polling path.
            unsafe {
                let _ = read_volatile((SPI + 12) as *const u8);
            }
        }
        let _ = read(SPI + 8);
        transfer?;
        idle?;
        return Err(Fault::Receive);
    }
    panel.transactions += 1;
    panel.bytes += count as u16;
    crate::frame_timing::dma_span(count);
    Ok(())
}
