//! One pass over the seven-bit payload. Output remains scratch until every
//! group, unused high bit, length and checksum has been validated.
use crate::small_wire::{MAX_PACKET, MAX_SYSEX, decode};

pub fn decode_packet(wire: &[u8], output: &mut [u8]) -> Option<usize> {
    // Most input requests fit one USB packet. Keep their small reference path.
    if wire.len() <= 48 {
        return decode(wire, output);
    }
    if wire.len() > MAX_SYSEX {
        return None;
    }
    let data = wire.strip_prefix(b"\xf0\x7dRF")?.strip_suffix(&[0xf7])?;
    let (&check, groups) = data.split_last()?;
    let (blocks, tail) = groups.as_chunks::<8>();
    if tail.len() == 1 {
        return None;
    }
    let length = blocks.len() * 7 + tail.len().saturating_sub(1);
    if length > MAX_PACKET {
        return None;
    }
    let dest = output.get_mut(..length)?;
    let (whole, last) = dest.as_chunks_mut::<7>();
    let mut sum = check;
    let mut flags = check;
    for (&[high, a, b, c, d, e, f, g], target) in blocks.iter().zip(whole) {
        // Fixed group sizes eliminate per-pixel slicing and bounds checks.
        flags |= high | a | b | c | d | e | f | g;
        sum = sum
            .wrapping_add(high)
            .wrapping_add(a)
            .wrapping_add(b)
            .wrapping_add(c)
            .wrapping_add(d)
            .wrapping_add(e)
            .wrapping_add(f)
            .wrapping_add(g);
        *target = [
            a | (high << 7),
            b | ((high << 6) & 128),
            c | ((high << 5) & 128),
            d | ((high << 4) & 128),
            e | ((high << 3) & 128),
            f | ((high << 2) & 128),
            g | ((high << 1) & 128),
        ];
    }
    if let Some((&high, low)) = tail.split_first() {
        if high >> low.len() != 0 {
            return None;
        }
        sum = sum.wrapping_add(high);
        for (i, (&byte, target)) in low.iter().zip(last).enumerate() {
            sum = sum.wrapping_add(byte);
            flags |= byte;
            *target = byte | ((high >> i) << 7);
        }
    }
    (flags < 128
        && sum & 127 == 0
        && dest[..3] == *b"RF\x01"
        && length == 6 + u16::from_le_bytes([dest[4], dest[5]]) as usize)
        .then_some(length)
}
