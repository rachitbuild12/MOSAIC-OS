#!/bin/bash
# Build MOSAIC OS Debian Stable + MATE Live ISO inside WSL2 Debian
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

echo "[MOSAIC-BUILD] Checking live-build dependencies..."
if ! command -v lb >/dev/null 2>&1; then
    echo "ERROR: 'live-build' is not installed. Run:"
    echo "  sudo apt update && sudo apt install -y live-build debootstrap squashfs-tools xorriso"
    exit 1
fi

sudo lb clean --purge || true
sudo lb config
sudo lb build

ISO_OUT="$(ls -1 *.iso 2>/dev/null | head -n 1 || true)"
if [ -n "$ISO_OUT" ]; then
    mv -f "$ISO_OUT" "MOSAIC-OS-amd64.iso"
    echo "[MOSAIC-BUILD] Success: ${SCRIPT_DIR}/MOSAIC-OS-amd64.iso"
else
    echo "ERROR: ISO was not generated."
    exit 1
fi
