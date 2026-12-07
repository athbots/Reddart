# Reddart Studio v2.0.0 — Zero-Dependency Commercial Windows Desktop Installer
# Installs Reddart into %LOCALAPPDATA%\Programs\Reddart, adds Start Menu & Desktop
# shortcuts, registers `.reddart` file association, and writes Add/Remove Programs uninstall info.

param (
    [string]$InstallDir = "$env:LOCALAPPDATA\Programs\Reddart",
    [switch]$Silent,
    [switch]$LaunchAfterInstall
)

$ErrorActionPreference = "Stop"
$SourceDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$VersionFile = Join-Path $SourceDir "VERSION.txt"
$Version = "2.0.0"
if (Test-Path $VersionFile) {
    $vText = Get-Content $VersionFile -Raw
    if ($vText -match 'Version:\s*([^\r\n]+)') {
        $Version = $Matches[1].Trim()
    }
}

Write-Host "==========================================================" -ForegroundColor Cyan
Write-Host "Installing Reddart AI Video Studio v$Version" -ForegroundColor Cyan
Write-Host "Destination: $InstallDir" -ForegroundColor Cyan
Write-Host "==========================================================" -ForegroundColor Cyan

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

$FilesToCopy = @(
    "Reddart.exe",
    "VERSION.txt",
    "README_QUICKSTART.txt",
    "README_WINDOWS.txt",
    "Reddart_Master_Demo.mp4",
    "LICENSE",
    "LICENSE-MIT",
    "LICENSE-APACHE",
    "EULA.txt",
    "setup_ffmpeg.ps1",
    "install_reddart.ps1",
    "uninstall_reddart.ps1",
    "register_file_association.bat",
    "unregister_file_association.bat"
)
foreach ($f in $FilesToCopy) {
    $src = Join-Path $SourceDir $f
    if (Test-Path $src) {
        Copy-Item $src -Destination (Join-Path $InstallDir $f) -Force
    }
}

$SamplesSrc = Join-Path $SourceDir "samples"
if (Test-Path $SamplesSrc) {
    Copy-Item $SamplesSrc -Destination $InstallDir -Recurse -Force
}

$ExePath = Join-Path $InstallDir "Reddart.exe"
$UninstallScript = Join-Path $InstallDir "uninstall_reddart.ps1"

# Create Start Menu & Desktop Shortcuts via WScript.Shell COM
$WshShell = New-Object -ComObject WScript.Shell
$StartMenuDir = Join-Path ([Environment]::GetFolderPath("Programs")) "Reddart Studio"
New-Item -ItemType Directory -Force -Path $StartMenuDir | Out-Null

$StartShortcut = $WshShell.CreateShortcut((Join-Path $StartMenuDir "Reddart Studio.lnk"))
$StartShortcut.TargetPath = $ExePath
$StartShortcut.WorkingDirectory = $InstallDir
$StartShortcut.Description = "Reddart AI Video Studio v$Version"
$StartShortcut.Save()

$DesktopShortcut = $WshShell.CreateShortcut((Join-Path ([Environment]::GetFolderPath("Desktop")) "Reddart Studio.lnk"))
$DesktopShortcut.TargetPath = $ExePath
$DesktopShortcut.WorkingDirectory = $InstallDir
$DesktopShortcut.Description = "Reddart AI Video Studio v$Version"
$DesktopShortcut.Save()

# Register per-user `.reddart` file association cleanly (no Admin UAC prompt needed)
New-Item -Path "HKCU:\Software\Classes\.reddart" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\.reddart" -Name "(Default)" -Value "Reddart.Project"
New-Item -Path "HKCU:\Software\Classes\Reddart.Project" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\Reddart.Project" -Name "(Default)" -Value "Reddart Video Project"
New-Item -Path "HKCU:\Software\Classes\Reddart.Project\DefaultIcon" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\Reddart.Project\DefaultIcon" -Name "(Default)" -Value "`"$ExePath`",0"
New-Item -Path "HKCU:\Software\Classes\Reddart.Project\shell\open\command" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\Reddart.Project\shell\open\command" -Name "(Default)" -Value "`"$ExePath`" `"%1`""

# Register in Windows Apps & Features / Add or Remove Programs
$UninstReg = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\ReddartStudio"
New-Item -Path $UninstReg -Force | Out-Null
Set-ItemProperty -Path $UninstReg -Name "DisplayName" -Value "Reddart AI Video Studio"
Set-ItemProperty -Path $UninstReg -Name "DisplayVersion" -Value $Version
Set-ItemProperty -Path $UninstReg -Name "Publisher" -Value "Reddart Team"
Set-ItemProperty -Path $UninstReg -Name "URLInfoAbout" -Value "https://athbots.github.io/Reddart/"
Set-ItemProperty -Path $UninstReg -Name "InstallLocation" -Value $InstallDir
Set-ItemProperty -Path $UninstReg -Name "DisplayIcon" -Value "$ExePath,0"
Set-ItemProperty -Path $UninstReg -Name "UninstallString" -Value "powershell.exe -ExecutionPolicy Bypass -File `"$UninstallScript`""
Set-ItemProperty -Path $UninstReg -Name "NoModify" -Value 1 -Type DWord
Set-ItemProperty -Path $UninstReg -Name "NoRepair" -Value 1 -Type DWord

Write-Host "Installation complete! Shortcuts added to Start Menu and Desktop." -ForegroundColor Green
if ($LaunchAfterInstall -or (-not $Silent)) {
    Write-Host "Launching Reddart AI Video Studio..." -ForegroundColor Cyan
    Start-Process -FilePath $ExePath -WorkingDirectory $InstallDir
}

