//! External monitor brightness over DDC/CI (dxva2) and a per-app volume mixer (Core Audio).

use crate::models::{AppError, AppResult, AudioSession, DisplayInfo, blocking, from_wide};
use crate::win_tools::process_name;
use std::sync::{Mutex, PoisonError};
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR, SetMonitorBrightness,
};
use windows::Win32::Foundation::{HANDLE, LPARAM, RECT, S_OK};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows::Win32::Media::Audio::{
    AudioSessionStateExpired, IAudioSessionControl, IAudioSessionControl2, IAudioSessionManager2,
    IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::core::{BOOL, Interface};

// ---------- DDC/CI brightness ----------

/// DDC/CI is a slow serial bus; overlapping writes from a dragged slider confuse monitors.
static DDC: Mutex<()> = Mutex::new(());

struct PhysicalMonitors(Vec<PHYSICAL_MONITOR>);

impl Drop for PhysicalMonitors {
    fn drop(&mut self) {
        if !self.0.is_empty() {
            unsafe {
                let _ = DestroyPhysicalMonitors(&self.0);
            }
        }
    }
}

fn physical_monitors() -> AppResult<PhysicalMonitors> {
    unsafe extern "system" fn push(hmon: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        unsafe { (*(data.0 as *mut Vec<HMONITOR>)).push(hmon) };
        true.into()
    }
    let mut handles: Vec<HMONITOR> = Vec::new();
    unsafe { EnumDisplayMonitors(None, None, Some(push), LPARAM(&mut handles as *mut _ as isize)) }.ok()?;
    let mut all = PhysicalMonitors(Vec::new());
    for hmon in handles {
        let mut count = 0;
        if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count) }.is_err() || count == 0 {
            continue;
        }
        let mut buf = vec![PHYSICAL_MONITOR::default(); count as usize];
        if unsafe { GetPhysicalMonitorsFromHMONITOR(hmon, &mut buf) }.is_ok() {
            all.0.extend(buf);
        }
    }
    Ok(all)
}

/// (min, current, max), or None for panels without DDC/CI (most laptop screens).
fn brightness(monitor: HANDLE) -> Option<(u32, u32, u32)> {
    let (mut min, mut cur, mut max) = (0, 0, 0);
    (unsafe { GetMonitorBrightness(monitor, &mut min, &mut cur, &mut max) } != 0).then_some((min, cur, max))
}

#[tauri::command]
pub async fn display_list() -> AppResult<Vec<DisplayInfo>> {
    blocking(|| {
        let _bus = DDC.lock().unwrap_or_else(PoisonError::into_inner);
        let monitors = physical_monitors()?;
        Ok(monitors
            .0
            .iter()
            .enumerate()
            .filter_map(|(id, m)| {
                let (min, brightness, max) = brightness(m.hPhysicalMonitor)?;
                let name = from_wide(&{ m.szPhysicalMonitorDescription });
                Some(DisplayInfo { id, name, brightness, min, max })
            })
            .collect())
    })
    .await
}

/// `id` comes from `display_list`; `value` is clamped to the monitor's own range.
#[tauri::command]
pub async fn display_set_brightness(id: usize, value: u32) -> AppResult<u32> {
    blocking(move || {
        let _bus = DDC.lock().unwrap_or_else(PoisonError::into_inner);
        let monitors = physical_monitors()?;
        let handle = monitors
            .0
            .get(id)
            .map(|m| m.hPhysicalMonitor)
            .ok_or_else(|| AppError::invalid("That display was disconnected."))?;
        let (min, _, max) = brightness(handle)
            .ok_or_else(|| AppError::Unsupported("This display doesn't support DDC/CI brightness.".into()))?;
        let value = value.clamp(min, max);
        if unsafe { SetMonitorBrightness(handle, value) } == 0 {
            return Err(windows::core::Error::from_thread().into());
        }
        Ok(value)
    })
    .await
}

// ---------- Per-app volume ----------

/// COM for the current (blocking-pool) thread; declare first so it drops last.
struct Com;

impl Com {
    fn init() -> AppResult<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        Ok(Com)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

struct Session {
    pid: u32,
    name: String,
    volume: ISimpleAudioVolume,
}

/// Live sessions on the default playback device.
fn sessions() -> AppResult<Vec<Session>> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let list = manager.GetSessionEnumerator()?;
        let mut out = Vec::new();
        for i in 0..list.GetCount()? {
            let control: IAudioSessionControl = list.GetSession(i)?;
            if control.GetState()? == AudioSessionStateExpired {
                continue;
            }
            let control2: IAudioSessionControl2 = control.cast()?;
            let pid = control2.GetProcessId().unwrap_or(0);
            let name = if control2.IsSystemSoundsSession() == S_OK {
                "System sounds".to_string()
            } else {
                session_name(&control, pid)
            };
            out.push(Session { pid, name, volume: control.cast()? });
        }
        Ok(out)
    }
}

/// The session's own display name when it sets one, else the process name.
fn session_name(control: &IAudioSessionControl, pid: u32) -> String {
    let display = unsafe {
        control.GetDisplayName().ok().map(|p| {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            s
        })
    };
    match display {
        // "@%SystemRoot%\..." is an unresolved resource reference, not a name.
        Some(name) if !name.is_empty() && !name.starts_with('@') => name,
        _ => process_name(pid).unwrap_or_else(|| format!("Process {pid}")),
    }
}

#[tauri::command]
pub async fn audio_list() -> AppResult<Vec<AudioSession>> {
    blocking(|| {
        let _com = Com::init()?;
        let mut out: Vec<AudioSession> = Vec::new();
        for s in sessions()? {
            // One row per process; setters apply to all of its sessions.
            if out.iter().any(|a| a.pid == s.pid) {
                continue;
            }
            let (volume, muted) = unsafe { (s.volume.GetMasterVolume()?, s.volume.GetMute()?.as_bool()) };
            out.push(AudioSession { pid: s.pid, name: s.name, volume, muted });
        }
        out.sort_by_key(|a| a.name.to_lowercase());
        Ok(out)
    })
    .await
}

fn for_pid(pid: u32, apply: impl Fn(&ISimpleAudioVolume) -> windows::core::Result<()>) -> AppResult<()> {
    let _com = Com::init()?;
    let mut found = false;
    for s in sessions()?.iter().filter(|s| s.pid == pid) {
        apply(&s.volume)?;
        found = true;
    }
    if found {
        Ok(())
    } else {
        Err(AppError::invalid("That app is no longer playing audio."))
    }
}

/// `volume` is 0.0..=1.0.
#[tauri::command]
pub async fn audio_set_volume(pid: u32, volume: f32) -> AppResult<()> {
    let volume = volume.clamp(0.0, 1.0);
    blocking(move || for_pid(pid, |v| unsafe { v.SetMasterVolume(volume, std::ptr::null()) })).await
}

#[tauri::command]
pub async fn audio_set_mute(pid: u32, muted: bool) -> AppResult<()> {
    blocking(move || for_pid(pid, |v| unsafe { v.SetMute(muted, std::ptr::null()) })).await
}
