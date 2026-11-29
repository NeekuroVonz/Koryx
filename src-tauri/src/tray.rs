//! Tray icon + context menu, the popover anchored above the taskbar, and the small
//! helper windows (toast, loupe, snip overlay) that Rust creates on first use.

use crate::models::{AppError, AppResult};
use crate::{capture, win_tools};
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent, Wry,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow};

pub const TRAY_ID: &str = "koryx";
const POPOVER: &str = "main";
/// Gap between the popover and the taskbar / screen edge, in logical px.
const MARGIN: f64 = 12.0;
const TOAST_SIZE: (f64, f64) = (320.0, 56.0);
const TOAST_FOR: Duration = Duration::from_millis(1600);

#[derive(Default)]
pub struct PopoverState {
    hidden_at: Mutex<Option<Instant>>,
    /// Window that was in front before the popover opened; paste targets it.
    previous: AtomicIsize,
}

pub struct TrayMenu {
    keep_awake: CheckMenuItem<Wry>,
    autostart: CheckMenuItem<Wry>,
}

pub fn create(app: &AppHandle) -> AppResult<()> {
    let open = MenuItem::with_id(app, "open", "Open Koryx", true, None::<&str>)?;
    let keep_awake =
        CheckMenuItem::with_id(app, "keep_awake", "Keep Awake: Off", true, false, None::<&str>)?;
    let ocr = MenuItem::with_id(app, "ocr", "Quick OCR", true, None::<&str>)?;
    let picker = MenuItem::with_id(app, "picker", "Color Picker", true, None::<&str>)?;
    let autostart =
        CheckMenuItem::with_id(app, "autostart", "Start with Windows", true, false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &PredefinedMenuItem::separator(app)?,
            &keep_awake,
            &ocr,
            &picker,
            &PredefinedMenuItem::separator(app)?,
            &autostart,
            &quit,
        ],
    )?;
    let icon = app
        .default_window_icon()
        .cloned()
        .ok_or_else(|| AppError::invalid("Missing app icon"))?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("Koryx")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_popover(app, None),
            "keep_awake" => {
                let app = app.clone();
                std::thread::spawn(move || {
                    if app.state::<win_tools::KeepAwake>().status().active {
                        win_tools::stop_keep_awake(&app);
                    } else {
                        win_tools::start_keep_awake(&app, None);
                    }
                });
            }
            "ocr" => capture::start_snip(app),
            "picker" => capture::start_picker(app),
            "autostart" => {
                let app = app.clone();
                // StartupTask is async WinRT; keep it off the event loop.
                std::thread::spawn(move || {
                    let enable = !win_tools::autostart_enabled(&app);
                    if let Err(e) = win_tools::set_autostart(&app, enable) {
                        toast(&app, e.to_string());
                    }
                    sync_autostart(&app);
                });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_popover(tray.app_handle());
            }
        })
        .build(app)?;

    app.manage(TrayMenu {
        keep_awake,
        autostart,
    });
    let app = app.clone();
    std::thread::spawn(move || sync_autostart(&app));
    Ok(())
}

/// Mirrors the Keep Awake state into the tray menu.
pub fn sync_keep_awake(app: &AppHandle, active: bool) {
    if let Some(menu) = app.try_state::<TrayMenu>() {
        let _ = menu.keep_awake.set_checked(active);
        let _ = menu
            .keep_awake
            .set_text(if active { "Keep Awake: On" } else { "Keep Awake: Off" });
    }
}

/// Mirrors the autostart state into the tray menu. Blocks on WinRT: call off the event loop.
pub fn sync_autostart(app: &AppHandle) {
    let enabled = win_tools::autostart_enabled(app);
    if let Some(menu) = app.try_state::<TrayMenu>() {
        let _ = menu.autostart.set_checked(enabled);
    }
}

/// Win11 rounds borderless windows only when asked.
pub fn style_popover(app: &AppHandle) -> AppResult<()> {
    if let Some(win) = app.get_webview_window(POPOVER) {
        let pref = DWMWCP_ROUND;
        unsafe {
            DwmSetWindowAttribute(
                hwnd(&win)?,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &pref as *const _ as *const c_void,
                size_of_val(&pref) as u32,
            )?;
        }
    }
    Ok(())
}

pub fn toggle_popover(app: &AppHandle) {
    let Some(win) = app.get_webview_window(POPOVER) else { return };
    if win.is_visible().unwrap_or(false) {
        hide_popover(app);
        return;
    }
    // A tray click first blurs (and so hides) an open popover; don't reopen it on that same click.
    let state = app.state::<PopoverState>();
    let just_hidden = state
        .hidden_at
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some_and(|t| t.elapsed() < Duration::from_millis(300));
    if !just_hidden {
        show_popover(app, None);
    }
}

/// Opens the popover above the tray. `tab` asks the UI to switch tabs (e.g. "clipboard").
pub fn show_popover(app: &AppHandle, tab: Option<&str>) {
    let Some(win) = app.get_webview_window(POPOVER) else { return };
    let front = unsafe { GetForegroundWindow() };
    if !front.is_invalid() && win_tools::window_pid(front) != std::process::id() {
        app.state::<PopoverState>()
            .previous
            .store(front.0 as isize, Ordering::Relaxed);
    }
    if let Err(e) = anchor(&win) {
        eprintln!("popover position: {e}");
    }
    let _ = win.show();
    let _ = win.set_focus();
    if let Some(tab) = tab {
        let _ = app.emit_to(POPOVER, "navigate", tab);
    }
}

/// Hides the popover and returns the window that was in front before it opened.
pub fn hide_popover(app: &AppHandle) -> Option<HWND> {
    if let Some(win) = app.get_webview_window(POPOVER) {
        let _ = win.hide();
    }
    let prev = app.state::<PopoverState>().previous.load(Ordering::Relaxed);
    (prev != 0).then_some(HWND(prev as *mut c_void))
}

/// Bottom-right of the primary monitor's work area, i.e. just above the tray.
fn anchor(win: &WebviewWindow) -> AppResult<()> {
    let monitor = win
        .primary_monitor()?
        .ok_or_else(|| AppError::invalid("No display found"))?;
    let area = monitor.work_area();
    let size = win.outer_size()?;
    let margin = (MARGIN * monitor.scale_factor()).round() as i32;
    win.set_position(PhysicalPosition::new(
        area.position.x + area.size.width as i32 - size.width as i32 - margin,
        area.position.y + area.size.height as i32 - size.height as i32 - margin,
    ))?;
    Ok(())
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() == POPOVER && matches!(event, WindowEvent::Focused(false)) {
        let _ = window.hide();
        *window
            .state::<PopoverState>()
            .hidden_at
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    }
}

#[tauri::command]
pub fn popover_hide(app: AppHandle) {
    hide_popover(&app);
}

// ---------- Helper windows ----------

/// Gets or lazily builds a hidden borderless helper window that loads `route` of the SPA.
/// Lazy so idle Koryx carries one webview, not four. Call off the event loop thread.
pub fn aux_window(
    app: &AppHandle,
    label: &str,
    route: &str,
    size: (f64, f64),
    init_script: Option<String>,
) -> AppResult<WebviewWindow> {
    if let Some(win) = app.get_webview_window(label) {
        return Ok(win);
    }
    let mut builder =
        WebviewWindowBuilder::new(app, label, WebviewUrl::App(format!("index.html{route}").into()))
            .title("Koryx")
            .inner_size(size.0, size.1)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .focused(false)
            .visible(false);
    if let Some(script) = init_script {
        builder = builder.initialization_script(script);
    }
    Ok(builder.build()?)
}

/// Shows a window without taking focus from the app the user is working in.
pub fn show_no_activate(win: &WebviewWindow) -> AppResult<()> {
    unsafe {
        let _ = ShowWindow(hwnd(win)?, SW_SHOWNOACTIVATE);
    }
    Ok(())
}

/// Counterpart of `show_no_activate`: Tauri's `hide()` is a no-op for a window it never saw shown.
pub fn hide_raw(win: &WebviewWindow) {
    if let Ok(hwnd) = hwnd(win) {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

/// Tauri links its own `windows` crate version; the HWND pointer is the same.
pub fn hwnd(win: &WebviewWindow) -> AppResult<HWND> {
    Ok(HWND(win.hwnd()?.0 as *mut c_void))
}

static TOAST_GEN: AtomicU64 = AtomicU64::new(0);

/// Brief non-focusing message above the tray (pin feedback, "Copied #FF0000", errors).
pub fn toast(app: &AppHandle, message: impl Into<String>) {
    let app = app.clone();
    let message = message.into();
    std::thread::spawn(move || {
        let generation = TOAST_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let shown = (|| -> AppResult<()> {
            // A brand-new webview can't hear the event yet, so seed the first message.
            let seed = format!(
                "window.__KORYX_TOAST__ = {};",
                serde_json::to_string(&message).unwrap_or_default()
            );
            let win = aux_window(&app, "toast", "#/toast", TOAST_SIZE, Some(seed))?;
            app.emit_to("toast", "toast", &message)?;
            anchor(&win)?;
            show_no_activate(&win)
        })();
        if let Err(e) = shown {
            eprintln!("toast: {e}");
            return;
        }
        std::thread::sleep(TOAST_FOR);
        // Only the latest toast hides the window.
        if TOAST_GEN.load(Ordering::SeqCst) == generation {
            if let Some(win) = app.get_webview_window("toast") {
                hide_raw(&win);
            }
        }
    });
}
