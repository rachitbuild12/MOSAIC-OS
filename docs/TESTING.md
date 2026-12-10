# MOSAIC OS — Testing & Verification

## 1. Verification Policy

**No feature may be marked complete without actual build and QEMU execution evidence.** Never invent or extrapolate test results.

---

## 2. Kernel, Boot & Memory Test Matrix

| Test | Verification Method | Expected Evidence |
| :--- | :--- | :--- |
| **Clean Build** | `cargo build --release` (or workspace build script) | Zero errors, ELF64 binary at `target/x86_64-unknown-none/...` |
| **Limine ISO** | `xorriso` hybrid ISO build | `mosaic-os.iso` boots in QEMU without bootloader errors |
| **Early Serial & Boot Info** | QEMU `-serial stdio` | `[BOOT]` logs show Limine revision, HHDM offset, kernel bases |
| **Memory Map Validation** | Kernel parses Limine memory map | Serial prints region count, usable vs reserved bytes; non-usable regions excluded |
| **Frame Allocator** | Kernel self-test allocates & frees frames | Serial logs frame allocation/deallocation round-trip without error |
| **Kernel Heap** | Kernel self-test (`alloc::vec::Vec`, `Box`) | Serial logs heap allocation & drop verification |
| **GDT & IDT + Exceptions** | Kernel diagnostic test (e.g. `int3` breakpoint) | Breakpoint handler logs register/RIP diagnostics and resumes cleanly |
| **Page Fault & Double Fault** | Diagnostic / handler verification | Page fault handler prints `CR2`, error code, and instruction pointer; IST1 configured for double fault |
| **Timer Interrupt** | PIT IRQ0 enabled with `sti` | Serial logs real monotonically increasing timer ticks |
| **Reboot** | ACPI / 8042 / triple-fault fallback reboot helper | Reliable reset verified in QEMU (`-no-reboot` exits cleanly on reset) |

---

## 3. Host Unit Tests

Pure `no_std` logic crates (such as `runtime/abi`, capability manifest parsing, and allocator math) can also be tested on the host target where applicable:

```powershell
cargo test -p mosaic_abi --target x86_64-pc-windows-msvc
```
