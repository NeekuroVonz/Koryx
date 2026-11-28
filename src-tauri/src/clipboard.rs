//! Clipboard history and text snippets.
//!
//! A message-only window gets WM_CLIPBOARDUPDATE from AddClipboardFormatListener, so the
//! listener thread sleeps in GetMessage until the clipboard actually changes; the
//! sequence number then filters duplicate notifications. Entries live in SQLite.

use crate::models::{
    AppError, AppResult, ClipEntry, ClipKind, Snippet, blocking, encode_png, from_wide, now_ms,
    png_data_url,
};
use crate::tray;
use image::{DynamicImage, ImageFormat};
use rusqlite::{Connection, OptionalExtension, params};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_CONTROL, VK_V,
};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG,
    RegisterClassW, SetForegroundWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE,
    WNDCLASSW,
};
use windows::core::w;

const MAX_HISTORY: i64 = 100;
/// Bigger copies (logs, dumps) are skipped rather than truncated, so paste-back is never lossy.
const MAX_TEXT_BYTES: usize = 1 << 20;
const THUMB_PX: u32 = 160;

// ---------- Storage ----------

pub struct Db(Mutex<Connection>);

impl Db {
    pub fn open(dir: &Path) -> AppResult<Self> {
        std::fs::create_dir_all(dir)?;
        let conn = Connection::open(dir.join("koryx.db"))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS clips (
                 id      INTEGER PRIMARY KEY,
                 kind    TEXT    NOT NULL,
                 content TEXT    NOT NULL,
                 thumb   BLOB,
                 hash    TEXT    NOT NULL UNIQUE,
                 pinned  INTEGER NOT NULL DEFAULT 0,
                 created INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS snippets (
                 id      INTEGER PRIMARY KEY,
                 title   TEXT    NOT NULL,
                 body    TEXT    NOT NULL,
                 created INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS settings (
                 key   TEXT PRIMARY KEY,
                 value TEXT NOT NULL);",
        )?;
        Ok(Self(Mutex::new(conn)))
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn setting(&self, key: &str) -> Option<String> {
        self.conn()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> AppResult<()> {
        self.conn().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    /// Re-copying something already in history moves it to the top instead of duplicating it.
    fn insert_clip(&self, kind: ClipKind, content: &str, thumb: Option<&[u8]>, hash: &str) -> AppResult<()> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO clips (kind, content, thumb, hash, created) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(hash) DO UPDATE SET created = excluded.created",
            params![kind.as_str(), content, thumb, hash, now_ms()],
        )?;
        // Pinned items don't count toward the cap and are never pruned.
        conn.execute(
            "DELETE FROM clips WHERE pinned = 0 AND id NOT IN
             (SELECT id FROM clips WHERE pinned = 0 ORDER BY created DESC LIMIT ?1)",
            [MAX_HISTORY],
        )?;
        Ok(())
    }
}

fn like_escape(query: &str) -> String {
    let mut out = String::with_capacity(query.len() + 2);
    out.push('%');
    for c in query.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    out
}

fn hash_of(tag: &str, bytes: &[u8]) -> String {
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    format!("{tag}{:016x}", h.finish())
}

// ---------- Listener ----------

static APP: OnceLock<AppHandle> = OnceLock::new();
static LAST_SEQ: AtomicU32 = AtomicU32::new(0);

pub fn spawn_watcher(app: AppHandle) {
    let _ = APP.set(app);
    let spawned = std::thread::Builder::new()
        .name("koryx-clipboard".into())
        .spawn(|| {
            if let Err(e) = listen() {
                eprintln!("clipboard listener stopped: {e}");
            }
        });
    if let Err(e) = spawned {
        eprintln!("clipboard thread: {e}");
    }
}

fn listen() -> AppResult<()> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = w!("KoryxClipboardListener");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(clipboard_proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(windows::core::Error::from_thread().into());
        }
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!(""),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        )?;
        AddClipboardFormatListener(hwnd)?;
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

unsafe extern "system" fn clipboard_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        if let Some(app) = APP.get() {
            on_change(app);
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn on_change(app: &AppHandle) {
    let seq = unsafe { GetClipboardSequenceNumber() };
    if LAST_SEQ.swap(seq, Ordering::Relaxed) == seq {
        return;
    }
    let result = read_clipboard().and_then(|c| match c {
        Some(c) => record(app, c),
        None => Ok(()),
    });
    if let Err(e) = result {
        eprintln!("clipboard capture: {e}");
    }
}

enum Captured {
    Text(String),
    Files(Vec<String>),
    Image(Vec<u8>),
}

fn record(app: &AppHandle, captured: Captured) -> AppResult<()> {
    let db = app.state::<Db>();
    match captured {
        Captured::Text(text) => {
            if text.trim().is_empty() || text.len() > MAX_TEXT_BYTES {
                return Ok(());
            }
            db.insert_clip(ClipKind::Text, &text, None, &hash_of("t", text.as_bytes()))?;
        }
        Captured::Files(files) => {
            let content = files.join("\n");
            db.insert_clip(ClipKind::Files, &content, None, &hash_of("f", content.as_bytes()))?;
        }
        Captured::Image(dib) => {
            let img = decode_dib(&dib)?;
            let thumb = encode_png(&img.thumbnail(THUMB_PX, THUMB_PX).to_rgba8())?;
            let label = format!("Image {}×{}", img.width(), img.height());
            db.insert_clip(ClipKind::Image, &label, Some(&thumb), &hash_of("i", &dib))?;
        }
    }
    app.emit("clipboard-changed", ())?;
    Ok(())
}

/// CF_DIB is a BMP file minus its 14-byte file header; rebuild that header so the `image`
/// BMP decoder handles every DIB variant (bit depths, bitfields, bottom-up/top-down).
fn decode_dib(dib: &[u8]) -> AppResult<DynamicImage> {
    let u32_at = |o: usize| dib.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (Some(header), Some(compression), Some(colors)) = (u32_at(0), u32_at(16), u32_at(32)) else {
        return Err(AppError::invalid("Clipboard image is truncated"));
    };
    let bits = dib.get(14..16).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
    let palette = if colors > 0 { colors } else if bits <= 8 { 1 << bits } else { 0 };
    // BI_BITFIELDS with a plain BITMAPINFOHEADER appends three colour masks.
    let masks = if header == 40 && compression == 3 { 12 } else { 0 };
    let offset = 14 + header + masks + palette * 4;

    let mut bmp = Vec::with_capacity(14 + dib.len());
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(14 + dib.len() as u32).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&offset.to_le_bytes());
    bmp.extend_from_slice(dib);
    Ok(image::load_from_memory_with_format(&bmp, ImageFormat::Bmp)?)
}

// ---------- Win32 clipboard I/O ----------

struct OpenClip;

impl Drop for OpenClip {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// `owner` must be a real window when writing: with no owner, SetClipboardData fails.
fn open_clipboard(owner: Option<HWND>) -> AppResult<OpenClip> {
    // The app that just changed the clipboard may still hold it for a few ms.
    for _ in 0..10 {
        if unsafe { OpenClipboard(owner) }.is_ok() {
            return Ok(OpenClip);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err(AppError::Unsupported("The clipboard is busy in another app. Try again.".into()))
}

fn has(format: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

fn global_bytes(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let mem = HGLOBAL(GetClipboardData(format).ok()?.0);
        let ptr = GlobalLock(mem) as *const u8;
        if ptr.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(ptr, GlobalSize(mem)).to_vec();
        let _ = GlobalUnlock(mem);
        Some(bytes)
    }
}

fn read_clipboard() -> AppResult<Option<Captured>> {
    let (exclude, history) = unsafe {
        (
            RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")),
            RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
        )
    };
    let _open = open_clipboard(None)?;
    // Password managers flag secrets with these formats; never record them.
    if has(exclude) || (has(history) && global_bytes(history).is_some_and(|b| b.starts_with(&[0, 0, 0, 0]))) {
        return Ok(None);
    }
    if has(CF_HDROP.0 as u32) {
        let files = unsafe {
            let drop = HDROP(GetClipboardData(CF_HDROP.0 as u32)?.0);
            (0..DragQueryFileW(drop, u32::MAX, None))
                .map(|i| {
                    let mut buf = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                    DragQueryFileW(drop, i, Some(&mut buf));
                    from_wide(&buf)
                })
                .collect::<Vec<_>>()
        };
        return Ok((!files.is_empty()).then_some(Captured::Files(files)));
    }
    if has(CF_UNICODETEXT.0 as u32) {
        return Ok(global_bytes(CF_UNICODETEXT.0 as u32).map(|b| {
            let wide: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            Captured::Text(from_wide(&wide))
        }));
    }
    if has(CF_DIB.0 as u32) {
        return Ok(global_bytes(CF_DIB.0 as u32).map(Captured::Image));
    }
    Ok(None)
}

fn owner(app: &AppHandle) -> AppResult<HWND> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| AppError::invalid("Main window is missing"))?;
    tray::hwnd(&win)
}

fn set_clipboard(app: &AppHandle, format: u32, bytes: &[u8]) -> AppResult<()> {
    let _open = open_clipboard(Some(owner(app)?))?;
    unsafe {
        EmptyClipboard()?;
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let ptr = GlobalLock(mem) as *mut u8;
        if ptr.is_null() {
            let err = windows::core::Error::from_thread();
            let _ = GlobalFree(Some(mem));
            return Err(err.into());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        let _ = GlobalUnlock(mem);
        // On success the clipboard owns `mem`.
        if let Err(e) = SetClipboardData(format, Some(HANDLE(mem.0))) {
            let _ = GlobalFree(Some(mem));
            return Err(e.into());
        }
    }
    Ok(())
}

/// Puts plain UTF-16 text on the clipboard; no rich formats, so it always pastes unformatted.
pub fn write_text(app: &AppHandle, text: &str) -> AppResult<()> {
    let bytes: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    set_clipboard(app, CF_UNICODETEXT.0 as u32, &bytes)
}

fn write_files(app: &AppHandle, paths: &[&str]) -> AppResult<()> {
    // DROPFILES { pFiles: u32 = 20, pt: POINT = 0,0, fNC: BOOL = 0, fWide: BOOL = 1 },
    // then NUL-terminated UTF-16 paths and a final NUL.
    let mut bytes: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
    for path in paths {
        bytes.extend(path.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    }
    bytes.extend_from_slice(&[0, 0]);
    set_clipboard(app, CF_HDROP.0 as u32, &bytes)
}

/// Hides the popover, returns focus to the app the user came from and sends Ctrl+V.
fn paste_into_previous(app: &AppHandle) -> AppResult<()> {
    if let Some(target) = tray::hide_popover(app) {
        unsafe {
            let _ = SetForegroundWindow(target);
        }
    }
    std::thread::sleep(Duration::from_millis(80));
    let key = |vk: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                ..Default::default()
            },
        },
    };
    let inputs = [key(VK_CONTROL, false), key(VK_V, false), key(VK_V, true), key(VK_CONTROL, true)];
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        return Err(windows::core::Error::from_thread().into());
    }
    Ok(())
}

// ---------- Commands ----------

#[tauri::command]
pub fn clipboard_list(db: State<'_, Db>, query: String) -> AppResult<Vec<ClipEntry>> {
    let conn = db.conn();
    let mut stmt = conn.prepare(
        "SELECT id, kind, content, thumb, pinned, created FROM clips
         WHERE content LIKE ?1 ESCAPE '\\' ORDER BY pinned DESC, created DESC",
    )?;
    let rows = stmt.query_map([like_escape(query.trim())], |r| {
        Ok(ClipEntry {
            id: r.get(0)?,
            kind: ClipKind::parse(&r.get::<_, String>(1)?),
            content: r.get(2)?,
            thumb: r.get::<_, Option<Vec<u8>>>(3)?.map(|png| png_data_url(&png)),
            pinned: r.get(4)?,
            created: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[tauri::command]
pub fn clipboard_pin(db: State<'_, Db>, id: i64, pinned: bool) -> AppResult<()> {
    db.conn().execute("UPDATE clips SET pinned = ?1 WHERE id = ?2", params![pinned, id])?;
    Ok(())
}

#[tauri::command]
pub fn clipboard_delete(db: State<'_, Db>, id: i64) -> AppResult<()> {
    db.conn().execute("DELETE FROM clips WHERE id = ?1", [id])?;
    Ok(())
}

/// Clears history but keeps pinned items.
#[tauri::command]
pub fn clipboard_clear(db: State<'_, Db>) -> AppResult<()> {
    db.conn().execute("DELETE FROM clips WHERE pinned = 0", [])?;
    Ok(())
}

/// Copies a history entry back to the clipboard; `paste` also pastes it as plain text
/// into the app that was in front before the popover opened.
#[tauri::command]
pub async fn clipboard_copy(app: AppHandle, id: i64, paste: bool) -> AppResult<()> {
    blocking(move || {
        let (kind, content): (String, String) = app.state::<Db>().conn().query_row(
            "SELECT kind, content FROM clips WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        match ClipKind::parse(&kind) {
            ClipKind::Text => write_text(&app, &content)?,
            ClipKind::Files => write_files(&app, &content.lines().collect::<Vec<_>>())?,
            ClipKind::Image => {
                return Err(AppError::Unsupported(
                    "Koryx keeps a thumbnail of copied images, not the full image, so it can't be copied back."
                        .into(),
                ));
            }
        }
        if paste {
            paste_into_previous(&app)?;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn copy_text(app: AppHandle, text: String) -> AppResult<()> {
    blocking(move || write_text(&app, &text)).await
}

#[tauri::command]
pub fn snippet_list(db: State<'_, Db>) -> AppResult<Vec<Snippet>> {
    let conn = db.conn();
    let mut stmt = conn.prepare("SELECT id, title, body, created FROM snippets ORDER BY title COLLATE NOCASE")?;
    let rows = stmt.query_map([], |r| {
        Ok(Snippet { id: r.get(0)?, title: r.get(1)?, body: r.get(2)?, created: r.get(3)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Creates a snippet (`id` = None) or updates one.
#[tauri::command]
pub fn snippet_save(db: State<'_, Db>, id: Option<i64>, title: String, body: String) -> AppResult<Snippet> {
    let title = title.trim().to_string();
    if title.is_empty() || body.is_empty() {
        return Err(AppError::invalid("A snippet needs a title and some text."));
    }
    let conn = db.conn();
    let id = match id {
        Some(id) => {
            if conn.execute("UPDATE snippets SET title = ?1, body = ?2 WHERE id = ?3", params![title, body, id])? == 0 {
                return Err(AppError::invalid("That snippet no longer exists."));
            }
            id
        }
        None => {
            conn.execute(
                "INSERT INTO snippets (title, body, created) VALUES (?1, ?2, ?3)",
                params![title, body, now_ms()],
            )?;
            conn.last_insert_rowid()
        }
    };
    Ok(conn.query_row("SELECT id, title, body, created FROM snippets WHERE id = ?1", [id], |r| {
        Ok(Snippet { id: r.get(0)?, title: r.get(1)?, body: r.get(2)?, created: r.get(3)? })
    })?)
}

#[tauri::command]
pub fn snippet_delete(db: State<'_, Db>, id: i64) -> AppResult<()> {
    db.conn().execute("DELETE FROM snippets WHERE id = ?1", [id])?;
    Ok(())
}

#[tauri::command]
pub async fn snippet_use(app: AppHandle, id: i64, paste: bool) -> AppResult<()> {
    blocking(move || {
        let body: String =
            app.state::<Db>().conn().query_row("SELECT body FROM snippets WHERE id = ?1", [id], |r| r.get(0))?;
        write_text(&app, &body)?;
        if paste {
            paste_into_previous(&app)?;
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_pattern_escapes_wildcards() {
        assert_eq!(like_escape("50%_off\\"), "%50\\%\\_off\\\\%");
    }

    #[test]
    fn decodes_32bpp_top_down_dib() {
        // BITMAPINFOHEADER: 2×1, top-down (negative height), 32 bpp, BI_RGB; pixels BGRA.
        let mut dib = Vec::new();
        for v in [40u32, 2, (-1i32) as u32] {
            dib.extend(v.to_le_bytes());
        }
        dib.extend(1u16.to_le_bytes());
        dib.extend(32u16.to_le_bytes());
        dib.extend([0u8; 24]);
        dib.extend([0, 0, 255, 0, 255, 0, 0, 0]); // red, blue
        let img = decode_dib(&dib).unwrap().to_rgb8();
        assert_eq!((img.get_pixel(0, 0).0, img.get_pixel(1, 0).0), ([255, 0, 0], [0, 0, 255]));
    }

    #[test]
    fn history_cap_keeps_pins() {
        let dir = std::env::temp_dir().join(format!("koryx-test-{}", now_ms()));
        let db = Db::open(&dir).unwrap();
        db.insert_clip(ClipKind::Text, "keep", None, "pin").unwrap();
        db.conn().execute("UPDATE clips SET pinned = 1", []).unwrap();
        for i in 0..MAX_HISTORY + 5 {
            db.insert_clip(ClipKind::Text, &i.to_string(), None, &i.to_string()).unwrap();
        }
        let count: i64 = db.conn().query_row("SELECT COUNT(*) FROM clips", [], |r| r.get(0)).unwrap();
        assert_eq!(count, MAX_HISTORY + 1);
        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }
}
