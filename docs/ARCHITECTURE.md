# MOSAIC OS — System Architecture

> **"Your system. Your rules. Your capabilities."**

## 1. Executive Summary

MOSAIC OS is an independent, `no_std` x86-64 operating system written in Rust, booted via the **Limine boot protocol** as an ELF64 kernel, and tested on **QEMU**.

The defining architectural goal of MOSAIC OS is **inspectable, modular system capabilities**: users can inspect, install, configure, enable, disable, replace, and remove declarative capabilities at runtime without rebuilding the kernel.

### Architectural Honesty

MOSAIC OS is built by a 4-person team on a single 8 GB RAM development laptop within a 20-day preparation window and a 36-hour hackathon. Accordingly, the architecture makes explicit, honest engineering trade-offs:

- **Single Monolithic Address Space (Ring 0):** Kernel, drivers, runtime services, desktop compositor, and native applications execute in a single monolithic `no_std` kernel environment. There is **no Ring-3 user/kernel privilege separation**, no independent user-space processes, and no hardware-enforced process sandboxing.
- **Logical Capability Enforcement:** The capability subsystem (`capabilities/` + `runtime/`) is a **restricted declarative interpreter with logical permission checks**, not a hardware-isolated sandbox.
- **No Unimplemented Claims:** Networking, HTTPS, JavaScript, and full hardware acceleration are out of scope unless explicitly implemented and verified.

---

## 2. High-Level Layering

```
+-----------------------------------------------------------------------+
|                       Applications (apps/*)                           |
|  writer | sheets | slides | browser | files | terminal | settings     |
|  system-monitor | capability-manager                                  |
+-----------------------------------------------------------------------+
|                  Desktop & UI (desktop/, ui/)                         |
|  Window Manager | Compositor | Widget Toolkit | Event Dispatch        |
+-----------------------------------------------------------------------+
|         Capability & Runtime Layer (capabilities/, runtime/)          |
|  Capability Registry | Declarative Interpreter | Service Registry     |
|  Bounded IPC | Cooperative Task Foundation                            |
+-----------------------------------------------------------------------+
|              Drivers & Storage (drivers/, storage/)                   |
|  Serial (COM1) | PS/2 & Input | PIT/APIC Timer | Framebuffer | VFS    |
+-----------------------------------------------------------------------+
|                    Core Kernel (kernel/, boot/)                       |
|  Limine Entry | Boot Info Validation | GDT/IDT/Exceptions             |
|  Physical Frame Allocator | Paging Foundations | Kernel Heap          |
+-----------------------------------------------------------------------+
|                Hardware / QEMU (x86-64, 512 MB RAM, 1 vCPU)           |
+-----------------------------------------------------------------------+
```

---

## 3. Repository & Module Boundaries

| Directory | Responsibility | Must NOT Contain |
| :--- | :--- | :--- |
| `boot/` | Limine configuration (`limine.conf`), linker script (`linker.ld`), ISO staging rules | Kernel logic or drivers |
| `kernel/` | Entry point (`_start`), Limine requests, GDT, IDT, exceptions, physical/virtual/heap memory, serial diagnostics, cooperative task foundation | UI widgets, app logic, VFS policy |
| `drivers/` | Hardware abstractions: serial, PIC/APIC timer, PS/2 keyboard/mouse, linear framebuffer, block device traits | Application business logic |
| `runtime/` | Shared ABI contracts (`runtime/abi`), service registry, bounded IPC channels, cooperative executor | Direct hardware port I/O |
| `storage/` | VFS trait & mount table, in-memory/ramdisk FS, block device adapter | UI or app-specific formatting |
| `desktop/` | Window manager, z-order compositor, focus & pointer routing | Direct hardware port I/O |
| `ui/` | Retained/immediate-mode widget primitives, layout, dirty-rect helpers | Direct framebuffer MMIO outside `Framebuffer` trait |
| `apps/*` | Native apps (`writer`, `sheets`, `slides`, `browser`, `files`, `terminal`, `settings`, `system-monitor`, `capability-manager`) | Direct hardware access; must use `runtime/abi` |
| `capabilities/` | Declarative capability manifests, parser/interpreter, permission checker | Unsafe hardware bypasses |
| `tools/` | Build scripts, Limine fetcher, ISO builder, QEMU launcher | Runtime OS code |
| `tests/` | Host unit tests (`std`) and QEMU boot/integration checks | Production kernel entrypoints |
| `docs/` | Architecture, API contracts, development guide, testing, limitations, ownership | — |

---

## 4. Boot & Memory Architecture

### 4.1 Boot Flow (Limine Protocol)
1. QEMU boots the hybrid BIOS/UEFI ISO (`mosaic-os.iso`) generated with `xorriso` and official Limine binaries.
2. Limine loads the ELF64 kernel (`x86_64-unknown-none`, higher-half virtual address) and satisfies declared Limine requests:
   - `BaseRevision` (Limine protocol revision check)
   - `HhdmRequest` (Higher-Half Direct Map offset for physical-to-virtual translation)
   - `MemoryMapRequest` (physical memory regions)
   - `FramebufferRequest` (linear framebuffer, optional/gracefully degraded to serial if absent)
   - `ExecutableAddressRequest` (kernel physical/virtual base addresses)
3. Kernel `_start`:
   - Initializes COM1 serial (`0x3F8`) immediately for early diagnostics.
   - Validates Limine base revision, HHDM, and memory map before touching heap or paging.
   - Initializes GDT (kernel code/data segments + TSS with IST1 for double-fault stack) and IDT (CPU exceptions, page fault diagnostics, double fault handler, timer IRQ).
   - Initializes physical frame allocator from `USABLE` Limine memory map entries (strictly excluding `RESERVED`, `ACPI_*`, `BAD_MEMORY`, `BOOTLOADER_RECLAIMABLE` until reclaimed, and `KERNEL_AND_MODULES`).
   - Initializes the kernel heap (`linked_list_allocator` / `LockedHeap`) mapped via HHDM.

### 4.2 Interrupt & Concurrency Rules
- **No heap allocation inside interrupt handlers.**
- **No blocking locks in interrupt context** (use lock-free atomics or IRQ-safe spinlocks where interrupts are disabled while held).
- **Cooperative Task Foundation:** Tasks yield explicitly via a `Poll`-based cooperative loop. Preemptive multitasking is not claimed without real register context switching and per-task kernel stacks.

---

## 5. Capability System Philosophy

Every optional or replaceable system feature is described by a `CapabilityManifest`:
- `id`, `name`, `version`
- `permissions`: explicit list of requested logical permissions (e.g., `ReadVfs`, `WriteVfs`, `DrawFramebuffer`, `RegisterService`, `Reboot`)
- `entrypoint` / `handler_kind`: declarative action table or registered kernel-native handler

Before any capability or app invokes a privileged `runtime/abi` service, the capability manager checks its active state (`Enabled` / `Disabled`) and its granted permissions. Disabling or replacing a capability takes effect immediately at the service registry boundary without recompiling the kernel.
