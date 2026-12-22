//! One USB MIDI 1.0 cable on EP2. SysTick owns key scanning and the TX queue.
//! IRQ8 and SysTick have the same priority in the lab and never nest.
use crate::panel::{read, write};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

const EP: usize = 0x4000_5c08;
const PMA: usize = 0x4000_9800;
const TX: usize = 0x140;
const RX: usize = 0x180;
const RX_BUFFER: u32 = 0x8400_0000 | RX as u32;
static ENABLED: AtomicBool = AtomicBool::new(false);
static RESET: AtomicBool = AtomicBool::new(true);
static BUSY: AtomicBool = AtomicBool::new(false);

pub fn configure(enabled: bool) {
    ENABLED.store(enabled, Relaxed);
    RESET.store(true, Relaxed);
    BUSY.store(false, Relaxed);
    crate::lights::clear_pads();
    write(PMA + 16, TX as u32);
    write(PMA + 20, RX_BUFFER);
    write(
        EP,
        2 | ((read(EP) ^ if enabled { 0x3020 } else { 0 }) & 0x7070),
    );
}

pub fn complete() {
    let ep = read(EP);
    if !ENABLED.load(Relaxed) {
        configure(false);
        return;
    }
    if ep & 0x8000 != 0 {
        let length = ((read(PMA + 20) >> 16) & 1023) as usize;
        if length <= 64 && length % 4 == 0 {
            for i in (0..length).step_by(4) {
                crate::lights::feedback(read(PMA + RX + i).to_le_bytes());
            }
        }
        write(PMA + 20, RX_BUFFER);
    }
    if ep & 0x80 != 0 {
        write(PMA + 16, TX as u32);
        BUSY.store(false, Relaxed);
    }
    let target = if BUSY.load(Relaxed) { 0x3030 } else { 0x3020 };
    write(EP, 2 | ((ep ^ target) & 0x3030));
}

// Build 746 reference samples at contact intervals in simulated milliseconds.
// White and black keys have distinct response curves.
const fn curve(c: usize) -> [u8; 101] {
    const SAMPLES: [[u16; 3]; 15] = [
        [1, 127, 127],
        [2, 127, 123],
        [4, 115, 100],
        [6, 100, 91],
        [8, 94, 82],
        [10, 88, 74],
        [12, 82, 65],
        [15, 74, 52],
        [20, 59, 36],
        [25, 45, 33],
        [30, 36, 30],
        [40, 32, 23],
        [50, 28, 17],
        [70, 19, 12],
        [100, 13, 8],
    ];
    let mut table = [127; 101];
    let mut idx = 1;
    while idx < SAMPLES.len() {
        let a = SAMPLES[idx - 1];
        let b = SAMPLES[idx];
        let mut t = a[0];
        while t <= b[0] {
            table[t as usize] = (a[c] - (a[c] - b[c]) * (t - a[0]) / (b[0] - a[0])) as u8;
            t += 1;
        }
        idx += 1;
    }
    table
}

pub(crate) fn velocity(key: usize, elapsed: u32) -> u8 {
    const WHITE: [u8; 101] = curve(1);
    const BLACK: [u8; 101] = curve(2);
    const IS_BLACK: [bool; 61] = {
        let mut flags = [false; 61];
        let mut i = 0;
        while i < 61 {
            flags[i] = matches!(i % 12, 1 | 3 | 6 | 8 | 10);
            i += 1;
        }
        flags
    };
    let t = elapsed.min(100) as usize;
    if IS_BLACK[key] { BLACK[t] } else { WHITE[t] }
}

struct Keyboard {
    phase: [u8; 61],
    start: [u32; 61],
    queue: [u32; 128],
    head: usize,
    used: usize,
}

static mut KEYS: Keyboard = Keyboard {
    phase: [0; 61],
    start: [0; 61],
    queue: [0; 128],
    head: 0,
    used: 0,
};

impl Keyboard {
    fn send(&mut self, packet: [u8; 4]) {
        if self.used == self.queue.len() {
            // Saturation can lose releases. Silence channel 1 and suppress
            // held keys until both contacts have opened again.
            self.phase.fill(3);
            self.head = 0;
            self.used = 1;
            self.queue[0] = u32::from_le_bytes([11, 0xb0, 123, 0]);
            return;
        }
        self.queue[(self.head + self.used) & 127] = u32::from_le_bytes(packet);
        self.used += 1;
    }

    fn scan(&mut self, now: u32) {
        let rows = crate::inputs::contacts();
        static ROW: [u8; 8] = [4, 2, 0, 12, 10, 8, 6, 14];
        static MASK: [u16; 8] = [256, 64, 32, 16, 8, 4, 2, 1];
        for key in 0..61 {
            let row = ROW[key / 8] as usize;
            let bit = MASK[key % 8];
            let first = rows[row] & bit != 0;
            let second = rows[row + 1] & bit != 0;
            let note = 36 + key as u8;
            match (self.phase[key], first, second) {
                (0, true, false) => {
                    self.start[key] = now;
                    self.phase[key] = 1;
                }
                (0, true, true) | (1, true, true) => {
                    let dt = if self.phase[key] == 0 {
                        1
                    } else {
                        now.wrapping_sub(self.start[key])
                    };
                    self.phase[key] = 2;
                    self.send([9, 0x90, note, velocity(key, dt)]);
                }
                (2, false, false) => {
                    self.phase[key] = 0;
                    self.send([8, 0x80, note, 0]);
                }
                (_, false, false) => self.phase[key] = 0,
                (0, false, true) => self.phase[key] = 3,
                _ => {}
            }
        }
    }
    fn flush(&mut self) {
        if self.used == 0 || BUSY.load(Relaxed) {
            return;
        }
        let n = self.used.min(16);
        for i in 0..n {
            write(PMA + TX + i * 4, self.queue[self.head]);
            self.head = (self.head + 1) & 127;
        }
        self.used -= n;
        write(PMA + 16, TX as u32 | ((n as u32 * 4) << 16));
        BUSY.store(true, Relaxed);
        // Preserve pending completions and leave OUT status untouched.
        write(EP, 0x8082 | ((read(EP) ^ 0x30) & 0x30));
    }
}

pub fn tick(now: u32) {
    if !ENABLED.load(Relaxed) {
        return;
    }
    // SAFETY: SysTick is the only owner of KEYS and cannot reenter itself.
    let keys = unsafe { &mut *(&raw mut KEYS) };
    if RESET.load(Relaxed) {
        keys.phase.fill(3);
        keys.used = 0;
        keys.head = 0;
        RESET.store(false, Relaxed);
    }
    keys.scan(now);
    keys.flush();
}
