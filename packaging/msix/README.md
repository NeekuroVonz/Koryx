# Koryx MSIX packaging

Tauri bundles MSI/NSIS, not MSIX. So the Store package is built here from the plain release exe (`tauri build --no-bundle`; the UI is embedded in it) using the Windows SDK tools.

## Files

| File | Purpose |
|---|---|
| `AppxManifest.xml` | Template; `build-msix.ps1` fills identity, version and architecture |
| `build-msix.ps1` | Build, stage, generate icon variants, `makepri`, `makeappx`, size check, optional self-sign |
| `validate-msix.ps1` | Runs the Windows App Certification Kit (the Store's automated checks) |
| `store-listing.md` | Text to paste into Partner Center |
| `store-screenshots/` | Store screenshots captured from the installed MSIX on Windows 11 ARM64 (2560×1440, one 1920×1080) |
| `../../PRIVACY.md` | Privacy policy (host it and put its URL in Partner Center) |

Package identity (defaults in `build-msix.ps1`):

| Field | Value |
|---|---|
| Package/Identity/Name | `Nivyza.Koryx` |
| Package/Identity/Publisher | `CN=37D818F3-553D-4DBE-9ECF-F75ACD115491` |
| Package/Properties/PublisherDisplayName | `Nivyza` |

The only capability is `runFullTrust`, which every Win32/WebView2 app needs.

**Start with Windows** uses the manifest's `windows.startupTask` (`TaskId="KoryxStartup"`, off by default). The app turns it on through the WinRT `StartupTask` API. The registry Run key doesn't take effect for packaged apps, so `tauri-plugin-autostart` is only used for unpackaged dev builds. See `win_tools.rs`.

## Prerequisites (Windows 11, x64 or ARM64)

- Node.js 20+ and Rust stable (`rustup` adds the MSVC target automatically)
- Visual Studio 2022 Build Tools with "Desktop development with C++" (needed to compile the bundled SQLite)
- Windows 11 SDK, including the **App Certification Kit** (`makeappx`, `makepri`, `signtool`, `appcert`)

Clone the repo on Windows and run `npm ci` there. Don't copy `node_modules` over from macOS.

## Logo and icons

`app-icon.png` (1024×1024, transparent) in the repo root is the source logo. After changing it, run:

```powershell
npx tauri icon app-icon.png
Remove-Item -Recurse src-tauri\icons\android, src-tauri\icons\ios
```

That regenerates `icon.ico` (exe and tray), `StoreLogo.png` and the `Square*Logo.png` tiles. `build-msix.ps1` draws the wide tile and the unplated taskbar sizes from `icons\icon.png` on every build, so nothing else needs updating.

## Build

Local test package, self-signed:

```powershell
.\packaging\msix\build-msix.ps1 -Sign
```

Trust the dev certificate once (elevated PowerShell), then install. The script prints both commands:

```powershell
Import-Certificate -FilePath .\target-msix\Koryx-dev.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople
Add-AppxPackage -Path .\target-msix\Koryx_0.1.0.0_x64.msix
```

Store packages are unsigned (the Store signs them). Build both architectures:

```powershell
.\packaging\msix\build-msix.ps1 -Arch x64
.\packaging\msix\build-msix.ps1 -Arch arm64
```

Options:
- `-SkipBuild` repacks existing outputs.
- `-MaxSizeMB 12` is the budget; the build fails above it.
- The version comes from `src-tauri/tauri.conf.json`, with `.0` appended (Store rule).

## Verified so far (Windows 11 24H2 ARM64 VM, Nov 2026)

- `cargo test`: 5 passed. The release build and the ARM64 MSIX (2.81 MB) build, sign and install.
- Working live: tray popover anchored above the tray, all four tabs, clipboard history (text, files, image thumbnail), Alt+O snip with OCR copying the text, Alt+C picker with magnifier copying HEX, Alt+T pin and unpin with toast, window list with real icons, live Stats.
- Not covered in the VM: DDC/CI brightness (no physical monitor), per-app volume with real apps (only System sounds), Start with Windows across a reboot, WACK (App Certification Kit isn't installed there).

## Validate

```powershell
# Elevated PowerShell
.\packaging\msix\validate-msix.ps1 -Path .\target-msix\Koryx_0.1.0.0_x64.msix
```

Manual checks after `Add-AppxPackage`:
1. Start > Koryx launches with no window; the tray icon appears. Left-click opens the popover above the tray, and clicking elsewhere hides it.
2. Right-click the tray icon: Open Koryx, Keep Awake, Quick OCR, Color Picker, Start with Windows, Quit.
3. Copy text, a file in Explorer, and a screenshot (Win+Shift+S). Alt+V shows all three. Enter on an entry pastes it into the app you came from.
4. Alt+C picks a color and copies the HEX. Esc or right-click cancels.
5. Alt+O, drag over text: it's copied. Drag over a QR code: its content is copied. OCR needs an installed language with OCR (Settings > Time & language > Language & region).
6. Alt+T pins the active window on top, and a toast confirms. Press it again to unpin.
7. Hardware tab: the brightness slider changes an external monitor (DDC/CI must be on in the monitor's menu). Volume sliders change Spotify, Chrome and so on.
8. Tools > Settings > Start with Windows on. Sign out and back in: Koryx is in the tray. Settings > Apps > Startup lists it.
9. Keep Awake 30 min: the countdown runs and the screen doesn't sleep. It turns itself off at 0.
10. Uninstall: `Get-AppxPackage *Koryx* | Remove-AppxPackage`.

## Submit to the Microsoft Store

1. Partner Center > Apps and games > Koryx (name already reserved; identity is above).
2. Pricing and availability, Properties (category: **Utilities & tools**) and Age ratings questionnaire.
3. Host `PRIVACY.md` publicly (for example the GitHub file URL) and enter it as the privacy policy URL. It's required because Koryx stores clipboard content.
4. Packages: upload `Koryx_<version>_x64.msix` and `Koryx_<version>_arm64.msix` from `target-msix\`.
5. Store listings: paste from `store-listing.md` and upload the images in `store-screenshots/` in numbered order.
6. When asked about the `runFullTrust` restricted capability, paste the justification from `store-listing.md`.
7. Each later release: bump `version` in `src-tauri/tauri.conf.json` (the Store rejects a repeated version), rebuild both architectures, start a new submission.
