# MOSAIC OS

> **"Your system. Your rules. Your capabilities."**

MOSAIC OS is an independent `no_std` x86-64 operating system written in Rust, booted via the **Limine boot protocol**, and verified on **QEMU**.

## Quick Start

```powershell
# Build kernel + Limine ISO
./tools/build.ps1

# Boot in QEMU (512 MB RAM, 1 vCPU, COM1 serial on stdio)
./tools/run-qemu.ps1
```

## Documentation
- [Architecture](docs/ARCHITECTURE.md)
- [Shared API Contracts](docs/API/INTERFACES.md)
- [Development Guide](docs/DEVELOPMENT.md)
- [Testing & Verification](docs/TESTING.md)
- [Known Limitations](docs/KNOWN_LIMITATIONS.md)
- [Team Ownership](docs/TEAM_OWNERSHIP.md)
