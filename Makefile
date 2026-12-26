BUILD ?= build
RUSTC ?= rustc
PYTHON ?= python3
FLAGS := --edition 2021 --target x86_64-unknown-uefi -D warnings \
         -C opt-level=z -C codegen-units=1 -C lto=fat -C panic=abort \
         -C overflow-checks=on -C strip=symbols -C link-arg=/timestamp:0 -C link-arg=/debug:none \
         --remap-path-prefix="$(CURDIR)"=.
EFI := $(BUILD)/BOOTX64.EFI

.PHONY: all check
all: $(EFI)

$(EFI): boot.rs efi.rs menu.rs Makefile
	@mkdir -p $(@D)
	$(RUSTC) $(FLAGS) boot.rs -o $@

check: $(EFI)
	$(PYTHON) tests/check.py $(EFI)

OVMF ?= /usr/share/edk2/x64/OVMF.4m.fd
.PHONY: firmware-test
firmware-test: check
	$(PYTHON) tests/firmware.py $(EFI) "$(OVMF)"
