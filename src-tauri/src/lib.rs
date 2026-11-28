#[cfg(not(windows))]
compile_error!("Koryx is a Windows 11 tray app. Build it on Windows (x86_64 or aarch64-pc-windows-msvc).");

mod capture;
mod clipboard;
mod hardware;
mod hotkeys;
mod models;
mod monitor;
mod tray;
mod win_tools;

use tauri::Manager;
use tauri_plugin_autostart::MacosLauncher;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be first: a second launch (Start menu, autostart) just opens the running popover.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            tray::show_popover(app, None)
        }))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .plugin(hotkeys::plugin())
        .plugin(tauri_plugin_opener::init())
        .manage(tray::PopoverState::default())
        .manage(hotkeys::Hotkeys::default())
        .manage(monitor::Latest::default())
        .manage(win_tools::KeepAwake::default())
        .setup(|app| {
            let handle = app.handle();
            app.manage(clipboard::Db::open(&app.path().app_data_dir()?)?);
            tray::create(handle)?;
            if let Err(e) = tray::style_popover(handle) {
                eprintln!("rounded corners: {e}");
            }
            hotkeys::register_all(handle);
            clipboard::spawn_watcher(handle.clone());
            monitor::spawn(handle.clone());
            Ok(())
        })
        .on_window_event(tray::on_window_event)
        .invoke_handler(tauri::generate_handler![
            tray::popover_hide,
            monitor::telemetry_latest,
            hotkeys::hotkey_list,
            hotkeys::hotkey_set,
            // Clipboard & snippets
            clipboard::clipboard_list,
            clipboard::clipboard_pin,
            clipboard::clipboard_delete,
            clipboard::clipboard_clear,
            clipboard::clipboard_copy,
            clipboard::copy_text,
            clipboard::snippet_list,
            clipboard::snippet_save,
            clipboard::snippet_delete,
            clipboard::snippet_use,
            // Hardware
            hardware::display_list,
            hardware::display_set_brightness,
            hardware::audio_list,
            hardware::audio_set_volume,
            hardware::audio_set_mute,
            // Window tools
            win_tools::window_list,
            win_tools::window_set_topmost,
            win_tools::keep_awake_status,
            win_tools::keep_awake_set,
            win_tools::keep_awake_stop,
            win_tools::autostart_get,
            win_tools::autostart_set,
            // Capture
            capture::picker_start,
            capture::recent_colors,
            capture::snip_start,
            capture::snip_finish,
            capture::snip_cancel,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Koryx");
}
