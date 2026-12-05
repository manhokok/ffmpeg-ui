# =====================================================================
#  Build Script — FFmpeg Studio v2.3.0 (Open Source Rust Edition)
#  Author: ManhLuu — Lop 06UDPM1, Truong Cao dang Ly Thai To (lic.edu.vn)
#  GitHub: https://github.com/manhokok (MIT License)
#  Produces BOTH:
#    1. dist\FFmpegStudio-Portable.exe (+ dist\FFmpegStudio-Portable-ManhLuu.zip)
#    2. dist\FFmpegStudio-Setup.exe    (NSIS or Inno Setup Installer)
# =====================================================================

$ErrorActionPreference = "Stop"
Write-Host "=== Building FFmpeg Studio v2.3.0 (Rust) by ManhLuu (06UDPM1 - lic.edu.vn) ===" -ForegroundColor Cyan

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
Set-Content -Path "dist\portable_bundle\portable.flag" -Value "ManhLuu Portable Mode — FFmpeg Studio v2.3.0 (06UDPM1 - lic.edu.vn)" -Encoding UTF8
Copy-Item "README.md" "dist\portable_bundle\README.md" -Force
Copy-Item "LICENSE" "dist\portable_bundle\LICENSE" -Force
Compress-Archive -Path "dist\portable_bundle\*" -DestinationPath "dist\FFmpegStudio-Portable-ManhLuu.zip" -Force

Write-Host "[OK] Portable EXE: dist\FFmpegStudio-Portable.exe" -ForegroundColor Green
Write-Host "[OK] Portable ZIP: dist\FFmpegStudio-Portable-ManhLuu.zip" -ForegroundColor Green

# 4. Package Installer Edition via NSIS (makensis.exe) or Inno Setup (ISCC.exe)
$makensis = @(
    (Get-Command makensis -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source),
    "${env:ProgramFiles(x86)}\NSIS\makensis.exe",
    "${env:ProgramFiles}\NSIS\makensis.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1

$iscc = @(
    (Get-Command ISCC -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source),
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles}\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1

if ($makensis) {
    & $makensis "installer\setup.nsi"
    Write-Host "[OK] Installer EXE (NSIS): dist\FFmpegStudio-Setup.exe" -ForegroundColor Green
} elseif ($iscc) {
    & $iscc "installer\setup.iss"
    Write-Host "[OK] Installer EXE (Inno Setup): dist\FFmpegStudio-Setup.exe" -ForegroundColor Green
} else {
    Write-Host "[!] NSIS or Inno Setup not found. Install via: winget install NSIS.NSIS" -ForegroundColor Yellow
    Write-Host "    Then run: makensis installer\setup.nsi" -ForegroundColor Yellow
}
