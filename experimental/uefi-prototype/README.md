# Experimental UEFI Prototype (Archived)

This directory preserves the earlier bare-metal `x86_64-unknown-uefi` prototype of MOSAIC OS:
- `mosaic-uefi/` — `no_std` UEFI kernel with GOP 32-bit framebuffer, COM1 serial logging, memory map validation, and Network Guard self-test.
- `tools/mkdisk/` — Pure-Rust MBR + FAT32 EFI System Partition image builder.
- `scripts/build-and-vbox.ps1` — PowerShell script to build the UEFI `.img`/`.vdi` and register a VirtualBox VM.

MOSAIC OS has transitioned to a **Debian Stable + MATE** cybersecurity distribution (see `debian-live/`), while keeping this prototype intact for reference.
