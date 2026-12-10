param(
    [switch]$TestReboot,
    [switch]$DebugBuild
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

# Ensure Cargo is on PATH for this session
$CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if ((Test-Path $CargoBin) -and ($env:PATH -notlike "*$CargoBin*")) {
    $env:PATH = "$CargoBin;$env:PATH"
}

if (-not (Get-Command link.exe -ErrorAction SilentlyContinue) -and -not $env:RUSTUP_TOOLCHAIN) {
    $env:RUSTUP_TOOLCHAIN = "1.100.1-x86_64-pc-windows-gnu"
}

# 1. Fetch pinned Limine binary release if missing
$LimineDir = Join-Path $RepoRoot "tools\limine"
if (-not (Test-Path (Join-Path $LimineDir "limine-bios.sys"))) {
    Write-Host "[BUILD] Fetching Limine v8.x-binary..."
    git clone https://github.com/limine-bootloader/limine.git --branch=v8.x-binary --depth=1 $LimineDir
    if ($LASTEXITCODE -ne 0) { throw "Failed to clone Limine v8.x-binary" }
}

# 2. Build the kernel ELF64 binary
$CargoArgs = @("build", "-p", "mosaic-kernel")
if (-not $DebugBuild) {
    $CargoArgs += "--release"
    $ProfileDir = "release"
} else {
    $ProfileDir = "debug"
}
if ($TestReboot) {
    $CargoArgs += @("--features", "test-reboot")
}

Write-Host "[BUILD] Running cargo $($CargoArgs -join ' ')..."
& cargo @CargoArgs
if ($LASTEXITCODE -ne 0) { throw "Cargo build failed" }

$KernelElf = Join-Path $RepoRoot "target\x86_64-unknown-none\$ProfileDir\mosaic-kernel"
if (-not (Test-Path $KernelElf)) {
    throw "Kernel binary not found at $KernelElf"
}

# 3. Stage ISO root
$IsoRoot = Join-Path $RepoRoot "target\iso_root"
if (Test-Path $IsoRoot) {
    Remove-Item -Recurse -Force $IsoRoot
}
New-Item -ItemType Directory -Force -Path (Join-Path $IsoRoot "boot\limine") | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $IsoRoot "EFI\BOOT") | Out-Null

Copy-Item $KernelElf (Join-Path $IsoRoot "boot\mosaic-kernel")
Copy-Item (Join-Path $RepoRoot "boot\limine.conf") (Join-Path $IsoRoot "boot\limine\limine.conf")
Copy-Item (Join-Path $LimineDir "limine-bios.sys") (Join-Path $IsoRoot "boot\limine\limine-bios.sys")
Copy-Item (Join-Path $LimineDir "limine-bios-cd.bin") (Join-Path $IsoRoot "boot\limine\limine-bios-cd.bin")
Copy-Item (Join-Path $LimineDir "limine-uefi-cd.bin") (Join-Path $IsoRoot "boot\limine\limine-uefi-cd.bin")
Copy-Item (Join-Path $LimineDir "BOOTX64.EFI") (Join-Path $IsoRoot "EFI\BOOT\BOOTX64.EFI")

# 4. Locate xorriso
$Xorriso = Get-Command xorriso -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
if (-not $Xorriso) {
    $Candidates = @(
        (Join-Path $RepoRoot "tools\xorriso\xorriso.exe"),
        "C:\msys64\usr\bin\xorriso.exe"
    )
    foreach ($c in $Candidates) {
        if (Test-Path $c) { $Xorriso = $c; break }
    }
}
if (-not $Xorriso) {
    throw "xorriso not found. Install xorriso (or MSYS2 xorriso) to build mosaic-os.iso."
}

$IsoPath = Join-Path $RepoRoot "target\mosaic-os.iso"
Write-Host "[BUILD] Building bootable Limine ISO at $IsoPath..."
& $Xorriso -as mkisofs `
    -R -r -J `
    -b boot/limine/limine-bios-cd.bin `
    -no-emul-boot -boot-load-size 4 -boot-info-table `
    -hfsplus -apm-block-size 2048 `
    --efi-boot boot/limine/limine-uefi-cd.bin `
    -efi-boot-part --efi-boot-image --protective-msdos-label `
    target/iso_root -o target/mosaic-os.iso
if ($LASTEXITCODE -ne 0) { throw "xorriso failed" }

# Install Limine BIOS stage if limine.exe is present
$LimineExe = Join-Path $LimineDir "limine.exe"
if (Test-Path $LimineExe) {
    & $LimineExe bios-install $IsoPath
    if ($LASTEXITCODE -ne 0) { throw "limine bios-install failed" }
}

Write-Host "[BUILD] Done: $IsoPath"
