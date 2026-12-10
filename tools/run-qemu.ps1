param(
    [switch]$NoReboot,
    [switch]$NoGraphic,
    [switch]$NoDisk,
    [int]$TimeoutSeconds = 0
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$IsoPath = Join-Path $RepoRoot "target\mosaic-os.iso"
$DiskPath = Join-Path $RepoRoot "target\mosaic-disk.img"

if (-not (Test-Path $IsoPath)) {
    throw "ISO not found at $IsoPath. Run ./tools/build.ps1 first."
}

$Qemu = Get-Command qemu-system-x86_64 -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
if (-not $Qemu) {
    $DefaultQemu = "C:\Program Files\qemu\qemu-system-x86_64.exe"
    if (Test-Path $DefaultQemu) {
        $Qemu = $DefaultQemu
    } else {
        throw "qemu-system-x86_64 not found."
    }
}

$QemuArgs = @(
    "-m", "512M",
    "-smp", "1",
    "-boot", "d",
    "-cdrom", $IsoPath,
    "-serial", "stdio"
)

if (-not $NoDisk -and (Test-Path $DiskPath)) {
    $QemuArgs += @("-drive", "file=$DiskPath,format=raw,if=ide,index=0")
}

if ($NoReboot) {
    $QemuArgs += "-no-reboot"
} else {
    $QemuArgs += "-no-shutdown"
}

if ($NoGraphic) {
    $QemuArgs += @("-display", "none")
}

Write-Host "[QEMU] Launching: $Qemu $($QemuArgs -join ' ')"
if ($TimeoutSeconds -gt 0) {
    $proc = Start-Process -FilePath $Qemu -ArgumentList $QemuArgs -NoNewWindow -PassThru
    if (-not $proc.WaitForExit($TimeoutSeconds * 1000)) {
        Write-Host "[QEMU] Timeout ($TimeoutSeconds s) reached; stopping QEMU."
        $proc.Kill()
    }
} else {
    & $Qemu @QemuArgs
}
