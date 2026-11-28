//! Always-on-top window pinning, Keep Awake (caffeine) with timers, and Start with Windows.

use crate::capture::render;
use crate::models::{AppError, AppResult, KeepAwakeStatus, WindowInfo, encode_png, now_ms, png_data_url};
use crate::tray;
use std::ffi::c_void;
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Win32::Foundation::{APPMODEL_ERROR_NO_PACKAGE, CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DI_NORMAL, DrawIconEx, EnumWindows, GCLP_HICON, GCLP_HICONSM, GW_OWNER, GWL_EXSTYLE,
    GetClassLongPtrW, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, HICON, HWND_NOTOPMOST,
    HWND_TOPMOST, ICON_BIG, ICON_SMALL2, IsWindow, IsWindowVisible, SMTO_ABORTIFHUNG,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SendMessageTimeoutW, SetWindowPos, WM_GETICON,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};
use windows::core::{BOOL, HSTRING, PWSTR};

// ---------- Window pinning ----------

pub fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

pub fn process_name(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        ok.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned())
    }
}

fn title(hwnd: HWND) -> String {
    let mut buf = vec![0u16; unsafe { GetWindowTextLengthW(hwnd) } as usize + 1];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..len.min(buf.len())])
}

fn is_topmost(hwnd: HWND) -> bool {
    (unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32) & WS_EX_TOPMOST.0 != 0
}

fn set_topmost(hwnd: HWND, on: bool) -> AppResult<()> {
    let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe { SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)? };
    Ok(())
}

/// Windows the user would see in Alt+Tab: visible, titled, unowned, not tool windows,
/// not cloaked (suspended UWP / other virtual desktops), and not Koryx itself.
fn is_app_window(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || GetWindowTextLengthW(hwnd) == 0 {
            return false;
        }
        if GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid()) {
            return false;
        }
        if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut c_void, 4);
        cloaked == 0 && window_pid(hwnd) != std::process::id()
    }
}

fn is_shell(hwnd: HWND) -> bool {
    let mut buf = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
    matches!(
        String::from_utf16_lossy(&buf[..len]).as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}

fn window_icon(hwnd: HWND) -> Option<String> {
    const SIZE: i32 = 32;
    let mut icon = HICON::default();
    for kind in [ICON_SMALL2, ICON_BIG] {
        let mut result = 0usize;
        // Hung apps never answer WM_GETICON; don't let one freeze the list.
        let answered = unsafe {
            SendMessageTimeoutW(hwnd, WM_GETICON, WPARAM(kind as usize), LPARAM(0), SMTO_ABORTIFHUNG, 50, Some(&mut result))
        };
        if answered.0 != 0 && result != 0 {
            icon = HICON(result as *mut c_void);
            break;
        }
    }
    for slot in [GCLP_HICONSM, GCLP_HICON] {
        if icon.is_invalid() {
            icon = HICON(unsafe { GetClassLongPtrW(hwnd, slot) } as *mut c_void);
        }
    }
    if icon.is_invalid() {
        return None;
    }
    let mut img = render(SIZE, SIZE, |dc, _| unsafe { DrawIconEx(dc, 0, 0, icon, SIZE, SIZE, 0, None, DI_NORMAL) }).ok()?;
    // Pre-Vista icons draw with no alpha at all; show them opaque instead of invisible.
    if img.pixels().all(|p| p.0[3] == 0) {
        img.pixels_mut().for_each(|p| p.0[3] = 255);
    }
    encode_png(&img).ok().map(|png| png_data_url(&png))
}

#[tauri::command]
pub async fn window_list() -> AppResult<Vec<WindowInfo>> {
    crate::models::blocking(|| {
        unsafe extern "system" fn push(hwnd: HWND, data: LPARAM) -> BOOL {
            unsafe { (*(data.0 as *mut Vec<isize>)).push(hwnd.0 as isize) };
            true.into()
        }
        let mut all: Vec<isize> = Vec::new();
        unsafe { EnumWindows(Some(push), LPARAM(&mut all as *mut _ as isize))? };
        Ok(all
            .into_iter()
            .map(|h| HWND(h as *mut c_void))
            .filter(|&h| is_app_window(h))
            .map(|h| WindowInfo {
                hwnd: h.0 as isize,
                title: title(h),
                process: process_name(window_pid(h)).unwrap_or_default(),
                icon: window_icon(h),
                topmost: is_topmost(h),
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub fn window_set_topmost(hwnd: isize, topmost: bool) -> AppResult<()> {
    let hwnd = HWND(hwnd as *mut c_void);
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return Err(AppError::invalid("That window was closed."));
    }
    set_topmost(hwnd, topmost)
}

/// Alt+T: flip always-on-top for whatever window is in front.
pub fn toggle_foreground_topmost(app: &AppHandle) {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_invalid() || window_pid(hwnd) == std::process::id() || is_shell(hwnd) {
        tray::toast(app, "No window to pin");
        return;
    }
    let on = !is_topmost(hwnd);
    let message = match set_topmost(hwnd, on) {
        Ok(()) => format!("{} {}", if on { "Pinned on top:" } else { "Unpinned:" }, title(hwnd)),
        // Usually an elevated (admin) window, which a normal app may not reorder.
        Err(e) => format!("Couldn't pin this window: {e}"),
    };
    tray::toast(app, message);
}

// ---------- Keep Awake ----------

struct Session {
    id: u64,
    until: Option<i64>,
    /// Dropping this wakes the worker thread, which then releases the execution state.
    _stop: Sender<()>,
}

#[derive(Default)]
pub struct KeepAwake {
    session: Mutex<Option<Session>>,
    next_id: Mutex<u64>,
}

impl KeepAwake {
    fn lock(&self) -> MutexGuard<'_, Option<Session>> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn status(&self) -> KeepAwakeStatus {
        let session = self.lock();
        KeepAwakeStatus { active: session.is_some(), until: session.as_ref().and_then(|s| s.until) }
    }
}

fn notify_keep_awake(app: &AppHandle) {
    let status = app.state::<KeepAwake>().status();
    tray::sync_keep_awake(app, status.active);
    let _ = app.emit_to("main", "keep-awake", &status);
}

/// Keeps the display and system awake for `minutes`, or until stopped when None.
/// SetThreadExecutionState is per thread, so a dedicated thread holds it and sleeps
/// on a channel until the timer runs out or the session is replaced or stopped.
pub fn start_keep_awake(app: &AppHandle, minutes: Option<u32>) {
    let state = app.state::<KeepAwake>();
    let id = {
        let mut next = state.next_id.lock().unwrap_or_else(PoisonError::into_inner);
        *next += 1;
        *next
    };
    let duration = minutes.map(|m| Duration::from_secs(u64::from(m) * 60));
    let (stop, wait) = mpsc::channel::<()>();
    let until = duration.map(|d| now_ms() + d.as_millis() as i64);
    // Replacing the old session drops its sender, which ends its thread.
    *state.lock() = Some(Session { id, until, _stop: stop });

    let app_for_thread = app.clone();
    let spawned = std::thread::Builder::new().name("koryx-keep-awake".into()).spawn(move || {
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED) };
        let expired = match duration {
            Some(d) => matches!(wait.recv_timeout(d), Err(RecvTimeoutError::Timeout)),
            None => {
                let _ = wait.recv();
                false
            }
        };
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        if expired {
            let state = app_for_thread.state::<KeepAwake>();
            let mut session = state.lock();
            if session.as_ref().is_some_and(|s| s.id == id) {
                *session = None;
                drop(session);
                notify_keep_awake(&app_for_thread);
            }
        }
    });
    if let Err(e) = spawned {
        *state.lock() = None;
        tray::toast(app, format!("Keep Awake failed: {e}"));
    }
    notify_keep_awake(app);
}

pub fn stop_keep_awake(app: &AppHandle) {
    *app.state::<KeepAwake>().lock() = None;
    notify_keep_awake(app);
}

#[tauri::command]
pub fn keep_awake_status(state: State<'_, KeepAwake>) -> KeepAwakeStatus {
    state.status()
}

/// `minutes`: None = indefinite; the UI offers 30 / 60 / 120.
#[tauri::command]
pub fn keep_awake_set(app: AppHandle, minutes: Option<u32>) -> AppResult<KeepAwakeStatus> {
    if minutes == Some(0) {
        return Err(AppError::invalid("Pick a duration of at least one minute."));
    }
    start_keep_awake(&app, minutes);
    Ok(app.state::<KeepAwake>().status())
}

#[tauri::command]
pub fn keep_awake_stop(app: AppHandle) -> KeepAwakeStatus {
    stop_keep_awake(&app);
    app.state::<KeepAwake>().status()
}

// ---------- Start with Windows ----------

/// Must match `TaskId` of the `windows.startupTask` extension in AppxManifest.xml.
const STARTUP_TASK_ID: &str = "KoryxStartup";

/// MSIX apps can't use the registry Run key (it's virtualized), so packaged builds use the
/// manifest's StartupTask and unpackaged dev builds use tauri-plugin-autostart.
fn is_packaged() -> bool {
    let mut len = 0u32;
    (unsafe { GetCurrentPackageFullName(&mut len, None) }) != APPMODEL_ERROR_NO_PACKAGE
}

fn startup_task() -> AppResult<StartupTask> {
    Ok(StartupTask::GetAsync(&HSTRING::from(STARTUP_TASK_ID))?.join()?)
}

/// Blocks on WinRT when packaged: call off the event loop.
pub fn autostart_enabled(app: &AppHandle) -> bool {
    if is_packaged() {
        startup_task()
            .and_then(|t| Ok(t.State()?))
            .is_ok_and(|s| s == StartupTaskState::Enabled || s == StartupTaskState::EnabledByPolicy)
    } else {
        app.autolaunch().is_enabled().unwrap_or(false)
    }
}

pub fn set_autostart(app: &AppHandle, enabled: bool) -> AppResult<()> {
    if is_packaged() {
        let task = startup_task()?;
        if !enabled {
            task.Disable()?;
            return Ok(());
        }
        match task.RequestEnableAsync()?.join()? {
            StartupTaskState::DisabledByUser => Err(AppError::Unsupported(
                "Startup was turned off in Settings > Apps > Startup. Turn Koryx on there.".into(),
            )),
            StartupTaskState::DisabledByPolicy => {
                Err(AppError::Unsupported("Your organization's policy blocks startup apps.".into()))
            }
            _ => Ok(()),
        }
    } else {
        let launcher = app.autolaunch();
        if enabled { launcher.enable() } else { launcher.disable() }.map_err(|e| AppError::Task(e.to_string()))
    }
}

#[tauri::command]
pub async fn autostart_get(app: AppHandle) -> AppResult<bool> {
    crate::models::blocking(move || Ok(autostart_enabled(&app))).await
}

#[tauri::command]
pub async fn autostart_set(app: AppHandle, enabled: bool) -> AppResult<bool> {
    crate::models::blocking(move || {
        set_autostart(&app, enabled)?;
        tray::sync_autostart(&app);
        Ok(autostart_enabled(&app))
    })
    .await
}
