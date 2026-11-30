# Koryx: Microsoft Store listing

Paste into Partner Center > Koryx > Submission > Store listings > English (United States).

## Images (Store listings page)

| Partner Center slot | File |
|---|---|
| Screenshots > Desktop (upload in this order) | `store-screenshots/01-clipboard-history.png`, `02-tools.png`, `03-screen-ocr.png`, `04-color-picker.png`, `05-live-stats.png` |
| Store logos > 9:16 Poster art | `store-art/poster-art-1440x2160.png` |
| Store logos > 1:1 Box art | `store-art/box-art-2160x2160.png` |
| Store display images > 1:1 App tile icon 300×300 | `store-art/tile-300x300.png` |
| Store display images > 150×150 | `store-art/tile-150x150.png` |
| Store display images > 71×71 | `store-art/tile-71x71.png` |
| Windows and Xbox image > 16:9 Super hero art | `store-art/super-hero-art-3840x2160.png` |
| Xbox images, trailers | leave empty (desktop-only app) |

Rebuild the art after changing the logo or screenshots: `python3 packaging/msix/make-store-art.py`.

## Product name
Koryx

## Short title
Koryx

## Voice title
Koryx

## Short description
Clipboard history, screen text and QR capture, color picker and system controls, right in your tray.

## Description
Koryx lives in the Windows 11 system tray and keeps the small tools you reach for all day one click or one shortcut away. It runs on your PC with no account and nothing uploaded.

Clipboard history and snippets (Alt+V)
• Your last 100 copies: text, files and image thumbnails
• Instant search, pin favorites, paste as plain text
• Save reusable snippets for emails, addresses or prompts

Screen text and QR capture (Alt+O)
• Drag over any part of the screen to copy its text, using the OCR built into Windows, in every language you have installed
• Reads QR codes too, and opens links in one click

Color picker (Alt+C)
• A magnified loupe follows your cursor
• One click copies HEX; RGB and HSL are a click away
• Keeps your recent colors

Window tools
• Keep any window always on top from a list, or press Alt+T
• Keep Awake stops the screen from sleeping indefinitely, or for 30 minutes, 1 hour or 2 hours, then turns itself off

Hardware controls
• Change external monitor brightness with a slider (DDC/CI)
• Set the volume of each app separately, or mute it

Live stats
• CPU, memory and network speed in the tray tooltip and the Stats tab

You can change every shortcut. Koryx follows your light or dark Windows theme and can start with Windows if you want it to.

## What's new in this version
First release.

## Product features
Clipboard history of your last 100 copies with search and pinning
Paste any entry as plain text into the app you were using
Reusable text snippets
Copy text from anywhere on screen with built-in Windows OCR
Scan QR codes on screen and open their links
Color picker with magnifier; copies HEX, RGB or HSL
Pin any window always on top (Alt+T)
Keep Awake with 30 min, 1 hour, 2 hour or indefinite timers
External monitor brightness slider (DDC/CI)
Per-app volume and mute
Live CPU, memory and network stats in the tray
Shortcuts you can change, light and dark themes, optional start with Windows

## Search terms (up to 7)
clipboard manager
screen ocr
color picker
always on top
keep awake
monitor brightness
volume mixer

## Category
Utilities & tools

## Privacy policy URL
Public URL of `PRIVACY.md`, e.g. https://github.com/NeekuroVonz/Koryx/blob/main/PRIVACY.md

## Restricted capability justification (runFullTrust)
Koryx is a Win32 desktop app built with Tauri and WebView2, so it needs runFullTrust to run. It uses standard Win32 APIs that only full-trust desktop apps can call: the clipboard format listener (clipboard history), RegisterHotKey (global shortcuts), BitBlt screen capture (OCR and color picker), Core Audio sessions (per-app volume), DDC/CI (monitor brightness) and SetWindowPos (always on top). It has no other restricted capabilities.

## Notes for certification
Koryx starts in the system tray with no window. Click the tray icon (bottom-right, near the clock) to open it. Shortcuts: Alt+V clipboard, Alt+O screen text capture, Alt+C color picker, Alt+T pin the active window on top. Start with Windows is off until the user turns it on.
