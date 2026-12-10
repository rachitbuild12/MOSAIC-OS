# MOSAIC OS — Development Guide

## 1. Pinned Toolchain & Dependencies

To guarantee reproducible builds across all 4 developers on a single 8 GB RAM laptop:

- **Rust Toolchain:** Pinned in `rust-toolchain.toml` (Rust `stable`, with components `rust-src` and `llvm-tools`, and target `x86_64-unknown-none`).
- **Linker:** `rust-lld` (bundled with `rustup` / `x86_64-unknown-none` target) using `boot/linker.ld` to produce an ELF64 higher-half kernel.
- **Bootloader:** Limine (`v8.x-binary` official release binaries), paired with the pinned `limine` crate in `Cargo.lock`.
- **ISO Builder:** `xorriso` (generates hybrid BIOS + UEFI bootable `mosaic-os.iso`).
- **Emulator:** `qemu-system-x86_64`.

---

## 2. Resource Discipline (8 GB RAM Laptop)

1. **Never run multiple large Cargo builds simultaneously.**
2. **Coordinate QEMU runs** — only one QEMU instance at a time.
3. **Default QEMU allocation:** `512 MB` RAM and `1` vCPU (`-m 512M -smp 1`). Increase only after verifying stability.
4. **No Docker or cloud builds** — everything builds and boots locally.
5. **Keep `main` buildable and bootable at all times.** Tag or preserve one known-good bootable ISO before risky refactors.

---

## 3. Building & Booting

```powershell
# 1. Build kernel + stage Limine ISO
./tools/build.ps1

# 2. Boot ISO in QEMU (512 MB RAM, 1 vCPU, serial on stdio)
./tools/run-qemu.ps1
```

> **Note:** Always boot the Limine ISO (`-cdrom target/mosaic-os.iso`). Do **not** pass `-kernel` to `qemu-system-x86_64` because Limine's boot protocol requires booting via the Limine bootloader stage.
