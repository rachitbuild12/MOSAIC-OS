# Boot MOSAIC-OS-amd64.iso in QEMU on Windows (with 2 GB RAM for 8 GB host)
$IsoPath = Join-Path $PSScriptRoot "MOSAIC-OS-amd64.iso"
if (-not (Test-Path $IsoPath)) {
    Write-Error "ISO not found at $IsoPath. Build it first in WSL2 Debian using ./build-iso.sh"
    exit 1
}

& "C:\Program Files\qemu\qemu-system-x86_64.exe" `
    -cdrom $IsoPath `
    -m 2048M `
    -smp 2 `
    -netdev user,id=net0 `
    -device e1000,netdev=net0 `
    -vga std `
    -boot d
