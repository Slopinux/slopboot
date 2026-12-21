BUILD ?= build
CLANG ?= clang
LINK ?= lld-link
PYTHON ?= python3
FLAGS := --target=x86_64-pc-windows-msvc -std=c17 -Oz -Wall -Wextra -Werror \
         -ffreestanding -fno-builtin -nostdinc -fno-stack-protector -mno-red-zone
OBJS := $(addprefix $(BUILD)/,boot.obj menu.obj)
EFI := $(BUILD)/BOOTX64.EFI

.PHONY: all check
all: $(EFI)

$(BUILD)/%.obj: %.c efi.h Makefile
	@mkdir -p $(@D)
	$(CLANG) $(FLAGS) -c $< -o $@

$(EFI): $(OBJS) Makefile
	$(LINK) /machine:x64 /subsystem:efi_application /entry:efi_main /nodefaultlib \
	    /timestamp:0 /out:$@ $(OBJS)

check: $(EFI)
	$(PYTHON) tests/check.py $(EFI)

OVMF ?= /usr/share/edk2/x64/OVMF.4m.fd
.PHONY: firmware-test
firmware-test: check
	$(PYTHON) tests/firmware.py $(EFI) "$(OVMF)"
