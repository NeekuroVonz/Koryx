<#
.SYNOPSIS
  Builds Koryx (Tauri release exe) and packs it as an MSIX for the Microsoft Store or sideloading.

.DESCRIPTION
  Run on Windows 11 with: Node.js 20+, Rust (MSVC target), Visual Studio C++ Build Tools and
  the Windows 11 SDK (makeappx.exe, makepri.exe, signtool.exe).

  The identity defaults are the Partner Center values for Nivyza.Koryx. Store upload: leave the
  package unsigned (the Store signs it). Local install: add -Sign to self-sign with a dev cert.

.EXAMPLE
  .\packaging\msix\build-msix.ps1                 # Store package, x64
.EXAMPLE
  .\packaging\msix\build-msix.ps1 -Arch arm64     # Store package, ARM64
.EXAMPLE
  .\packaging\msix\build-msix.ps1 -Sign           # sideload test package
#>
[CmdletBinding()]
param(
    [string]$IdentityName = "Nivyza.Koryx",
    [string]$Publisher = "CN=37D818F3-553D-4DBE-9ECF-F75ACD115491",
    [string]$PublisherDisplayName = "Nivyza",
    # Self-sign for sideloading (creates/reuses a code-signing cert whose subject = $Publisher).
    [switch]$Sign,
    [switch]$SkipBuild,
    [ValidateSet("x64", "arm64")] [string]$Arch = "x64",
    [int]$MaxSizeMB = 12
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$outDir = Join-Path $root "target-msix"
$stage = Join-Path $outDir "stage"
$triple = @{ x64 = "x86_64-pc-windows-msvc"; arm64 = "aarch64-pc-windows-msvc" }[$Arch]
$icons = Join-Path $root "src-tauri\icons"

function Invoke-Checked([string]$exe, [string[]]$argList) {
    & $exe @argList
    if ($LASTEXITCODE -ne 0) { throw "$exe $($argList -join ' ') failed with exit code $LASTEXITCODE" }
}

function Find-SdkTool([string]$name) {
    $cmd = Get-Command $name -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $kits = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin"
    if (Test-Path $kits) {
        $hit = Get-ChildItem $kits -Directory |
            Where-Object { $_.Name -match '^10\.' } |
            Sort-Object { [version]$_.Name } -Descending |
            ForEach-Object { Join-Path $_.FullName "x64\$name" } |
            Where-Object { Test-Path $_ } |
            Select-Object -First 1
        if ($hit) { return $hit }
    }
    throw "$name not found. Install the Windows SDK (Visual Studio Installer > Individual components > Windows 11 SDK)."
}

# Draws icons\icon.png centred on a transparent canvas: unplated taskbar sizes and the wide tile.
Add-Type -AssemblyName System.Drawing
function Save-Icon([int]$width, [int]$height, [int]$iconSize, [string]$path) {
    $src = [System.Drawing.Image]::FromFile((Join-Path $icons "icon.png"))
    try {
        $bmp = New-Object System.Drawing.Bitmap $width, $height
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $g.Clear([System.Drawing.Color]::Transparent)
        $g.DrawImage($src, [int](($width - $iconSize) / 2), [int](($height - $iconSize) / 2), $iconSize, $iconSize)
        $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose(); $bmp.Dispose()
    } finally { $src.Dispose() }
}

# ---------- Version: Store needs four parts with the last one 0 ----------
$conf = Get-Content (Join-Path $root "src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json
if ($conf.version -notmatch '^\d+\.\d+\.\d+$') { throw "tauri.conf.json version must be MAJOR.MINOR.PATCH, got '$($conf.version)'" }
$version = "$($conf.version).0"
Write-Host "Koryx $version ($Arch) as $IdentityName" -ForegroundColor Cyan

# ---------- Build ----------
if (-not $SkipBuild) {
    Push-Location $root
    try {
        # tauri-build embeds icons\icon.ico at build-script time; force a rerun so a new logo is picked up.
        Remove-Item (Join-Path $root "src-tauri\target\$triple\release\build\koryx-*") -Recurse -Force -ErrorAction SilentlyContinue
        # tauri.cmd only exists when node_modules was installed on Windows (not copied from macOS).
        if (-not (Test-Path "node_modules\.bin\tauri.cmd")) { Invoke-Checked "npm" @("ci") }
        Invoke-Checked "rustup" @("target", "add", $triple)
        # --no-bundle: only the exe is needed (the UI is embedded); MSIX packing happens below.
        Invoke-Checked "npm" @("run", "tauri", "--", "build", "--no-bundle", "--target", $triple)
    } finally { Pop-Location }
}

$exe = Join-Path $root "src-tauri\target\$triple\release\koryx.exe"
if (-not (Test-Path $exe)) { throw "Missing build output: $exe" }

# ---------- Stage package layout ----------
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
$assets = Join-Path $stage "Assets"
New-Item -ItemType Directory -Path $assets | Out-Null
Copy-Item $exe -Destination $stage
foreach ($asset in @("StoreLogo.png", "Square44x44Logo.png", "Square150x150Logo.png", "Square310x310Logo.png")) {
    Copy-Item (Join-Path $icons $asset) -Destination $assets
}
Save-Icon 310 150 120 (Join-Path $assets "Wide310x150Logo.png")
# Unplated taskbar/Start icons; without them Windows draws the 44x44 logo on an accent-coloured plate.
foreach ($size in 16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256) {
    foreach ($form in "unplated", "lightunplated") {
        Save-Icon $size $size $size (Join-Path $assets "Square44x44Logo.targetsize-${size}_altform-$form.png")
    }
}

$manifest = Get-Content (Join-Path $PSScriptRoot "AppxManifest.xml") -Raw
$manifest = $manifest.Replace("{{IDENTITY_NAME}}", [Security.SecurityElement]::Escape($IdentityName))
$manifest = $manifest.Replace("{{PUBLISHER}}", [Security.SecurityElement]::Escape($Publisher))
$manifest = $manifest.Replace("{{PUBLISHER_DISPLAY_NAME}}", [Security.SecurityElement]::Escape($PublisherDisplayName))
$manifest = $manifest.Replace("{{VERSION}}", $version)
$manifest = $manifest.Replace("{{ARCH}}", $Arch)
if ($manifest -match '\{\{[A-Z_]+\}\}') { throw "Unfilled token in manifest: $($Matches[0])" }
[IO.File]::WriteAllText((Join-Path $stage "AppxManifest.xml"), $manifest, [Text.UTF8Encoding]::new($false))

# ---------- Resource index: lets Windows pick the targetsize/unplated icon variants ----------
$makepri = Find-SdkTool "makepri.exe"
$priConfig = Join-Path $outDir "priconfig.xml"
Invoke-Checked $makepri @("createconfig", "/cf", $priConfig, "/dq", "en-US", "/pv", "10.0.0", "/o")
Invoke-Checked $makepri @("new", "/pr", $stage, "/cf", $priConfig, "/of", (Join-Path $stage "resources.pri"), "/mn", (Join-Path $stage "AppxManifest.xml"), "/o")

# ---------- Pack ----------
$msix = Join-Path $outDir "Koryx_${version}_${Arch}.msix"
$makeappx = Find-SdkTool "makeappx.exe"
Invoke-Checked $makeappx @("pack", "/o", "/h", "SHA256", "/d", $stage, "/p", $msix)

# ---------- Size budget ----------
$sizeMB = [math]::Round((Get-Item $msix).Length / 1MB, 2)
if ($sizeMB -gt $MaxSizeMB) { throw "Package is $sizeMB MB, over the $MaxSizeMB MB budget." }
Write-Host "Package size: $sizeMB MB (budget $MaxSizeMB MB)" -ForegroundColor Green

# ---------- Optional self-signing for local install ----------
if ($Sign) {
    $cert = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert | Where-Object { $_.Subject -eq $Publisher } | Select-Object -First 1
    if (-not $cert) {
        Write-Host "Creating dev certificate '$Publisher' in CurrentUser\My"
        $cert = New-SelfSignedCertificate -Type Custom -Subject $Publisher -KeyUsage DigitalSignature `
            -FriendlyName "Koryx dev signing" -CertStoreLocation "Cert:\CurrentUser\My" `
            -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
    }
    $signtool = Find-SdkTool "signtool.exe"
    Invoke-Checked $signtool @("sign", "/fd", "SHA256", "/sha1", $cert.Thumbprint, $msix)
    $cer = Join-Path $outDir "Koryx-dev.cer"
    Export-Certificate -Cert $cert -FilePath $cer | Out-Null
    Write-Host ""
    Write-Host "Signed. To install, trust the dev certificate once (elevated PowerShell):" -ForegroundColor Yellow
    Write-Host "  Import-Certificate -FilePath `"$cer`" -CertStoreLocation Cert:\LocalMachine\TrustedPeople"
    Write-Host "then:"
    Write-Host "  Add-AppxPackage -Path `"$msix`""
}

Write-Host ""
Write-Host "MSIX: $msix" -ForegroundColor Green
