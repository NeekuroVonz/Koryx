//! Shared types: the app error, small helpers, and every payload sent to the frontend
//! (serialized as camelCase JSON).

use base64::Engine;
use image::{ImageFormat, RgbaImage};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::time::{SystemTime, UNIX_EPOCH};

// ---------- Errors ----------

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("Image error: {0}")]
    Image(#[from] image::ImageError),
    #[error("Window error: {0}")]
    Tauri(#[from] tauri::Error),
    #[error("Windows API error: {0}")]
    Windows(#[from] windows::core::Error),
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Unsupported(String),
    #[error("Background task failed: {0}")]
    Task(String),
}

impl AppError {
    pub fn invalid(msg: impl Into<String>) -> Self {
        Self::Invalid(msg.into())
    }
}

// The frontend only needs a readable message.
impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;

/// Runs blocking work (Win32/COM calls, DDC/CI, OCR, sleeps) off the async runtime.
pub async fn blocking<T, F>(f: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> AppResult<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Task(e.to_string()))?
}

// ---------- Helpers ----------

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn encode_png(img: &RgbaImage) -> AppResult<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}

pub fn png_data_url(png: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}

/// UTF-16 buffer from a Win32 API, cut at the first NUL.
pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

// ---------- Telemetry ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Telemetry {
    pub cpu: f32,
    pub ram: f32,
    pub ram_used: u64,
    pub ram_total: u64,
    /// Bytes per second.
    pub up: u64,
    pub down: u64,
}

// ---------- Clipboard & snippets ----------

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ClipKind {
    Text,
    Files,
    Image,
}

impl ClipKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Files => "files",
            Self::Image => "image",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "files" => Self::Files,
            "image" => Self::Image,
            _ => Self::Text,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipEntry {
    pub id: i64,
    pub kind: ClipKind,
    /// Text, newline-separated file paths, or "Image W×H".
    pub content: String,
    /// PNG data URL for images.
    pub thumb: Option<String>,
    pub pinned: bool,
    /// Unix milliseconds of the last copy.
    pub created: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snippet {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub created: i64,
}

// ---------- Hardware ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayInfo {
    pub id: usize,
    pub name: String,
    pub brightness: u32,
    pub min: u32,
    pub max: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSession {
    pub pid: u32,
    pub name: String,
    /// 0.0..=1.0
    pub volume: f32,
    pub muted: bool,
}

// ---------- Window tools ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    /// HWND as an integer; only valid while the window exists.
    pub hwnd: isize,
    pub title: String,
    pub process: String,
    /// PNG data URL.
    pub icon: Option<String>,
    pub topmost: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeepAwakeStatus {
    pub active: bool,
    /// Unix milliseconds when it turns off; None while active means indefinite.
    pub until: Option<i64>,
}

// ---------- Capture ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnipResult {
    pub text: String,
    pub qr: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PickedColor {
    pub hex: String,
    pub rgb: String,
    pub hsl: String,
}

impl PickedColor {
    pub fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        let (rf, gf, bf) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
        let max = rf.max(gf).max(bf);
        let min = rf.min(gf).min(bf);
        let l = (max + min) / 2.0;
        let d = max - min;
        let (h, s) = if d == 0.0 {
            (0.0, 0.0)
        } else {
            let s = d / (1.0 - (2.0 * l - 1.0).abs());
            let h = if max == rf {
                60.0 * ((gf - bf) / d).rem_euclid(6.0)
            } else if max == gf {
                60.0 * ((bf - rf) / d + 2.0)
            } else {
                60.0 * ((rf - gf) / d + 4.0)
            };
            (h, s)
        };
        Self {
            hex: format!("#{r:02X}{g:02X}{b:02X}"),
            rgb: format!("rgb({r}, {g}, {b})"),
            hsl: format!(
                "hsl({}, {}%, {}%)",
                h.round() as u32 % 360,
                (s * 100.0).round() as u32,
                (l * 100.0).round() as u32
            ),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickerFrame {
    pub x: i32,
    pub y: i32,
    pub color: PickedColor,
    /// Row-major hex colours around the cursor, `GRID`×`GRID`.
    pub pixels: Vec<String>,
}

// ---------- Hotkeys ----------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum HotkeyAction {
    Clipboard,
    ColorPicker,
    Ocr,
    AlwaysOnTop,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyBinding {
    pub action: HotkeyAction,
    pub accelerator: String,
    /// Set when the shortcut could not be registered (usually taken by another app).
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_formats() {
        let c = PickedColor::from_rgb(255, 0, 0);
        assert_eq!((c.hex.as_str(), c.rgb.as_str(), c.hsl.as_str()), ("#FF0000", "rgb(255, 0, 0)", "hsl(0, 100%, 50%)"));
        assert_eq!(PickedColor::from_rgb(0, 128, 255).hsl, "hsl(210, 100%, 50%)");
        assert_eq!(PickedColor::from_rgb(128, 128, 128).hsl, "hsl(0, 0%, 50%)");
        assert_eq!(PickedColor::from_rgb(255, 0, 128).hsl, "hsl(330, 100%, 50%)");
    }
}
