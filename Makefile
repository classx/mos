# Makefile for MOS project: build bootloader and kernel

ROOT_DIR := $(CURDIR)
BOOTLOADER_DIR := $(ROOT_DIR)/bootloader
KERNEL_DIR := $(ROOT_DIR)/kernel

BOOTLOADER_TARGET := x86_64-unknown-uefi
KERNEL_TARGET := x86_64-unknown-none

RUN_DIR := $(ROOT_DIR)/run_fs
OVMF_CODE := /usr/share/OVMF/OVMF_CODE_4M.fd
OVMF_VARS := /usr/share/OVMF/OVMF_VARS_4M.fd
OVMF_VARS_COPY := $(ROOT_DIR)/OVMF_VARS_4M.copy.fd

.PHONY: all bootloader kernel clean run stage

install: all
	@echo "Installing bootloader and kernel to target directory"
	mkdir -p $(ROOT_DIR)/usb/EFI/BOOT
	cp $(BOOTLOADER_DIR)/target/$(BOOTLOADER_TARGET)/release/bootloader.efi $(ROOT_DIR)/usb/EFI/BOOT/BOOTX64.EFI
	cp $(KERNEL_DIR)/target/$(KERNEL_TARGET)/release/kernel $(ROOT_DIR)/usb/kernel.elf

all: bootloader kernel

bootloader:
	@echo "Building bootloader (target $(BOOTLOADER_TARGET))"
	cd $(BOOTLOADER_DIR) && cargo build --release --target $(BOOTLOADER_TARGET)

kernel:
	@echo "Building kernel with nightly (target $(KERNEL_TARGET))"
	cd $(KERNEL_DIR) && cargo +nightly build --release \
		-Z build-std=core,compiler_builtins \
		--target $(KERNEL_TARGET)

clean:
	@echo "Cleaning bootloader and kernel"
	cd $(BOOTLOADER_DIR) && cargo clean
	cd $(KERNEL_DIR) && cargo clean
	rm -rf $(ROOT_DIR)/usb
	rm -rf $(RUN_DIR)
	rm -f $(OVMF_VARS_COPY)

# Staging directory for QEMU fat drive


stage: install
	@echo "Staging UEFI filesystem in $(RUN_DIR)"
	mkdir -p $(RUN_DIR)/EFI/BOOT
	cp $(ROOT_DIR)/usb/EFI/BOOT/BOOTX64.EFI $(RUN_DIR)/EFI/BOOT/BOOTX64.EFI
	# Optional: place kernel payload for the bootloader to read
	cp $(ROOT_DIR)/usb/kernel.elf $(RUN_DIR)/kernel.elf
	# Prepare writable OVMF VARS copy
	cp $(OVMF_VARS) $(OVMF_VARS_COPY)

run: stage
	@echo "Launching QEMU with OVMF and staged UEFI FS"
	qemu-system-x86_64 \
		-machine q35 \
		-m 512M \
		-nographic -monitor none \
			-drive if=pflash,format=raw,readonly=on,file=$(OVMF_CODE) \
		-drive if=pflash,format=raw,file=$(OVMF_VARS_COPY) \
			-drive file=fat:rw:$(RUN_DIR),format=raw

