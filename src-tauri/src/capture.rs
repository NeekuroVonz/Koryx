//! Screen colour picker (low-level hooks + live loupe) and region snipping with offline
//! Windows OCR and QR decoding.

use crate::clipboard::{Db, write_text};
use crate::models::{AppError, AppResult, PickedColor, PickerFrame, SnipResult, blocking};
use crate::tray;
use image::{DynamicImage, RgbaImage};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow};
use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, HDC, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetCursorPos, GetMessageW, KBDLLHOOKSTRUCT, KillTimer, MSG, MSLLHOOKSTRUCT,
    PostQuitMessage, SetTimer, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_TIMER,
};

// ---------- Screen pixels ----------

/// Draws into a 32-bit top-down DIB and returns it as RGBA. `draw` gets (memory DC, screen DC).
pub fn render(
    width: i32,
    height: i32,
    draw: impl FnOnce(HDC, HDC) -> windows::core::Result<()>,
) -> AppResult<RgbaImage> {
    if width <= 0 || height <= 0 {
        return Err(AppError::invalid("Empty capture area"));
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let pixels = unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let mut bits = std::ptr::null_mut();
        let result = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            .map_err(AppError::from)
            .and_then(|dib| {
                let old = SelectObject(mem, dib.into());
                let drawn = draw(mem, screen);
                let _ = GdiFlush();
                let px = std::slice::from_raw_parts(bits as *const u8, (width * height * 4) as usize).to_vec();
                SelectObject(mem, old);
                let _ = DeleteObject(dib.into());
                drawn?;
                Ok(px)
            });
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        result?
    };
    let mut pixels = pixels;
    pixels.chunks_exact_mut(4).for_each(|p| p.swap(0, 2)); // BGRA -> RGBA
    RgbaImage::from_raw(width as u32, height as u32, pixels).ok_or_else(|| AppError::invalid("Bad bitmap size"))
}

/// Copies a rectangle of the desktop in physical pixels (all monitors share one space).
pub fn grab(x: i32, y: i32, width: i32, height: i32) -> AppResult<RgbaImage> {
    let mut img = render(width, height, |dc, screen| unsafe {
        BitBlt(dc, 0, 0, width, height, Some(screen), x, y, SRCCOPY | CAPTUREBLT)
    })?;
    img.pixels_mut().for_each(|p| p.0[3] = 255); // BitBlt leaves alpha undefined
    Ok(img)
}

fn hex(p: [u8; 4]) -> String {
    format!("#{:02X}{:02X}{:02X}", p[0], p[1], p[2])
}

// ---------- Colour picker ----------

const GRID: i32 = 11;
const LOUPE: (f64, f64) = (168.0, 240.0);
const RECENT_KEY: &str = "colors.recent";
const RECENT_MAX: usize = 12;

static PICKING: AtomicBool = AtomicBool::new(false);
/// Written by the mouse hook: Some(point) = picked, None = cancelled.
static PICKED: Mutex<Option<POINT>> = Mutex::new(None);

pub fn start_picker(app: &AppHandle) {
    if PICKING.swap(true, Ordering::SeqCst) {
        return;
    }
    tray::hide_popover(app);
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("koryx-picker".into()).spawn(move || {
        let result = pick(&app);
        PICKING.store(false, Ordering::SeqCst);
        if let Some(loupe) = app.get_webview_window("picker") {
            tray::hide_raw(&loupe);
        }
        match result.and_then(|c| match c {
            Some(color) => write_text(&app, &color.hex).map(|_| Some(color)),
            None => Ok(None),
        }) {
            Ok(Some(color)) => {
                remember_color(&app, &color.hex);
                tray::toast(&app, format!("Copied {}", color.hex));
                let _ = app.emit("color-picked", &color);
            }
            Ok(None) => {}
            Err(e) => tray::toast(&app, e.to_string()),
        }
    });
    if spawned.is_err() {
        PICKING.store(false, Ordering::SeqCst);
    }
}

/// Runs a message loop with low-level mouse/keyboard hooks: left click picks (and is
/// swallowed so the app underneath doesn't get it), right click or Esc cancels.
/// A 33 ms thread timer drives the loupe; nothing runs between messages.
fn pick(app: &AppHandle) -> AppResult<Option<PickedColor>> {
    let loupe = tray::aux_window(app, "picker", "#/picker", LOUPE, None)?;
    loupe.set_ignore_cursor_events(true)?;
    *PICKED.lock().unwrap_or_else(PoisonError::into_inner) = None;
    unsafe {
        let module = GetModuleHandleW(None)?;
        let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), Some(module.into()), 0)?;
        let keys = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_hook), Some(module.into()), 0);
        let timer = SetTimer(None, 0, 33, None);
        update_loupe(app, &loupe);
        let _ = tray::show_no_activate(&loupe);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_TIMER {
                update_loupe(app, &loupe);
            }
        }
        let _ = KillTimer(None, timer);
        let _ = UnhookWindowsHookEx(mouse);
        if let Ok(keys) = keys {
            let _ = UnhookWindowsHookEx(keys);
        }
    }
    let Some(pt) = PICKED.lock().unwrap_or_else(PoisonError::into_inner).take() else {
        return Ok(None);
    };
    let [r, g, b, _] = grab(pt.x, pt.y, 1, 1)?.get_pixel(0, 0).0;
    Ok(Some(PickedColor::from_rgb(r, g, b)))
}

unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        match wparam.0 as u32 {
            WM_LBUTTONDOWN => {
                let pt = unsafe { (*(lparam.0 as *const MSLLHOOKSTRUCT)).pt };
                *PICKED.lock().unwrap_or_else(PoisonError::into_inner) = Some(pt);
                unsafe { PostQuitMessage(0) };
                return LRESULT(1);
            }
            WM_RBUTTONDOWN => {
                unsafe { PostQuitMessage(0) };
                return LRESULT(1);
            }
            WM_LBUTTONUP | WM_RBUTTONUP => return LRESULT(1),
            _ => {}
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn key_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && wparam.0 as u32 == WM_KEYDOWN {
        let key = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if key.vkCode == u32::from(VK_ESCAPE.0) {
            unsafe { PostQuitMessage(0) };
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn update_loupe(app: &AppHandle, loupe: &WebviewWindow) {
    let mut pt = POINT::default();
    if unsafe { GetCursorPos(&mut pt) }.is_err() {
        return;
    }
    let half = GRID / 2;
    let Ok(img) = grab(pt.x - half, pt.y - half, GRID, GRID) else { return };
    let [r, g, b, _] = img.get_pixel(half as u32, half as u32).0;
    let frame = PickerFrame {
        x: pt.x,
        y: pt.y,
        color: PickedColor::from_rgb(r, g, b),
        pixels: img.pixels().map(|p| hex(p.0)).collect(),
    };
    let _ = app.emit_to("picker", "picker-frame", &frame);

    // Follow the cursor, flipping to the other side near a monitor edge.
    if let (Ok(size), Ok(Some(monitor))) = (loupe.outer_size(), loupe.monitor_from_point(pt.x as f64, pt.y as f64)) {
        let gap = (24.0 * monitor.scale_factor()) as i32;
        let (w, h) = (size.width as i32, size.height as i32);
        let right = monitor.position().x + monitor.size().width as i32;
        let bottom = monitor.position().y + monitor.size().height as i32;
        let x = if pt.x + gap + w > right { pt.x - gap - w } else { pt.x + gap };
        let y = if pt.y + gap + h > bottom { pt.y - gap - h } else { pt.y + gap };
        let _ = loupe.set_position(PhysicalPosition::new(x, y));
    }
}

fn remember_color(app: &AppHandle, hex: &str) {
    let db = app.state::<Db>();
    let mut recent = recent(&db);
    recent.retain(|c| c != hex);
    recent.insert(0, hex.to_string());
    recent.truncate(RECENT_MAX);
    if let Ok(json) = serde_json::to_string(&recent) {
        let _ = db.set_setting(RECENT_KEY, &json);
    }
}

fn recent(db: &Db) -> Vec<String> {
    db.setting(RECENT_KEY).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

#[tauri::command]
pub fn picker_start(app: AppHandle) {
    start_picker(&app);
}

#[tauri::command]
pub fn recent_colors(db: tauri::State<'_, Db>) -> Vec<String> {
    recent(&db)
}

// ---------- Snip: OCR + QR ----------

/// Opens the transparent overlay on the monitor under the cursor; the UI draws the
/// selection and calls `snip_finish` with it (or `snip_cancel`).
pub fn start_snip(app: &AppHandle) {
    tray::hide_popover(app);
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = open_snip(&app) {
            tray::toast(&app, e.to_string());
        }
    });
}

fn open_snip(app: &AppHandle) -> AppResult<()> {
    let overlay = tray::aux_window(app, "overlay", "#/snip", (800.0, 600.0), None)?;
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt)? };
    let monitor = match overlay.monitor_from_point(pt.x as f64, pt.y as f64)? {
        Some(m) => m,
        None => overlay.primary_monitor()?.ok_or_else(|| AppError::invalid("No display found"))?,
    };
    overlay.set_position(*monitor.position())?;
    overlay.set_size(*monitor.size())?;
    overlay.show()?;
    overlay.set_focus()?;
    app.emit_to("overlay", "snip-start", ())?;
    Ok(())
}

#[tauri::command]
pub fn snip_start(app: AppHandle) {
    start_snip(&app);
}

#[tauri::command]
pub fn snip_cancel(app: AppHandle) {
    if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.hide();
    }
}

/// `x`, `y`, `width`, `height` are CSS pixels inside the overlay. Copies the QR payload
/// if one was found, else the recognised text, and returns both.
#[tauri::command]
pub async fn snip_finish(app: AppHandle, x: f64, y: f64, width: f64, height: f64) -> AppResult<SnipResult> {
    let overlay = app
        .get_webview_window("overlay")
        .ok_or_else(|| AppError::invalid("No snip in progress"))?;
    let scale = overlay.scale_factor()?;
    let origin = overlay.inner_position()?;
    overlay.hide()?;
    let left = origin.x + (x.max(0.0) * scale).round() as i32;
    let top = origin.y + (y.max(0.0) * scale).round() as i32;
    let (w, h) = ((width * scale).round() as i32, (height * scale).round() as i32);
    if w < 4 || h < 4 {
        return Err(AppError::invalid("Drag across the text or QR code you want to capture."));
    }
    // The overlay is already hidden, so failures must surface as a toast to be seen.
    let toast_app = app.clone();
    blocking(move || {
        // Let DWM drop the overlay from the screen before reading pixels.
        std::thread::sleep(Duration::from_millis(120));
        let img = grab(left, top, w, h)?;
        let qr = decode_qr(&img);
        let text = match ocr::recognize(DynamicImage::ImageRgba8(img)) {
            Ok(text) => text,
            // A QR result is still useful when no OCR language pack is installed.
            Err(_) if !qr.is_empty() => String::new(),
            Err(e) => return Err(e),
        };
        let copied = qr.first().cloned().unwrap_or_else(|| text.trim().to_string());
        if copied.is_empty() {
            tray::toast(&app, "No text or QR code found");
        } else {
            write_text(&app, &copied)?;
            tray::toast(
                &app,
                if qr.is_empty() { format!("Copied {} characters", copied.chars().count()) } else { "Copied QR code".into() },
            );
        }
        let result = SnipResult { text, qr };
        let _ = app.emit_to("main", "snip-result", &result);
        Ok(result)
    })
    .await
    .inspect_err(|e| tray::toast(&toast_app, e.to_string()))
}

fn decode_qr(img: &RgbaImage) -> Vec<String> {
    let luma = image::imageops::grayscale(img);
    let mut prepared =
        rqrr::PreparedImage::prepare_from_greyscale(luma.width() as usize, luma.height() as usize, |x, y| {
            luma.get_pixel(x as u32, y as u32).0[0]
        });
    prepared
        .detect_grids()
        .into_iter()
        .filter_map(|grid| grid.decode().ok().map(|(_, text)| text))
        .collect()
}

mod ocr {
    use crate::models::{AppError, AppResult};
    use image::DynamicImage;
    use image::imageops::FilterType;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;

    /// Uses every OCR language installed for the user's Windows profile.
    pub fn recognize(img: DynamicImage) -> AppResult<String> {
        let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| {
            AppError::Unsupported(
                "No Windows OCR language is installed. Add one in Settings > Time & language > \
                 Language & region > (language) > Language options > Optical character recognition."
                    .into(),
            )
        })?;
        // Small UI text recognises far better at 2×.
        let img = if img.height() < 120 { img.resize(img.width() * 2, img.height() * 2, FilterType::CatmullRom) } else { img };
        let max = OcrEngine::MaxImageDimension()?;
        let img = if img.width() > max || img.height() > max { img.resize(max, max, FilterType::Triangle) } else { img };
        let (w, h) = (img.width(), img.height());
        let mut bgra = img.into_rgba8().into_raw();
        bgra.chunks_exact_mut(4).for_each(|px| px.swap(0, 2));

        let writer = DataWriter::new()?;
        writer.WriteBytes(&bgra)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, w as i32, h as i32)?;
        let result = engine.RecognizeAsync(&bitmap)?.join()?;
        // OcrResult::Text() joins lines with spaces; keep the real line breaks.
        let mut text = String::new();
        for line in result.Lines()? {
            text.push_str(&line.Text()?.to_string_lossy());
            text.push('\n');
        }
        Ok(text)
    }
}
