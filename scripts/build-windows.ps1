# =====================================================================
#  Build Script — FFmpeg Studio v3.0.0 (Open Source Rust Edition)
#  Author: ManhLuu — Lop 06UDPM1, Truong Cao dang Ly Thai To (lic.edu.vn)
#  GitHub: https://github.com/manhokok (MIT License)
#  Produces BOTH:
#    1. dist\FFmpegStudio-Portable.exe (+ dist\FFmpegStudio-Portable-ManhLuu.zip)
#    2. dist\FFmpegStudio-Setup.msi    (Windows MSI Installer via WiX / wixl)
# =====================================================================

$ErrorActionPreference = "Stop"
Write-Host "=== Building FFmpeg Studio v4.0.0 (Rust) by ManhLuu (06UDPM1 - lic.edu.vn) ===" -ForegroundColor Cyan

# Avoid WinLibs ld.exe space-in-path issue on Windows GNU toolchains when USERPROFILE contains spaces
if (-not $env:RUSTFLAGS) {
    $hostInfo = (rustc -vV 2>$null | Select-String "host:").ToString()
    if ($hostInfo -match "windows-gnu") {
        $env:RUSTFLAGS = "-C link-self-contained=yes"
    }
}

# 1. Run unit tests first
cargo test

# 2. Compile optimized Release .exe
cargo build --release

$exePath = "target\release\FFmpegStudio.exe"
if (-not (Test-Path $exePath)) {
    throw "Build failed: $exePath not found."
}

New-Item -ItemType Directory -Force -Path "dist" | Out-Null
Remove-Item -Recurse -Force "dist\portable_bundle" -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "dist\portable_bundle" | Out-Null

# 3. Package Portable Edition (auto-detects portable via filename + portable.flag)
Copy-Item $exePath "dist\FFmpegStudio.exe" -Force
Copy-Item $exePath "dist\FFmpegStudio-Portable.exe" -Force
Copy-Item $exePath "dist\portable_bundle\FFmpegStudio-Portable.exe" -Force
Set-Content -Path "dist\portable_bundle\portable.flag" -Value "ManhLuu Portable Mode — FFmpeg Studio v4.0.0 (06UDPM1 - lic.edu.vn)" -Encoding UTF8
Copy-Item "README.md" "dist\portable_bundle\README.md" -Force
Copy-Item "LICENSE" "dist\portable_bundle\LICENSE" -Force
Compress-Archive -Path "dist\portable_bundle\*" -DestinationPath "dist\FFmpegStudio-Portable-ManhLuu.zip" -Force

Write-Host "[OK] Portable EXE: dist\FFmpegStudio-Portable.exe" -ForegroundColor Green
Write-Host "[OK] Portable ZIP: dist\FFmpegStudio-Portable-ManhLuu.zip" -ForegroundColor Green

# 4. Package Windows MSI Installer via WiX Toolset (wix.exe / candle+light)
$wix = Get-Command wix -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
$candle = Get-Command candle -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
$light = Get-Command light -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source

if ($candle -and $light) {
    & $candle -arch x64 -dSourceDir=. -out "dist\FFmpegStudio.wixobj" "installer\FFmpegStudio.wxs"
    & $light -out "dist\FFmpegStudio-Setup.msi" "dist\FFmpegStudio.wixobj"
    Remove-Item "dist\FFmpegStudio.wixobj", "dist\FFmpegStudio-Setup.wixpdb" -ErrorAction SilentlyContinue
    Write-Host "[OK] Windows MSI Installer: dist\FFmpegStudio-Setup.msi" -ForegroundColor Green
} elseif ($wix) {
    & $wix build -arch x64 -d SourceDir=. -o "dist\FFmpegStudio-Setup.msi" "installer\FFmpegStudio.wxs"
    Write-Host "[OK] Windows MSI Installer: dist\FFmpegStudio-Setup.msi" -ForegroundColor Green
} else {
    Write-Host "[!] WiX Toolset not found. Install WiX v3 (candle/light) or use wixl on Linux." -ForegroundColor Yellow
}

# 5. Optional legacy NSIS / Inno Setup EXE installer
$makensis = @(
    (Get-Command makensis -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source),
    "${env:ProgramFiles(x86)}\NSIS\makensis.exe",
    "${env:ProgramFiles}\NSIS\makensis.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1

if ($makensis) {
    & $makensis "installer\setup.nsi"
    Write-Host "[OK] Legacy Setup EXE (NSIS): dist\FFmpegStudio-Setup.exe" -ForegroundColor Green
}
