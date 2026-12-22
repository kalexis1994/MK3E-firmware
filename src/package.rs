//! Offline container writer for the 61-key model. No vendor image or USB access.
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::io::{Cursor, Read, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

const HEADER_SIZE: usize = 64;
const APPLICATION_START: u32 = 0x0800_7800;

pub fn encode(payload: &[u8], version: &str, date: &str, name: &str) -> Result<Vec<u8>> {
    ensure!(
        (192..=128 * 1024).contains(&payload.len()) && payload.len().is_multiple_of(8),
        "Invalid application size"
    );
    ensure!(
        name.ends_with(".bin")
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
        "Invalid image filename"
    );
    let mut header = [0u8; HEADER_SIZE];
    header[..6].copy_from_slice(&[0x75, 0x1c, 0x8c, 2, 0, 0]);
    header[6..10].copy_from_slice(&u32::try_from(payload.len())?.to_le_bytes());
    header[11] = 1;
    header[12..16].copy_from_slice(&APPLICATION_START.to_le_bytes());
    header[16..20].copy_from_slice(&0x0803fff7u32.to_le_bytes());
    let sum = |bytes: &[u8]| bytes.iter().copied().fold(0u8, u8::wrapping_sub);
    header[10] = sum(payload);
    header[63] = sum(&header[..63]);
    let manifest = json!({"version_number":version,"date":date,"vendorid":"0x1C75",
        "method":"dfu","images":[{"image_num":0,"file_name":name,"productid":"652"}]});
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    writer.start_file("info.json", options)?;
    writer.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
    writer.start_file(name, options)?;
    writer.write_all(&header)?;
    writer.write_all(payload)?;
    let archive = writer.finish()?.into_inner();
    verify_archive(&archive, &manifest, name, payload, header)?;
    Ok(archive)
}

fn verify_archive(
    archive: &[u8],
    manifest: &Value,
    name: &str,
    payload: &[u8],
    header: [u8; HEADER_SIZE],
) -> Result<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(archive))?;
    ensure!(
        zip.len() == 2
            && serde_json::from_reader::<_, Value>(zip.by_name("info.json")?)? == *manifest,
        "Unexpected manifest"
    );
    let mut member = Vec::new();
    zip.by_name(name)?.read_to_end(&mut member)?;
    verify_member(&member)?;
    let application = member.split_off(HEADER_SIZE);
    ensure!(
        application == payload && member == header,
        "Application readback mismatch"
    );
    Ok(())
}

fn verify_member(member: &[u8]) -> Result<()> {
    ensure!(member.len() >= HEADER_SIZE + 192, "Truncated member");
    let (header, application) = member.split_at(HEADER_SIZE);
    let word = |bytes: &[u8], offset: usize| {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    };
    let sum = |bytes: &[u8]| bytes.iter().copied().fold(0u8, u8::wrapping_add);
    ensure!(
        header[..6] == [0x75, 0x1c, 0x8c, 2, 0, 0]
            && header[11] == 1
            && word(header, 12) == APPLICATION_START
            && word(header, 16) == 0x0803fff7,
        "Wrong hardware or application range"
    );
    ensure!(
        word(header, 6) as usize == application.len()
            && sum(header) == 0
            && sum(application).wrapping_add(header[10]) == 0,
        "Invalid length or checksums"
    );
    let reset = word(application, 4);
    ensure!(
        word(application, 0) == 0x2002_4000
            && reset & 1 == 1
            && (APPLICATION_START + 192..APPLICATION_START + application.len() as u32)
                .contains(&(reset & !1)),
        "Invalid stack or reset vector"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_truncation_invalid_vectors_and_unsafe_names() {
        for payload in [
            vec![],
            vec![0; 191],
            vec![0; 192],
            vec![0; 193],
            vec![0; 131080],
        ] {
            assert!(encode(&payload, "0.0.17", "2026_12_21", "test.bin").is_err());
        }
        assert!(encode(&[0; 200], "0.0.17", "2026_12_21", "../test.bin").is_err());
    }
}
