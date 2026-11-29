# Koryx

A lightweight Windows 11 system-tray utility suite built with Tauri v2 and Rust, shipped through the Microsoft Store (MSIX).

- **Clipboard history and snippets**: last 100 entries (text, files, image thumbnails) in SQLite, pinning, search, plain-text paste. Alt+V opens it.
- **Screen OCR and QR**: drag over any region, read with offline Windows OCR plus `rqrr`. Alt+O.
- **Color picker**: live loupe, copies HEX (RGB and HSL are returned too), keeps recent swatches. Alt+C.
- **Always on top**: pin any window from a list, or press Alt+T on the window in front.
- **Keep Awake**: indefinite, 30 min, 1 h or 2 h. Turns itself off when the time runs out.
- **Hardware**: external monitor brightness over DDC/CI, and a per-app volume mixer.
- **Stats**: CPU, RAM and network speed in the tray tooltip and the Stats tab.

## Status

| Phase | State |
|---|---|
| 1. Scaffolding and config | done |
| 2. Rust backend (`src-tauri/src/`) | done; `cargo test` passes on Windows 11 ARM64 |
| 3. Fluent popover UI (`src/`) | done; tested in the installed app on Windows 11 |
| 4. MSIX packaging (`packaging/msix/`) | done; ARM64 package built, installed and tested on Windows 11. See [packaging/msix/README.md](packaging/msix/README.md) |

## Build (Windows only)

Prerequisites: Rust (MSVC toolchain), Node 20+, Visual Studio Build Tools with the C++ workload. WebView2 ships with Windows 11.

```bash
npm install
npm run tauri dev
npm run tauri build
```

The crate stops with `compile_error!` on any OS other than Windows. On macOS or Linux, `npm run dev` still runs the UI in a browser against an in-memory mock (`src/lib/mock.ts`).

Store package: `.\packaging\msix\build-msix.ps1`.

## Microsoft Store identity

`packaging/msix/build-msix.ps1` uses these by default:

| Field | Value |
|---|---|
| Package/Identity/Name | `Nivyza.Koryx` |
| Package/Identity/Publisher | `CN=37D818F3-553D-4DBE-9ECF-F75ACD115491` |
| Package/Properties/PublisherDisplayName | `Nivyza` |
| `windows.startupTask` TaskId | `KoryxStartup` (must match `STARTUP_TASK_ID` in `win_tools.rs`) |

## Backend layout

| Module | Responsibility |
|---|---|
| `lib.rs` | Plugins, managed state, background threads, command registration |
| `models.rs` | `AppError`, helpers, every payload sent to the UI |
| `tray.rs` | Tray menu, popover anchoring and auto-hide, toast and helper windows |
| `hotkeys.rs` | Global shortcuts you can rebind (saved in SQLite); conflicts are reported for each binding |
| `clipboard.rs` | `AddClipboardFormatListener` watcher, SQLite history, snippets, paste |
| `hardware.rs` | DDC/CI brightness (dxva2), Core Audio session volume and mute |
| `win_tools.rs` | Window pinning, Keep Awake thread, StartupTask (MSIX) or registry autostart (dev builds) |
| `capture.rs` | Screen capture, color picker hooks and loupe, snip overlay, OCR, QR |
| `monitor.rs` | `sysinfo` telemetry every 2 s |

### Frontend contract

Window routes: `index.html` (popover), `#/snip`, `#/picker`, `#/toast`. The first toast message is set in `window.__KORYX_TOAST__`.

Events: `navigate` (tab name), `telemetry`, `clipboard-changed`, `keep-awake`, `snip-start`, `snip-result`, `picker-frame`, `color-picked`, `toast`.
