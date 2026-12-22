//! Shared by the release builder and the emulator. Keep source paths relative
//! to this tree so panic metadata is identical in either checkout.
use crate::small_profile::SmallProfile;
use std::{env, path::Path, process::Command};

pub fn compile(
    root: &str,
    output: &Path,
    profile: SmallProfile,
    private_test: bool,
    display: bool,
) {
    assert!(
        profile == SmallProfile::Disabled || (private_test && !display),
        "SMALL MIDI requires the dedicated private USB build"
    );
    assert!(
        !display || private_test,
        "Display probe needs the private USB profile"
    );
    if private_test {
        println!(
            "cargo:warning=Shared 1209:0001 identity for in-house USB tests only. Not unique. Do not redistribute devices."
        );
    }
    let status = Command::new(env::var_os("RUSTC").unwrap())
        .current_dir(root)
        .args([
            "native-firmware/src/main.rs",
            "--crate-name=keylab_native",
            "--edition=2024",
            "--target=thumbv6m-none-eabi",
            "-Cpanic=abort",
        ])
        .arg(if profile >= SmallProfile::Refresh {
            "-Copt-level=3"
        } else {
            "-Copt-level=s"
        })
        .args((profile >= SmallProfile::Dma).then_some("--cfg=display_dma"))
        .args((profile >= SmallProfile::Stream).then_some("--cfg=streaming_midi"))
        .args((profile >= SmallProfile::Refresh).then_some("--cfg=fast_refresh"))
        .args(
            (profile >= SmallProfile::Velocity)
                .then_some("-Clink-arg=--defsym=RF_IMAGE_ALIGNMENT=8"),
        )
        .args(["-Clink-arg=-Tstartup-probe/memory.ld", "-Dwarnings"])
        .arg("-Clink-arg=--undefined=diagnostic_setup")
        .arg("-Clink-arg=--undefined=usb_pullup")
        .args(private_test.then_some("--cfg=private_usb_test"))
        .args(display.then_some("--cfg=bank_display"))
        .args((profile >= SmallProfile::Display).then_some("--cfg=small_midi"))
        .args((profile >= SmallProfile::Panel).then_some("--cfg=small_panel"))
        .args((profile >= SmallProfile::Surface).then_some("--cfg=full_panel"))
        .args((profile >= SmallProfile::Performance).then_some("--cfg=performance"))
        .args((profile >= SmallProfile::Velocity).then_some("--cfg=adjustable_settling"))
        .args((profile >= SmallProfile::Controls).then_some("--cfg=aux_controls"))
        .args(display.then_some("-Clink-arg=--undefined=LED_PLANES"))
        .arg("-o")
        .arg(output)
        .status()
        .expect("Start the ARM firmware compiler");
    assert!(
        status.success(),
        "Native ARM build failed. Check rustup target add thumbv6m-none-eabi"
    );
}
