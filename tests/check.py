"""Audit the x64 EFI image directly, including negative test cases."""
from pathlib import Path
from struct import unpack_from
import sys


def audit(data):
    pe = unpack_from("<I", data, 60)[0]
    opt = pe + 24
    if data[:2] != b"MZ" or data[pe:pe+4] != b"PE\0\0":
        raise ValueError("invalid signature")
    machine, count, timestamp = unpack_from("<HHI", data, pe+4)
    if machine != 0x8664 or timestamp or not count:
        raise ValueError("wrong machine, timestamp or section count")
    if unpack_from("<H", data, opt)[0] != 0x20b or unpack_from("<H", data, opt+68)[0] != 10:
        raise ValueError("expected PE32+ EFI application")
    if unpack_from("<I", data, opt+108)[0] != 16:
        raise ValueError("unexpected data directory count")
    for i in (1, 12, 13):
        if unpack_from("<Q", data, opt+112+8*i)[0]:
            raise ValueError("unexpected imports")
    if not all(unpack_from("<II", data, opt+112+8*5)):
        raise ValueError("missing relocations")
    entry = unpack_from("<I", data, opt+16)[0]
    table = opt + unpack_from("<H", data, pe+20)[0]
    executable = False
    for i in range(count):
        section = table + 40*i
        size, addr, raw, start = unpack_from("<IIII", data, section+8)
        flags = unpack_from("<I", data, section+36)[0]
        if start+raw > len(data):
            raise ValueError("truncated section")
        if flags & 0x20000000:
            if flags & 0x80000000:
                raise ValueError("writable executable section")
            executable |= addr <= entry < addr + min(size, raw)
    if not executable:
        raise ValueError("invalid entry point")
    return opt


image = Path(sys.argv[1]).read_bytes()
optional = audit(image)
for offset in (0, optional-20, optional+68, optional+120, optional+208, optional+216):
    bad = bytearray(image)
    bad[offset] ^= 1
    try:
        audit(bad)
    except ValueError:
        continue
    raise SystemExit(f"missed corruption at {offset}")
print(f"SlopBoot: PASS, {len(image)} bytes, x64 EFI application, no imports, six negative checks")
