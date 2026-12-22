//! Check the laboratory linker contract, independently of section-based objcopy.
//! Only the project's little-endian ARM ELF32 executable layout is supported.
const APP: usize = 0x0800_7800;
const LIMIT: usize = 0x0803_7000;
const RAM: std::ops::Range<usize> = 0x2000_0004..0x2002_4000;

fn word(data: &[u8], at: usize) -> usize {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize
}

pub fn verify(elf: &[u8], flat: &[u8]) -> Result<usize, &'static str> {
    if elf.len() < 52
        || !elf.starts_with(b"\x7fELF\x01\x01\x01")
        || word(elf, 16) != 0x0028_0002
        || !(192..=LIMIT - APP).contains(&flat.len())
    {
        return Err("Expected a bounded ARM ELF32 application");
    }
    let start = word(elf, 28);
    let size = word(elf, 42) & 0xffff;
    let count = word(elf, 44) & 0xffff;
    if start < 52
        || size != 32
        || count == 0
        || start > elf.len()
        || count > (elf.len() - start) / size
    {
        return Err("Invalid program header table");
    }
    let table_end = start + count * size;
    let mut loaded = 0;
    let mut segments = 0;
    let mut ram_end = RAM.start;
    let mut executable_entry = false;
    let entry = word(elf, 24);
    if entry != word(flat, 4) || entry & 1 == 0 {
        return Err("ELF entry differs from Thumb reset vector");
    }
    for header in elf[start..table_end].chunks_exact(size) {
        if word(header, 0) != 1 {
            continue;
        } // PT_LOAD
        let offset = word(header, 4);
        let vma = word(header, 8);
        let lma = word(header, 12);
        let bytes = word(header, 16);
        let mem = word(header, 20);
        let flags = word(header, 24);
        if mem == 0 || mem < bytes {
            return Err("Invalid segment size");
        }
        if RAM.contains(&vma) {
            if vma < ram_end || mem > RAM.end - vma || flags != 6 {
                return Err("Invalid writable RAM range");
            }
            ram_end = vma + mem;
            if bytes == 0 {
                if lma != vma {
                    return Err("Zero-fill outside RAM");
                }
                continue;
            }
        } else if vma != lma || !matches!(flags, 4 | 5) {
            return Err("Unexpected virtual address or flash permissions");
        }
        // The initialized RAM segment also occupies flash at its physical address.
        if lma != APP + loaded || mem != bytes || bytes > flat.len() - loaded {
            return Err("Load outside contiguous application image");
        }
        if offset < table_end
            || offset > elf.len()
            || bytes > elf.len() - offset
            || elf[offset..offset + bytes] != flat[loaded..loaded + bytes]
        {
            return Err("ELF and flat application differ");
        }
        if flags == 5 && (vma..vma + mem).contains(&(entry & !1)) {
            executable_entry = true;
        }
        segments += 1;
        loaded += bytes;
    }
    if loaded != flat.len() || !executable_entry {
        return Err("Incomplete application or reset outside executable segment");
    }
    Ok(segments)
}
