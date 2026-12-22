# MK3E firmware

Independent Rust firmware for an **Arturia KeyLab Essential 61 mk3** used
as a dedicated RackForge SMALL controller. This project is unaffiliated
with Arturia. No vendor firmware, bootloader, MIDI Control Center install,
hardware connection or emulator checkout is required to build it.

[Download experimental builds](https://github.com/kalexis1994/MK3E-firmware/releases) ·
[Emulator](https://github.com/kalexis1994/MK3E-emulator) ·
[Controller driver](https://github.com/kalexis1994/rfcontroller-arturia-keylab-essential-mk3) ·
[RackForge](https://github.com/kalexis1994/rackforge)

## Scope

This is an in-house test build for the 61-key model only. The application
uses shared [USB test ID 1209:0001](https://pid.codes/1209/0001/). It is
not unique. Do not redistribute, sell or manufacture devices with this ID.
Production deployment needs a separately assigned identity.

The firmware replaces the stock application. It scans the controls, drives
the LEDs and LCD, and exchanges SMALL frames and performance events over
USB. RackForge Desktop provides menus and plugin state. The waiting screen
is normal while disconnected. This is experimental work. Back up programs,
keep the manufacturer's recovery package available and assume recovery
may fail. Never use on another model. This repository contains no flasher.

## Reproduce the package

Install Rust with rustup. The repository pins the cross compiler, LLVM
tools and Cortex-M0+ target. CI uses the Windows MSVC host toolchain.
Run from the root of a clean checkout.

```sh
cargo test --locked
cargo run --locked
```

The host tool builds the ARM firmware with optimization level 3, checks
the linker layout, verifies the reset vector, packs the image and reads
the archive back. Only the reviewed digest in `release.sha256` can be
exported to `dist/`. Verify downloaded files together in one directory
with `sha256sum -c SHA256SUMS` or compare the SHA-256 from PowerShell
`Get-FileHash -Algorithm SHA256 *.kle3` with the published value.
The first reference is the complete 0.0.17 package tested on hardware.

## Development and releases

* `native-firmware/` contains the physical drivers, protocol and application.
* `custom-firmware/` contains shared terminal code and the virtual board guest.
* `startup-probe/` holds the shared linker script and reset assembly.
* `build_support/` defines ARM compiler flags, profiles and ELF validation.
* `src/` implements the offline release tool.

For a new candidate update the package version and build date, refresh
Cargo.lock, then run `cargo run --locked -- --fingerprint`. This only
prints the candidate hashes. Review the candidate in the emulator and
update `release.sha256` deliberately. Preserve past tags and fingerprints
in Git. Do not silently replace an existing release.

Pushes to main, pull requests and manual runs verify the build. Pushing a
new tag matching the Cargo version (for example `v0.0.17`) also publishes
a GitHub pre-release with the verified .kle3, SHA256SUMS and LICENSE. Only the tag
job can write releases. A normal push or manual run cannot publish one.

Firmware sources extracted from [the original lab revision](https://github.com/kalexis1994/MK3E-emulator/tree/fab2c4db13f94f45dd111dc4acef943e7f923b8e).

## License

This project's original code is licensed under the [GNU General Public
License, version 3 only](LICENSE) (`GPL-3.0-only`). Third-party dependencies
retain their respective licenses. This project is distributed without warranty.
