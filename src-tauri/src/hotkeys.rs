//! Global shortcuts. Defaults: Alt+V clipboard, Alt+C colour picker, Alt+O OCR, Alt+T pin window.
//! A shortcut another app already owns is reported per binding instead of failing startup.

use crate::clipboard::Db;
use crate::models::{AppError, AppResult, HotkeyAction, HotkeyBinding};
use crate::{capture, tray, win_tools};
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

const DEFAULTS: [(HotkeyAction, &str); 4] = [
    (HotkeyAction::Clipboard, "Alt+V"),
    (HotkeyAction::ColorPicker, "Alt+C"),
    (HotkeyAction::Ocr, "Alt+O"),
    (HotkeyAction::AlwaysOnTop, "Alt+T"),
];

struct Binding {
    action: HotkeyAction,
    accelerator: String,
    registered: Option<Shortcut>,
    error: Option<String>,
}

#[derive(Default)]
pub struct Hotkeys(Mutex<Vec<Binding>>);

impl Hotkeys {
    fn lock(&self) -> MutexGuard<'_, Vec<Binding>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn snapshot(&self) -> Vec<HotkeyBinding> {
        self.lock()
            .iter()
            .map(|b| HotkeyBinding {
                action: b.action,
                accelerator: b.accelerator.clone(),
                error: b.error.clone(),
            })
            .collect()
    }
}

fn setting_key(action: HotkeyAction) -> String {
    format!("hotkey.{action:?}")
}

pub fn plugin() -> TauriPlugin<Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let action = app
                .state::<Hotkeys>()
                .lock()
                .iter()
                .find(|b| b.registered.as_ref() == Some(shortcut))
                .map(|b| b.action);
            if let Some(action) = action {
                run(app, action);
            }
        })
        .build()
}

fn run(app: &AppHandle, action: HotkeyAction) {
    match action {
        HotkeyAction::Clipboard => tray::show_popover(app, Some("clipboard")),
        HotkeyAction::ColorPicker => capture::start_picker(app),
        HotkeyAction::Ocr => capture::start_snip(app),
        HotkeyAction::AlwaysOnTop => win_tools::toggle_foreground_topmost(app),
    }
}

/// Registers the saved (or default) shortcuts. Needs `Hotkeys` and `Db` managed.
pub fn register_all(app: &AppHandle) {
    let db = app.state::<Db>();
    let mut bindings = Vec::new();
    for (action, default) in DEFAULTS {
        let accelerator = db.setting(&setting_key(action)).unwrap_or_else(|| default.to_string());
        let (registered, error) = match try_register(app, &accelerator) {
            Ok(s) => (Some(s), None),
            Err(e) => {
                eprintln!("hotkey {accelerator}: {e}");
                (None, Some(e.to_string()))
            }
        };
        bindings.push(Binding { action, accelerator, registered, error });
    }
    *app.state::<Hotkeys>().lock() = bindings;
}

fn parse(accelerator: &str) -> AppResult<Shortcut> {
    accelerator
        .parse()
        .map_err(|e| AppError::invalid(format!("\"{accelerator}\" is not a valid shortcut ({e})")))
}

fn try_register(app: &AppHandle, accelerator: &str) -> AppResult<Shortcut> {
    let shortcut = parse(accelerator)?;
    app.global_shortcut().register(shortcut).map_err(|e| {
        AppError::invalid(format!("{accelerator} is already used by another app ({e})"))
    })?;
    Ok(shortcut)
}

#[tauri::command]
pub fn hotkey_list(app: AppHandle) -> Vec<HotkeyBinding> {
    app.state::<Hotkeys>().snapshot()
}

/// Rebinds one action. On failure the previous shortcut stays active.
#[tauri::command]
pub async fn hotkey_set(
    app: AppHandle,
    action: HotkeyAction,
    accelerator: String,
) -> AppResult<Vec<HotkeyBinding>> {
    let accelerator = accelerator.trim().to_string();
    let new = parse(&accelerator)?;
    let state = app.state::<Hotkeys>();
    // Never hold the lock across (un)register: those round-trip through the event loop,
    // which also runs the shortcut handler that takes this lock.
    let old = {
        let bindings = state.lock();
        if let Some(other) = bindings.iter().find(|b| b.action != action && b.registered == Some(new)) {
            return Err(AppError::invalid(format!(
                "{accelerator} is already assigned to {:?} in Koryx",
                other.action
            )));
        }
        bindings.iter().find(|b| b.action == action).and_then(|b| b.registered)
    };
    if old != Some(new) {
        let shortcuts = app.global_shortcut();
        if let Some(old) = old {
            let _ = shortcuts.unregister(old);
        }
        if let Err(e) = try_register(&app, &accelerator) {
            if let Some(old) = old {
                let _ = shortcuts.register(old);
            }
            return Err(e);
        }
    }
    if let Some(b) = state.lock().iter_mut().find(|b| b.action == action) {
        b.accelerator = accelerator.clone();
        b.registered = Some(new);
        b.error = None;
    }
    app.state::<Db>().set_setting(&setting_key(action), &accelerator)?;
    Ok(state.snapshot())
}
