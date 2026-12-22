//! Cross-compile the board image separately from the host-side package tool.
#[path = "build_support/elf.rs"]
mod elf;
#[path = "build_support/native_image.rs"]
mod native_image;
#[path = "build_support/small_profile.rs"]
mod small_profile;

use small_profile::SmallProfile;
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    for path in [
        "native-firmware",
        "custom-firmware",
        "startup-probe",
        "build_support",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let executable = out.join("native-firmware.elf");
    let binary = out.join("native-firmware.bin");
    native_image::compile(
        ".",
        &executable,
        SmallProfile::parse(Some("dma")).unwrap(),
        true,
        false,
    );
    let sysroot = Command::new(env::var_os("RUSTC").unwrap())
        .args(["--print", "sysroot"])
        .output()
        .unwrap();
    assert!(sysroot.status.success());
    let objcopy = PathBuf::from(String::from_utf8(sysroot.stdout).unwrap().trim())
        .join("lib/rustlib")
        .join(env::var_os("HOST").unwrap())
        .join("bin/llvm-objcopy");
    let status = Command::new(objcopy)
        .args(["-O", "binary"])
        .arg(&executable)
        .arg(&binary)
        .status()
        .expect("Install llvm-tools-preview for the pinned Rust toolchain");
    assert!(status.success(), "Could not extract ARM load image");
    let segments = elf::verify(&fs::read(executable).unwrap(), &fs::read(binary).unwrap())
        .expect("Invalid ARM load image");
    assert_eq!(segments, 3, "Unexpected flash segment count");
}
