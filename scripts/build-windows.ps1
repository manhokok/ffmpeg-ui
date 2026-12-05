# =====================================================================
#  Build Script — FFmpeg Studio (Rust Edition) by ManhLuu
#  Produces BOTH:
#    1. dist\FFmpegStudio-Portable.exe (+ dist\FFmpegStudio-Portable.zip)
#    2. dist\FFmpegStudio-Setup.exe    (Inno Setup Installer)
# =====================================================================

$ErrorActionPreference = "Stop"
Write-Host "=== Building FFmpeg Studio (Rust) by ManhLuu ===" -ForegroundColor Cyan

# 1. Compile optimized Release .exe
cargo build --release

$exePath = "target\release\FFmpegStudio.exe"
if (-not (Test-Path $exePath)) {
    throw "Build failed: $exePath not found."
}

New-Item -ItemType Directory -Force -Path "dist" | Out-Null
New-Item -ItemType Directory -Force -Path "dist\portable_bundle" | Out-Null

# 2. Package Portable Edition (auto-detects portable via filename + portable.flag)
Copy-Item $exePath "dist\FFmpegStudio-Portable.exe" -Force
Copy-Item $exePath "dist\portable_bundle\FFmpegStudio-Portable.exe" -Force
Set-Content -Path "dist\portable_bundle\portable.flag" -Value "ManhLuu Portable Mode" -Encoding UTF8
Copy-Item "README.md" "dist\portable_bundle\README.md" -Force
Compress-Archive -Path "dist\portable_bundle\*" -DestinationPath "dist\FFmpegStudio-Portable.zip" -Force

Write-Host "[OK] Portable EXE: dist\FFmpegStudio-Portable.exe" -ForegroundColor Green
Write-Host "[OK] Portable ZIP: dist\FFmpegStudio-Portable.zip" -ForegroundColor Green

# 3. Package Installer Edition via Inno Setup (iscc.exe)
$iscc = @(
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles}\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1

if ($iscc) {
    & $iscc "installer\setup.iss"
    Write-Host "[OK] Installer EXE: dist\FFmpegStudio-Setup.exe" -ForegroundColor Green
} else {
    Write-Host "[!] Inno Setup 6 not found. Install via: winget install JRSoftware.InnoSetup" -ForegroundColor Yellow
    Write-Host "    Then run: iscc installer\setup.iss" -ForegroundColor Yellow
}
