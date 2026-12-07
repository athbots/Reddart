# Reddart Video Editor - Windows MSIX Staging & Packaging Script
# Stages an MSIX-ready read-only layout with bundled bin\ffmpeg.exe + bin\ffprobe.exe,
# AppxManifest.xml, sample assets, and optional makeappx.exe packing.
# Usage: powershell -ExecutionPolicy Bypass -File scripts\package_msix.ps1 [-SkipBuild]

param (
    [switch]$SkipBuild,
    [string]$OutDir = ""
)

$ErrorActionPreference = "Stop"

# Ensure MSYS2/MinGW tools are on PATH if building with windows-gnu toolchain
if (-not (Get-Command "gcc.exe" -ErrorAction SilentlyContinue) -and -not (Get-Command "link.exe" -ErrorAction SilentlyContinue)) {
    if (Test-Path "C:\msys64\mingw64\bin") {
        $env:PATH = "C:\msys64\mingw64\bin;$env:PATH"
    } elseif (Test-Path "C:\msys64\ucrt64\bin") {
        $env:PATH = "C:\msys64\ucrt64\bin;$env:PATH"
    }
}

$RootDir = (Get-Item $PSScriptRoot).Parent.FullName
$CargoToml = Get-Content (Join-Path $RootDir "Cargo.toml") -Raw
if ($CargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
    $Version = $Matches[1]
} else {
    throw "Could not extract authoritative [workspace.package] version from Cargo.toml"
}

if ([string]::IsNullOrWhiteSpace($OutDir)) {
    $StagingDir = Join-Path $RootDir "target\msix\Reddart_$($Version)_x64"
} else {
    $StagingDir = $OutDir
}
$MsixOut = Join-Path $RootDir "ready_to_use\windows\Reddart-v$Version-Windows-x64.msix"

Write-Host "==========================================================" -ForegroundColor Cyan
Write-Host "Staging Reddart MSIX Package Layout (v$Version)" -ForegroundColor Cyan
Write-Host "Staging Directory: $StagingDir" -ForegroundColor Cyan
Write-Host "==========================================================" -ForegroundColor Cyan

if (-not $SkipBuild) {
    Push-Location $RootDir
    cargo build --release --locked -p reddart-windows
    $code = $LASTEXITCODE
    Pop-Location
    if ($code -ne 0) {
        throw "Cargo release build failed with exit code $code"
    }
}

$ExeSrc = Join-Path $RootDir "target\release\reddart.exe"
if (-not (Test-Path $ExeSrc)) {
    throw "Release binary not found at $ExeSrc"
}

if (Test-Path $StagingDir) {
    Remove-Item -Recurse -Force $StagingDir
}
New-Item -ItemType Directory -Force -Path $StagingDir | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $StagingDir "bin") | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $StagingDir "Assets") | Out-Null

# 1. Core binary & manifests
Copy-Item $ExeSrc (Join-Path $StagingDir "Reddart.exe") -Force
foreach ($doc in @("EULA.txt", "LICENSE", "LICENSE-MIT", "LICENSE-APACHE")) {
    $p = Join-Path $RootDir $doc
    if (Test-Path $p) {
        Copy-Item $p (Join-Path $StagingDir $doc) -Force
    }
}

# Generate version-synced AppxManifest.xml
$ManifestTemplate = Get-Content (Join-Path $RootDir "platforms\windows\AppxManifest.xml") -Raw
$MsixVersion = "$Version.0"
$ManifestContent = $ManifestTemplate -replace 'Version="[^"]+"', "Version=`"$MsixVersion`""
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText((Join-Path $StagingDir "AppxManifest.xml"), $ManifestContent, $utf8NoBom)

# 2. Bundle ffmpeg.exe and ffprobe.exe inside <package>\bin\ (dereferencing WinGet symlinks)
function Resolve-ToolBinary ($ToolName) {
    $localBin = Join-Path $RootDir "bin\$ToolName"
    if (Test-Path $localBin) { return (Get-Item $localBin).FullName }
    $cmd = Get-Command $ToolName -ErrorAction SilentlyContinue
    if ($null -eq $cmd) { return $null }
    $item = Get-Item $cmd.Source
    if ($item.ResolvedTarget) { return $item.ResolvedTarget }
    return $item.FullName
}

$FfmpegBin = Resolve-ToolBinary "ffmpeg.exe"
$FfprobeBin = Resolve-ToolBinary "ffprobe.exe"
if (-not $FfmpegBin -or -not (Test-Path $FfmpegBin)) {
    throw "ffmpeg.exe not found on workspace bin\ or PATH; cannot produce self-contained MSIX bundle."
}
if (-not $FfprobeBin -or -not (Test-Path $FfprobeBin)) {
    throw "ffprobe.exe not found on workspace bin\ or PATH; cannot produce self-contained MSIX bundle."
}
Copy-Item $FfmpegBin (Join-Path $StagingDir "bin\ffmpeg.exe") -Force
Copy-Item $FfprobeBin (Join-Path $StagingDir "bin\ffprobe.exe") -Force

# 3. Copy bundled sample projects & demo assets
$SamplesSrc = Join-Path $RootDir "ready_to_use\windows\samples"
if (Test-Path $SamplesSrc) {
    Copy-Item $SamplesSrc (Join-Path $StagingDir "samples") -Recurse -Force
}
$MasterDemo = Join-Path $RootDir "ready_to_use\windows\Reddart_Master_Demo.mp4"
if (Test-Path $MasterDemo) {
    Copy-Item $MasterDemo (Join-Path $StagingDir "Reddart_Master_Demo.mp4") -Force
}

# 4. Generate required MSIX tile PNG assets
Add-Type -AssemblyName System.Drawing
function New-TilePng ($Path, [int]$W, [int]$H) {
    $bmp = New-Object System.Drawing.Bitmap($W, $H)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.Clear([System.Drawing.Color]::FromArgb(255, 17, 24, 39))
    $accent = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 220, 38, 38))
    $pad = [int]([Math]::Max(4, [Math]::Min($W, $H) / 6))
    $g.FillRectangle($accent, $pad, $pad, $W - 2 * $pad, $H - 2 * $pad)
    $g.Dispose()
    $accent.Dispose()
    $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}
New-TilePng (Join-Path $StagingDir "Assets\StoreLogo.png") 50 50
New-TilePng (Join-Path $StagingDir "Assets\Square44x44Logo.png") 44 44
New-TilePng (Join-Path $StagingDir "Assets\Square150x150Logo.png") 150 150
New-TilePng (Join-Path $StagingDir "Assets\Wide310x150Logo.png") 310 150

# 5. Pack .msix if Windows 10/11 SDK makeappx.exe is installed
$MakeAppx = Get-ChildItem -Path "C:\Program Files (x86)\Windows Kits\10\bin" -Filter "makeappx.exe" -Recurse -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -like "*\x64\*" } |
    Select-Object -First 1 -ExpandProperty FullName
if ($MakeAppx) {
    Write-Host "Packing MSIX archive with $MakeAppx..." -ForegroundColor Green
    & $MakeAppx pack /o /d $StagingDir /p $MsixOut
    if ($LASTEXITCODE -ne 0) {
        throw "makeappx pack failed with exit code $LASTEXITCODE"
    }
    Write-Host "MSIX package written to $MsixOut" -ForegroundColor Green
} else {
    Write-Host "Note: Windows SDK makeappx.exe not installed on this host; MSIX staging directory is complete and ready at $StagingDir" -ForegroundColor Yellow
}

