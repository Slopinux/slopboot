# SlopBoot

Small x86-64 UEFI bootloader for [Slopinux](https://github.com/Slopinux/slopinux).
It loads one Linux EFI stub kernel from the same EFI System Partition (ESP),
with an optional initramfs. Freestanding Rust (`no_std`, no crates), original
EFI declarations, no UEFI SDK. Only the toolchain's `core` and
`compiler_builtins` are linked. The firmware supplies filesystem and image
services. Linux handles the final transition out of UEFI boot services.

## Build and test

```sh
make check
make firmware-test OVMF=/usr/share/edk2/x64/OVMF.4m.fd
```

`make` needs stable Rust 1.96.0 or newer with the UEFI target:
`rustup target add x86_64-unknown-uefi`. The target selects the calling
convention and PE/COFF format required by UEFI, and links with the `rust-lld`
that comes with the toolchain. `RUSTC=` selects another compiler. Cargo is
not used.
`make check` uses Python 3 to verify the resulting `build/BOOTX64.EFI`,
including machine, subsystem, entry point, imports, relocations and section
permissions. `make firmware-test` adds eight error cases using QEMU x86-64
and OVMF. Set `QEMU_ACCEL=tcg` to force software emulation. Successful
end-to-end boots are tested by `make run-test-live` and `make run-test-stage10`
in the Slopinux repository.

## ESP layout

| File | Purpose |
|---|---|
| `/EFI/BOOT/BOOTX64.EFI` | SlopBoot at the removable-media fallback path |
| `/slopboot.conf` | Three LF-terminated ASCII lines, example below |
| `/vmlinuz` | x86-64 kernel built with `CONFIG_EFI_STUB=y` |
| `/initrd.gz` | Required in modes `1` and `L`; 1 byte to 512 MiB |

```text
Slopinux Live
L
console=tty0 quiet panic=1
```

Line one is the menu title (1–63 printable characters). Line two is `1`
to expose `/initrd.gz` through the Linux initrd media device path and UEFI
`LoadFile2`, `L` for the same initramfs with the Slopinux Live session
menu, or `0` to boot without an initramfs. Line three contains the kernel
command line (1–2000 printable characters). Total limit: 2048 bytes.
Use a modern Linux EFI stub supporting the initrd media device path.
In mode `0`, supply the appropriate root and init arguments and build
all necessary storage and filesystem drivers into the kernel.

Live mode offers **G** for `slop.live=graphical` and **T** for
`slop.live=text`. Enter, V or an eight-second timeout select text.
The initramfs is responsible for interpreting this option; leave it out
of the configured command line.

Modes `0` and `1` start Linux automatically after two seconds. **Enter** starts
immediately, **V** appends `loglevel=7`, and **Esc** returns control to
firmware. A GOP display gets a pixel logo; the menu uses UEFI text output.
Errors show the failed step and EFI status.

## Limits

Experimental, tested on OVMF. Use trusted media with Secure Boot off.
The loader does not authenticate the configuration or initramfs. No legacy
BIOS, network boot, disk scanning or boot-entry management. The build
does not write to NVRAM or install anything onto a host ESP.

References: UEFI 2.10 (system table, boot services, loaded image, device
path, file, console, graphics and LoadFile2 protocols), Linux EFI stub
documentation and PE/COFF. License: MIT.
