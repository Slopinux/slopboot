"""Exercise the actual PE executable under OVMF, without a guest OS."""
import os
from pathlib import Path
import select
import shutil
import subprocess
import sys
import tempfile
import time

efi = Path(sys.argv[1]).resolve()
accel = os.getenv("QEMU_ACCEL", "kvm:tcg")


def check(label, config, expected, empty=False):
    with tempfile.TemporaryDirectory(dir=efi.parent) as tmp:
        root = Path(tmp)
        (root / "EFI/BOOT").mkdir(parents=True)
        shutil.copyfile(efi, root / "EFI/BOOT/BOOTX64.EFI")
        if config is not None:
            (root / "slopboot.conf").write_bytes(config)
        if empty:
            (root / "initrd.gz").touch()
        args = ["qemu-system-x86_64", "-machine", f"accel={accel}", "-m", "512",
                "-bios", sys.argv[2], "-display", "none", "-serial", "stdio",
                "-monitor", "none", "-nic", "none", "-no-reboot",
                "-drive", f"format=raw,if=virtio,readonly=on,file=fat:ro:{root}"]
        end = time.monotonic() + 60
        output = b""
        with subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT) as proc:
            try:
                while expected not in output:
                    left = end - time.monotonic()
                    if left <= 0 or not select.select([proc.stdout], [], [], left)[0]:
                        raise TimeoutError(label, output[-500:])
                    data = os.read(proc.stdout.fileno(), 4096)
                    if not data:
                        raise RuntimeError(label, output[-500:])
                    output = (output + data)[-8192:]
            finally:
                proc.kill()
        print(f"PASS: {label}", flush=True)


bad = b"SlopBoot: failed at \\slopboot.conf (0x8000000000000002)"
check("missing config", None, b"SlopBoot: failed at \\slopboot.conf (0x800000000000000E)")
check("unknown mode", b"Test\n2\nquiet\n", bad)
check("embedded null", b"Test\n1\nquiet\0bad\n", bad)
check("oversized config", b"Test\n1\n" + b"x"*2048 + b"\n", bad)
check("missing initrd", b"Test\n1\nquiet\n", b"SlopBoot: failed at \\initrd.gz (0x800000000000000E)")
check("Live requires initrd", b"Test\nL\nquiet\n", b"SlopBoot: failed at \\initrd.gz (0x800000000000000E)")
check("empty initrd", b"Test\n1\nquiet\n", b"SlopBoot: failed at \\initrd.gz (0x8000000000000007)", True)
check("missing kernel", b"Test\n0\nquiet\n", b"SlopBoot: failed at \\vmlinuz")
