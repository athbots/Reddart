# Reddart Commercial Windows Setup Builder
# Builds a standalone commercial Windows Setup `.exe` installer (`Reddart-v<Version>-Windows-x86_64-Setup.exe`)
# using Inno Setup 6 (`ISCC.exe`) if available, or Windows built-in .NET `csc.exe` GUI Setup Wizard
# embedding the validated distribution archive + desktop/Start Menu/file-association registration.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File scripts\build_windows_installer.ps1 [-SignThumbprint <SHA1>]

param (
    [string]$SignThumbprint = "",
    [string]$TimestampUrl = "http://timestamp.digicert.com"
)

$ErrorActionPreference = "Stop"
$RootDir = (Get-Item $PSScriptRoot).Parent.FullName
$CargoToml = Get-Content (Join-Path $RootDir "Cargo.toml") -Raw
if ($CargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
    $Version = $Matches[1]
} else {
    throw "Failed extracting version from Cargo.toml"
}

$WinDir = Join-Path $RootDir "ready_to_use\windows"
$ZipPath = Join-Path $WinDir "Reddart-v$Version-Windows-x86_64.zip"
$SetupName = "Reddart-v$Version-Windows-x86_64-Setup.exe"
$SetupOut = Join-Path $WinDir $SetupName
$IssPath = Join-Path $RootDir "installer\Reddart_Setup.iss"

if (-not (Test-Path $ZipPath)) {
    throw "Required distribution archive missing: $ZipPath. Run scripts\package_windows.ps1 first."
}

Write-Host "==========================================================" -ForegroundColor Cyan
Write-Host "Building Commercial Windows Setup Package: $SetupName" -ForegroundColor Cyan
Write-Host "==========================================================" -ForegroundColor Cyan

# Keep Inno Setup recipe synchronized cleanly
if (Test-Path $IssPath) {
    $iss = Get-Content $IssPath -Raw
    $iss = [regex]::Replace($iss, '(?m)^#define MyAppVersion "[^"]+"', "#define MyAppVersion `"$Version`"")
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($IssPath, $iss, $utf8NoBom)
}

$IsccCmd = Get-Command "iscc.exe" -ErrorAction SilentlyContinue
if (-not $IsccCmd) {
    $CandidateIscc = "C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
    if (Test-Path $CandidateIscc) {
        $IsccCmd = Get-Item $CandidateIscc
    }
}

if ($IsccCmd) {
    Write-Host "[1/2] Compiling Inno Setup 6 installer..." -ForegroundColor Yellow
    & $IsccCmd.FullName $IssPath
    if ($LASTEXITCODE -ne 0) {
        throw "ISCC.exe failed with exit code $LASTEXITCODE"
    }
} else {
    $Csc = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
    if (-not (Test-Path $Csc)) {
        throw "Neither ISCC.exe nor Windows .NET csc.exe was found on this host."
    }

    Write-Host "[1/2] Compiling native Windows GUI Commercial Installer via built-in .NET compiler..." -ForegroundColor Yellow
    $TempCs = Join-Path $RootDir "target\dist\ReddartSetupWizard.cs"
    New-Item -ItemType Directory -Force -Path (Split-Path $TempCs) | Out-Null

    $CsSource = @"
using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Windows.Forms;
using Microsoft.Win32;

[assembly: AssemblyTitle("Reddart AI Video Studio Setup")]
[assembly: AssemblyProduct("Reddart Studio v$Version")]
[assembly: AssemblyVersion("$Version.0")]

static class Program {
    [STAThread]
    static int Main(string[] args) {
        bool silent = false;
        foreach (string a in args) {
            if (a.Equals("/S", StringComparison.OrdinalIgnoreCase) || a.Equals("--silent", StringComparison.OrdinalIgnoreCase)) {
                silent = true;
            }
        }
        string defaultDir = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
            "Programs",
            "Reddart"
        );
        if (silent) {
            InstallPayload(defaultDir, true, true, false);
            return 0;
        }
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        Application.Run(new SetupForm(defaultDir));
        return 0;
    }

    public static void InstallPayload(string installDir, bool desktopShortcut, bool associateExt, bool launchNow) {
        Directory.CreateDirectory(installDir);
        string tempZip = Path.Combine(Path.GetTempPath(), "reddart_setup_" + Guid.NewGuid().ToString("N") + ".zip");
        try {
            Assembly asm = Assembly.GetExecutingAssembly();
            using (Stream s = asm.GetManifestResourceStream("ReddartPayload.zip")) {
                if (s == null) throw new Exception("Embedded release payload missing.");
                using (FileStream fs = File.Create(tempZip)) {
                    s.CopyTo(fs);
                }
            }
            using (ZipArchive arc = ZipFile.OpenRead(tempZip)) {
                foreach (ZipArchiveEntry entry in arc.Entries) {
                    if (string.IsNullOrEmpty(entry.Name)) continue;
                    string dest = Path.GetFullPath(Path.Combine(installDir, entry.FullName));
                    if (!dest.StartsWith(Path.GetFullPath(installDir), StringComparison.OrdinalIgnoreCase)) continue;
                    Directory.CreateDirectory(Path.GetDirectoryName(dest));
                    entry.ExtractToFile(dest, true);
                }
            }
        } finally {
            if (File.Exists(tempZip)) File.Delete(tempZip);
        }

        string exePath = Path.Combine(installDir, "Reddart.exe");
        string uninst = Path.Combine(installDir, "uninstall_reddart.ps1");

        // Start Menu & Desktop shortcuts via Windows Script Host COM
        Type shellType = Type.GetTypeFromProgID("WScript.Shell");
        if (shellType != null) {
            dynamic shell = Activator.CreateInstance(shellType);
            string programsDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), "Reddart Studio");
            Directory.CreateDirectory(programsDir);
            dynamic smLnk = shell.CreateShortcut(Path.Combine(programsDir, "Reddart Studio.lnk"));
            smLnk.TargetPath = exePath;
            smLnk.WorkingDirectory = installDir;
            smLnk.Description = "Reddart AI Video Studio v$Version";
            smLnk.Save();

            if (desktopShortcut) {
                dynamic dtLnk = shell.CreateShortcut(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Desktop), "Reddart Studio.lnk"));
                dtLnk.TargetPath = exePath;
                dtLnk.WorkingDirectory = installDir;
                dtLnk.Description = "Reddart AI Video Studio v$Version";
                dtLnk.Save();
            }
        }

        if (associateExt) {
            using (RegistryKey k1 = Registry.CurrentUser.CreateSubKey(@"Software\Classes\.reddart")) {
                k1.SetValue("", "Reddart.Project");
            }
            using (RegistryKey k2 = Registry.CurrentUser.CreateSubKey(@"Software\Classes\Reddart.Project")) {
                k2.SetValue("", "Reddart Video Project");
            }
            using (RegistryKey k3 = Registry.CurrentUser.CreateSubKey(@"Software\Classes\Reddart.Project\DefaultIcon")) {
                k3.SetValue("", "\"" + exePath + "\",0");
            }
            using (RegistryKey k4 = Registry.CurrentUser.CreateSubKey(@"Software\Classes\Reddart.Project\shell\open\command")) {
                k4.SetValue("", "\"" + exePath + "\" \"%1\"");
            }
        }

        using (RegistryKey u = Registry.CurrentUser.CreateSubKey(@"Software\Microsoft\Windows\CurrentVersion\Uninstall\ReddartStudio")) {
            u.SetValue("DisplayName", "Reddart AI Video Studio");
            u.SetValue("DisplayVersion", "$Version");
            u.SetValue("Publisher", "Reddart Team");
            u.SetValue("URLInfoAbout", "https://athbots.github.io/Reddart/");
            u.SetValue("InstallLocation", installDir);
            u.SetValue("DisplayIcon", exePath + ",0");
            u.SetValue("UninstallString", "powershell.exe -ExecutionPolicy Bypass -File \"" + uninst + "\"");
            u.SetValue("NoModify", 1, RegistryValueKind.DWord);
            u.SetValue("NoRepair", 1, RegistryValueKind.DWord);
        }

        if (launchNow && File.Exists(exePath)) {
            Process.Start(new ProcessStartInfo(exePath) { WorkingDirectory = installDir });
        }
    }
}

class SetupForm : Form {
    private TextBox pathBox;
    private CheckBox chkDesktop;
    private CheckBox chkAssoc;
    private CheckBox chkLaunch;
    private Button btnInstall;
    private Label lblStatus;

    public SetupForm(string defaultDir) {
        Text = "Reddart AI Video Studio v$Version - Commercial Setup";
        ClientSize = new Size(560, 340);
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = false;
        StartPosition = FormStartPosition.CenterScreen;
        BackColor = Color.FromArgb(18, 20, 26);
        ForeColor = Color.FromArgb(240, 244, 250);

        Label title = new Label {
            Text = "Reddart AI Video Studio v$Version",
            Font = new Font("Segoe UI", 15, FontStyle.Bold),
            ForeColor = Color.FromArgb(56, 189, 248),
            Location = new Point(24, 18),
            AutoSize = true
        };
        Label tagline = new Label {
            Text = "An AI That Can Edit Your Videos Is No Longer Future — It Is Present.",
            Font = new Font("Segoe UI", 9.5f),
            ForeColor = Color.FromArgb(160, 174, 192),
            Location = new Point(24, 52),
            AutoSize = true
        };
        Label lblPath = new Label {
            Text = "Install Destination:",
            Location = new Point(24, 92),
            AutoSize = true
        };
        pathBox = new TextBox {
            Text = defaultDir,
            Location = new Point(24, 114),
            Width = 420,
            BackColor = Color.FromArgb(28, 32, 42),
            ForeColor = Color.White
        };
        Button btnBrowse = new Button {
            Text = "Browse...",
            Location = new Point(452, 112),
            Width = 82,
            BackColor = Color.FromArgb(36, 42, 54),
            ForeColor = Color.White,
            FlatStyle = FlatStyle.Flat
        };
        btnBrowse.Click += (s, e) => {
            using (FolderBrowserDialog fbd = new FolderBrowserDialog()) {
                fbd.SelectedPath = pathBox.Text;
                if (fbd.ShowDialog() == DialogResult.OK) pathBox.Text = fbd.SelectedPath;
            }
        };

        chkDesktop = new CheckBox {
            Text = "Create Desktop Shortcut (Reddart Studio)",
            Checked = true,
            Location = new Point(24, 154),
            AutoSize = true
        };
        chkAssoc = new CheckBox {
            Text = "Associate .reddart timeline project files",
            Checked = true,
            Location = new Point(24, 182),
            AutoSize = true
        };
        chkLaunch = new CheckBox {
            Text = "Launch Reddart Studio after installation",
            Checked = true,
            Location = new Point(24, 210),
            AutoSize = true
        };

        lblStatus = new Label {
            Text = "Includes Direct3D 12/Vulkan Compositor, Embedded ONNX + Candle AI, Samples & EULA.",
            ForeColor = Color.FromArgb(148, 163, 184),
            Location = new Point(24, 246),
            Width = 510
        };

        btnInstall = new Button {
            Text = "Install Reddart Studio v$Version",
            Location = new Point(24, 278),
            Width = 240,
            Height = 36,
            BackColor = Color.FromArgb(37, 99, 235),
            ForeColor = Color.White,
            FlatStyle = FlatStyle.Flat
        };
        btnInstall.Click += (s, e) => {
            btnInstall.Enabled = false;
            lblStatus.Text = "Installing Reddart Studio v$Version...";
            Application.DoEvents();
            try {
                Program.InstallPayload(pathBox.Text.Trim(), chkDesktop.Checked, chkAssoc.Checked, chkLaunch.Checked);
                lblStatus.Text = "Installation complete!";
                MessageBox.Show("Reddart AI Video Studio v$Version installed successfully!", "Reddart Setup", MessageBoxButtons.OK, MessageBoxIcon.Information);
                Close();
            } catch (Exception ex) {
                btnInstall.Enabled = true;
                lblStatus.Text = "Install error: " + ex.Message;
                MessageBox.Show(ex.Message, "Reddart Setup Error", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        };

        Controls.AddRange(new Control[] { title, tagline, lblPath, pathBox, btnBrowse, chkDesktop, chkAssoc, chkLaunch, lblStatus, btnInstall });
    }
}
"@

    $utf8Bom = New-Object System.Text.UTF8Encoding($true)
    [System.IO.File]::WriteAllText($TempCs, $CsSource, $utf8Bom)

    & $Csc /nologo /target:winexe /platform:x64 /optimize+ `
        /r:System.dll /r:System.Drawing.dll /r:System.Windows.Forms.dll /r:System.IO.Compression.dll /r:System.IO.Compression.FileSystem.dll `
        "/resource:$ZipPath,ReddartPayload.zip" `
        "/out:$SetupOut" $TempCs
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $SetupOut)) {
        throw "Failed compiling $SetupOut via csc.exe"
    }
    Remove-Item -Force $TempCs
}

if ($SignThumbprint.Trim()) {
    $SignTool = Get-Command "signtool.exe" -ErrorAction SilentlyContinue
    if (-not $SignTool) {
        throw "SignThumbprint provided, but signtool.exe was not found on PATH."
    }
    Write-Host "[2/2] Authenticode signing $SetupOut..." -ForegroundColor Yellow
    & $SignTool.Source sign /sha1 $SignThumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 $SetupOut
    if ($LASTEXITCODE -ne 0) {
        throw "signtool.exe failed with exit code $LASTEXITCODE"
    }
}

$Hash = (Get-FileHash -Path $SetupOut -Algorithm SHA256).Hash.ToLower()
Write-Host "Setup Installer Ready: $SetupOut ($([math]::Round((Get-Item $SetupOut).Length / 1MB, 2)) MB, SHA-256: $Hash)" -ForegroundColor Green
