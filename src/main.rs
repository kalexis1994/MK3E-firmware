//! Build and verify a deterministic, hardware-specific test package.
mod package;
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::{env, fs, path::Path};

const PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/native-firmware.bin"));
const VERSION: &str = env!("CARGO_PKG_VERSION");
const DATE: &str = "2026_12_21";
const APPROVED: &str = include_str!("../release.sha256");

fn build_package() -> Result<(String, Vec<u8>, String)> {
    let revision = VERSION.replace('.', "_");
    let member = format!("RackForge_61_DMA__fw{revision}_1__{DATE}.bin");
    let filename = format!("RackForge-61-DMA-{VERSION}.kle3");
    let archive = package::encode(PAYLOAD, VERSION, DATE, &member)?;
    let checksums = format!("{:x}  {filename}\n", Sha256::digest(&archive));
    Ok((filename, archive, checksums))
}

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let preview = match args.next().as_deref() {
        None => false,
        Some("--fingerprint") => true,
        _ => anyhow::bail!("Expected --fingerprint or no arguments"),
    };
    ensure!(args.next().is_none(), "Too many arguments");
    let (filename, archive, checksums) = build_package()?;
    println!(
        "ARM image: {} bytes, SHA-256 {:x}",
        PAYLOAD.len(),
        Sha256::digest(PAYLOAD)
    );
    print!("{checksums}");
    if preview {
        return Ok(());
    }
    ensure!(
        checksums.trim() == APPROVED.trim(),
        "Package differs from the reviewed release"
    );
    let output = Path::new("dist");
    fs::create_dir_all(output)?;
    let target = output.join(filename);
    fs::write(&target, &archive)?;
    ensure!(fs::read(&target)? == archive, "Package readback failed");
    fs::write(output.join("SHA256SUMS"), checksums)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_reviewed_package_and_repeats_exactly() {
        let first = build_package().unwrap();
        assert_eq!(first, build_package().unwrap());
        assert_eq!(first.2.trim(), APPROVED.trim());
    }

    #[test]
    fn changing_a_payload_byte_changes_the_release_digest() {
        let mut changed = PAYLOAD.to_vec();
        *changed.last_mut().unwrap() ^= 1;
        let member = format!(
            "RackForge_61_DMA__fw{}_1__{DATE}.bin",
            VERSION.replace('.', "_")
        );
        let bytes = package::encode(&changed, VERSION, DATE, &member).unwrap();
        assert_ne!(
            format!("{:x}", Sha256::digest(bytes)),
            APPROVED.split_whitespace().next().unwrap()
        );
    }
}
