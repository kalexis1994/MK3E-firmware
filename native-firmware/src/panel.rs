//! STM32G0B1 hypothesis. Only GPIOB pins 3..7, SPI1 and necessary clocks.
use crate::{
    geometry::{DISPLAY_BYTES, WIDTH},
    waiting,
};
use core::ptr::{read_volatile, write_volatile};

const RCC: usize = 0x4002_1000;
const PORT: usize = 0x5000_0400;
const SPI: usize = 0x4001_3000;
const DC: u32 = 1 << 4;
const RESET: u32 = 1 << 6;
const CS: u32 = 1 << 7;
const TXE: u32 = 2;
const RXNE: u32 = 1;
const BUSY: u32 = 128;

pub(crate) fn read(address: usize) -> u32 {
    // SAFETY: callers supply aligned, fixed peripheral addresses on this profile.
    unsafe { read_volatile(address as *const u32) }
}
pub(crate) fn write(address: usize, value: u32) {
    // SAFETY: register addresses are internal constants, never host-provided.
    unsafe { write_volatile(address as *mut u32, value) }
}
pub(crate) fn modify(address: usize, mask: u32, bits: u32) {
    write(address, (read(address) & !mask) | bits);
}

#[repr(u8)]
#[derive(Clone, Copy)]
pub enum Fault {
    Clock = 1,
    Transmit = 2,
    Receive = 3,
    Busy = 4,
}

#[derive(Default)]
pub struct Panel {
    pub bytes: u16,
    pub transactions: u8,
    pub polls: u32,
    pub last_status: u32,
}

fn wait_clock(address: usize, mask: u32, expected: u32) -> Result<(), Fault> {
    for _ in 0..8192 {
        if read(address) & mask == expected {
            return Ok(());
        }
    }
    Err(Fault::Clock)
}

fn configure() -> Result<(), Fault> {
    // Use HSI rather than depending on an unverified external oscillator or PLL.
    modify(RCC, 0x3800, 1 << 8);
    wait_clock(RCC, 1 << 10, 1 << 10)?;
    modify(RCC + 8, 7, 0);
    wait_clock(RCC + 8, 0x38, 0)?;
    modify(RCC + 8, 0x7f00, 0);
    modify(RCC + 0x34, 0, 2);
    modify(RCC + 0x40, 0, 1 << 12);
    wait_clock(RCC + 0x34, 2, 2)?;
    wait_clock(RCC + 0x40, 1 << 12, 1 << 12)?;
    modify(RCC + 0x30, 0, 1 << 12);
    modify(RCC + 0x30, 1 << 12, 0);

    // Preload output levels while the pins are still inputs.
    write(PORT + 0x18, CS | ((DC | RESET) << 16));
    modify(PORT + 4, 0xf8, 0);
    modify(PORT + 8, 0xffc0, 0xcc0);
    modify(PORT + 12, 0xffc0, 0);
    modify(PORT + 0x20, 0x00f0_f000, 0);
    modify(PORT, 0xffc0, 0x5980);
    // PB3 SCK and PB5 MOSI, AF0. Master, software NSS, mode 3, 8-bit frames.
    write(SPI, 0x307);
    write(SPI + 4, 0x1700);
    write(SPI, 0x347);
    Ok(())
}

pub fn configuration() -> [u32; 4] {
    [read(RCC + 8), read(PORT) & 0xffc0, read(SPI), read(SPI + 4)]
}

fn pin(mask: u32, high: bool) {
    write(if high { PORT + 0x18 } else { PORT + 0x28 }, mask);
}

fn reset_delay() {
    // Conservative instruction delay, pending physical measurement.
    // SAFETY: clobbers only a private counter and flags, no stack or I/O.
    unsafe {
        core::arch::asm!("2:","subs {n}, #1","bne 2b",n=inout(reg) 80_000u32=>_,options(nostack,nomem))
    }
}

impl Panel {
    #[cfg_attr(bank_display, inline(never))]
    pub fn start(&mut self) -> Result<(), Fault> {
        configure()?;
        pin(RESET, true);
        reset_delay();
        pin(RESET, false);
        reset_delay();
        pin(RESET, true);
        for command in [0xe2, 0xa2, 0xa1, 0xc0, 0x24] {
            self.send(false, &[command])?;
        }
        self.send(false, &[0x81, 0x28])?;
        self.send(false, &[0x2f])?;
        self.frame(&[0; DISPLAY_BYTES], 255)?;
        for command in [0xa6, 0xaf, 0x40] {
            self.send(false, &[command])?;
        }
        self.frame(&waiting::render().bytes, 255)
    }

    pub fn frame(&mut self, frame: &[u8; DISPLAY_BYTES], mask: u8) -> Result<(), Fault> {
        for (index, page) in frame.chunks_exact(WIDTH).enumerate() {
            if mask & (1 << index) == 0 {
                continue;
            }
            self.send(false, &[0xb0 + index as u8])?;
            self.send(false, &[0x10, 4])?;
            self.send(true, page)?;
        }
        Ok(())
    }

    fn wait(&mut self, mask: u32, value: u32, error: Fault) -> Result<(), Fault> {
        for _ in 0..1024 {
            self.polls += 1;
            self.last_status = read(SPI + 8);
            if self.last_status & mask == value {
                return Ok(());
            }
        }
        Err(error)
    }
    fn send(&mut self, data: bool, bytes: &[u8]) -> Result<(), Fault> {
        pin(DC, data);
        pin(CS, false);
        let result = self.clock_bytes(bytes);
        pin(CS, true);
        pin(DC, false);
        result?;
        self.transactions += 1;
        Ok(())
    }

    fn transfer(&mut self, bytes: &[u8]) -> Result<(), Fault> {
        for byte in bytes {
            self.wait(TXE, TXE, Fault::Transmit)?;
            // SAFETY: byte access to the SPI data register prevents packing.
            unsafe { write_volatile((SPI + 12) as *mut u8, *byte) };
            self.wait(RXNE, RXNE, Fault::Receive)?;
            // SAFETY: consume one received byte per transmission to avoid OVR.
            unsafe {
                let _ = read_volatile((SPI + 12) as *const u8);
            };
            self.bytes += 1;
        }
        self.wait(BUSY, 0, Fault::Busy)
    }

    #[cfg(fast_refresh)]
    pub fn refresh(
        &mut self,
        pixels: &[u8; DISPLAY_BYTES],
        mask: u8,
        spans: [(u8, u8); 8],
    ) -> Result<(), Fault> {
        // Consume the capture FIFO before the first page and between pages.
        // The USB ACK still means the last byte is physically off the SPI bus.
        for (page, (start, end)) in spans.into_iter().enumerate() {
            if mask & (1 << page) == 0 || start == end {
                continue;
            }
            crate::performance::service();
            let column = 4 + start;
            self.send(false, &[0xb0 + page as u8])?;
            self.send(false, &[0x10 | (column >> 4), column & 15])?;
            let offset = page * WIDTH;
            self.send_span(
                true,
                &pixels[offset + start as usize..offset + end as usize],
            )?;
        }
        crate::performance::service();
        Ok(())
    }
}

impl Panel {
    #[inline(always)]
    fn clock_bytes(&mut self, bytes: &[u8]) -> Result<(), Fault> {
        #[cfg(streaming_midi)]
        if bytes.len() >= 8 {
            return self.clock_pixels(bytes);
        }
        self.transfer(bytes)
    }

    /// Keep byte counters and diagnostic writes out of the pixel loop.
    /// Slow or stalled SPI still uses the bounded waits, and every write
    /// has a matching read before we advance to the next pixel column.
    #[cfg(streaming_midi)]
    fn clock_pixels(&mut self, bytes: &[u8]) -> Result<(), Fault> {
        for &byte in bytes {
            if read(SPI + 8) & TXE == 0 {
                self.wait(TXE, TXE, Fault::Transmit)?;
            }
            // SAFETY: SPI1 is configured for single-byte frames.
            unsafe { write_volatile((SPI + 12) as *mut u8, byte) };
            if read(SPI + 8) & RXNE == 0 {
                self.wait(RXNE, RXNE, Fault::Receive)?;
            }
            // SAFETY: RXNE confirms one byte is available.
            unsafe {
                let _ = read_volatile((SPI + 12) as *const u8);
            }
        }
        self.bytes += bytes.len() as u16;
        self.wait(BUSY, 0, Fault::Busy)
    }
}

#[cfg(display_dma)]
mod pixel_dma;

#[cfg(fast_refresh)]
impl Panel {
    #[inline(always)]
    fn send_span(&mut self, data: bool, bytes: &[u8]) -> Result<(), Fault> {
        #[cfg(display_dma)]
        if bytes.len() >= pixel_dma::MIN_SPAN && pixel_dma::available() {
            return pixel_dma::send(self, bytes);
        }
        self.send(data, bytes)
    }
}
