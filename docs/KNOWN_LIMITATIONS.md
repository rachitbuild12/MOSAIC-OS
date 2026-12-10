# MOSAIC OS — Known Limitations

This document records deliberate scope boundaries and technical honesty commitments:

1. **Single Monolithic Kernel Space (Ring 0):**
   Kernel, drivers, runtime services, desktop, and native apps all run in Ring 0. There is no Ring-3 user-space isolation, no independent user processes, and no hardware-enforced memory protection between apps.

2. **Capability System is Logical, Not a Hardware Sandbox:**
   `capabilities/` implements a restricted declarative interpreter and logical permission gate at `runtime/abi` boundaries. It does not prevent arbitrary unsafe Rust or direct memory corruption inside the monolithic binary.

3. **Cooperative Task Foundation Only:**
   Any task/executor foundation is strictly cooperative (`Poll`-based). Preemptive multitasking is **not** claimed because full register context switching and per-task kernel stacks are not implemented in the initial kernel milestone.

4. **No Modern Browser, HTTPS, JavaScript, or Full Networking:**
   `apps/browser` and networking are not claimed unless a real TCP/IP + HTTP + parser stack is implemented and verified.

5. **No Fake Metrics or Storage:**
   `apps/system-monitor` and `storage/` must report real kernel counters and real VFS/block state—never hardcoded or simulated numbers.
