# MOSAIC OS — Team Ownership

4 developers, ~2–4 hours/day over 20 days + 36-hour hackathon.

| Role | Owned Directories | Primary Responsibilities |
| :--- | :--- | :--- |
| **1. Chief Systems Architect & Integration Lead** | `docs/`, `tools/`, `runtime/abi/`, `tests/` | Architecture, shared APIs, toolchain pinning, Limine ISO & QEMU pipeline, keeping `main` green |
| **2. Kernel, Boot & Memory Engineer** | `boot/`, `kernel/` | Limine entry, serial diagnostics, GDT/IDT/exceptions, physical frame allocator, paging foundations, heap, timer IRQ, cooperative task foundation |
| **3. Drivers, Storage & Runtime Engineer** | `drivers/`, `storage/`, `runtime/`, `capabilities/` | PS/2 keyboard/mouse, framebuffer driver, VFS & block device, service registry, bounded IPC, declarative capability interpreter |
| **4. Desktop, UI & Applications Engineer** | `desktop/`, `ui/`, `apps/*` | Window manager, compositor, widgets, native apps (`writer`, `sheets`, `slides`, `browser`, `files`, `terminal`, `settings`, `system-monitor`, `capability-manager`) |

### Coordination Rules
- Cross-module changes must update `docs/API/INTERFACES.md` and `runtime/abi` first.
- All PRs/commits to `main` must pass the build and QEMU boot smoke check.
