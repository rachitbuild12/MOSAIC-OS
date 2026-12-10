# MOSAIC OS

Native Rust browser engine and system utilities for **MOSAIC OS**.

## Workspace Crates
- `mosaic-browser/` — Original native Rust HTML/CSS browser engine with sandboxed VFS, 32-bit ARGB framebuffer, bitmap font, native BMP decoder, and persistent bookmarks/history.
- `mosaic-apps/` — Native system utilities (**Files**, **Terminal**, **Settings**, **System Monitor**, **Notifications**, **Slides**) built on a shared framebuffer UI toolkit, sandboxed VFS, service/capability registry, and kernel telemetry APIs.

## Build & Test
```powershell
cargo test --workspace
```

## Run
```powershell
cargo run -p mosaic-browser
cargo run -p mosaic-apps
```
