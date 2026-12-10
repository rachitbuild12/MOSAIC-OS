# Reproducible build + VirtualBox VM setup for MOSAIC OS (UEFI x86_64)
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$VBoxManage = "C:\Program Files\Oracle\VirtualBox\VBoxManage.exe"
$VmName = "MOSAIC-OS"
$ImgPath = Join-Path $Root "dist\MOSAIC-OS.img"
$VdiPath = Join-Path $Root "dist\MOSAIC-OS.vdi"

Push-Location $Root
try {
    cargo build -p mosaic-uefi --release --target x86_64-unknown-uefi
    cargo run -p mkdisk -- "target\x86_64-unknown-uefi\release\mosaic-uefi.efi" $ImgPath

    # Unregister previous VM before regenerating VDI (unregister --delete removes attached media)
    $existing = & $VBoxManage list vms 2>$null | Select-String "`"$VmName`""
    if ($existing) {
        & $VBoxManage unregistervm $VmName --delete | Out-Null
    }

    if (Test-Path $VdiPath) { Remove-Item $VdiPath -Force }
    & $VBoxManage convertfromraw $ImgPath $VdiPath --format VDI

    & $VBoxManage createvm --name $VmName --ostype Other_64 --register
    & $VBoxManage modifyvm $VmName --memory 512 --vram 32 --firmware efi --graphicscontroller vmsvga --rtcuseutc on
    & $VBoxManage storagectl $VmName --name "SATA" --add sata --controller IntelAhci
    & $VBoxManage storageattach $VmName --storagectl "SATA" --port 0 --device 0 --type hdd --medium $VdiPath

    Write-Host "VirtualBox VM '$VmName' is ready! Open VirtualBox and click Start, or run:"
    Write-Host "  `"$VBoxManage`" startvm $VmName"
}
finally {
    Pop-Location
}
