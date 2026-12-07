# Reddart Studio — Clean Desktop Uninstaller

param (
    [string]$InstallDir = "$env:LOCALAPPDATA\Programs\Reddart"
)

$ErrorActionPreference = "SilentlyContinue"
Write-Host "Uninstalling Reddart AI Video Studio..." -ForegroundColor Yellow

$StartMenuDir = Join-Path ([Environment]::GetFolderPath("Programs")) "Reddart Studio"
if (Test-Path $StartMenuDir) {
    Remove-Item -Recurse -Force $StartMenuDir
}

$DesktopLnk = Join-Path ([Environment]::GetFolderPath("Desktop")) "Reddart Studio.lnk"
if (Test-Path $DesktopLnk) {
    Remove-Item -Force $DesktopLnk
}

Remove-Item -Recurse -Force "HKCU:\Software\Classes\.reddart"
Remove-Item -Recurse -Force "HKCU:\Software\Classes\Reddart.Project"
Remove-Item -Recurse -Force "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\ReddartStudio"

if (Test-Path $InstallDir) {
    Remove-Item -Recurse -Force $InstallDir
}

Write-Host "Reddart AI Video Studio removed cleanly." -ForegroundColor Green

