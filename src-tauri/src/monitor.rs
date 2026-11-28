//! Live CPU / RAM / network telemetry for the tray tooltip and the Stats tab.

use crate::models::Telemetry;
use crate::tray::TRAY_ID;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use sysinfo::{Networks, System};
use tauri::{AppHandle, Emitter, Manager, State};

const INTERVAL: Duration = Duration::from_secs(2);

/// Last sample, so the Stats tab has numbers the moment it opens.
#[derive(Default)]
pub struct Latest(Mutex<Option<Telemetry>>);

pub fn spawn(app: AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("koryx-telemetry".into())
        .spawn(move || {
            let mut sys = System::new();
            let mut nets = Networks::new_with_refreshed_list();
            sys.refresh_cpu_usage(); // CPU usage is a delta; prime the first sample.
            loop {
                std::thread::sleep(INTERVAL);
                sys.refresh_cpu_usage();
                sys.refresh_memory();
                nets.refresh(true);
                let (down, up) = nets
                    .iter()
                    .fold((0, 0), |(d, u), (_, n)| (d + n.received(), u + n.transmitted()));
                let secs = INTERVAL.as_secs().max(1);
                let total = sys.total_memory();
                let t = Telemetry {
                    cpu: sys.global_cpu_usage(),
                    ram: if total == 0 { 0.0 } else { sys.used_memory() as f32 / total as f32 * 100.0 },
                    ram_used: sys.used_memory(),
                    ram_total: total,
                    up: up / secs,
                    down: down / secs,
                };
                publish(&app, t);
            }
        });
    if let Err(e) = spawned {
        eprintln!("telemetry thread: {e}");
    }
}

fn publish(app: &AppHandle, t: Telemetry) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let tip = format!(
            "Koryx\nCPU {:.0}%  ·  RAM {:.0}%\n↓ {}  ↑ {}",
            t.cpu,
            t.ram,
            rate(t.down),
            rate(t.up)
        );
        let _ = tray.set_tooltip(Some(tip));
    }
    // Only the open popover needs live numbers.
    if app
        .get_webview_window("main")
        .is_some_and(|w| w.is_visible().unwrap_or(false))
    {
        let _ = app.emit_to("main", "telemetry", &t);
    }
    *app.state::<Latest>()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(t);
}

fn rate(bytes_per_sec: u64) -> String {
    let kb = bytes_per_sec as f64 / 1024.0;
    if kb >= 1024.0 {
        format!("{:.1} MB/s", kb / 1024.0)
    } else {
        format!("{kb:.0} KB/s")
    }
}

#[tauri::command]
pub fn telemetry_latest(latest: State<'_, Latest>) -> Option<Telemetry> {
    latest.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

#[cfg(test)]
mod tests {
    #[test]
    fn rate_units() {
        assert_eq!(super::rate(2048), "2 KB/s");
        assert_eq!(super::rate(3 * 1024 * 1024 / 2), "1.5 MB/s");
    }
}
