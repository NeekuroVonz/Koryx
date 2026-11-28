// Browser-only stand-in for the Rust backend, used by `npm run dev` outside Tauri.
// Never reached in the desktop app (see `call` in api.ts).
import type { AudioSession, ClipEntry, DisplayInfo, HotkeyBinding, Snippet, WindowInfo } from "./types";

const now = Date.now();
let clips: ClipEntry[] = [
  { id: 1, kind: "text", content: "npm run tauri build -- --no-bundle --target x86_64-pc-windows-msvc", thumb: null, pinned: true, created: now - 3_600_000 },
  { id: 2, kind: "text", content: "https://learn.microsoft.com/windows/apps/desktop/modernize/desktop-to-uwp-extensions", thumb: null, pinned: false, created: now - 60_000 },
  { id: 3, kind: "files", content: "C:\\Users\\me\\Pictures\\screenshot-2026-11-28.png\nC:\\Users\\me\\Documents\\invoice-1142.pdf", thumb: null, pinned: false, created: now - 300_000 },
  { id: 4, kind: "image", content: "Image 1920×1080", thumb: null, pinned: false, created: now - 900_000 },
  { id: 5, kind: "text", content: "Thanks for the update. I'll review the draft this afternoon and send comments before the standup tomorrow.", thumb: null, pinned: false, created: now - 7_200_000 },
];
let snippets: Snippet[] = [
  { id: 1, title: "Email sign-off", body: "Best regards,\nAlex", created: now },
  { id: 2, title: "Review prompt", body: "Review this change for correctness, security and performance. List concrete issues only.", created: now },
];
const displays: DisplayInfo[] = [{ id: 0, name: "DELL U2723QE", brightness: 70, min: 0, max: 100 }];
const audio: AudioSession[] = [
  { pid: 0, name: "System sounds", volume: 0.6, muted: false },
  { pid: 4120, name: "Spotify", volume: 0.8, muted: false },
  { pid: 5200, name: "Discord", volume: 0.45, muted: true },
];
const windows: WindowInfo[] = [
  { hwnd: 1, title: "Koryx – Visual Studio Code", process: "Code", icon: null, topmost: false },
  { hwnd: 2, title: "Calculator", process: "CalculatorApp", icon: null, topmost: true },
  { hwnd: 3, title: "Inbox – Outlook", process: "olk", icon: null, topmost: false },
];
let hotkeys: HotkeyBinding[] = [
  { action: "clipboard", accelerator: "Alt+V", error: null },
  { action: "colorPicker", accelerator: "Alt+C", error: null },
  { action: "ocr", accelerator: "Alt+O", error: "Alt+O is already used by another app" },
  { action: "alwaysOnTop", accelerator: "Alt+T", error: null },
];
let awakeUntil: number | null | undefined;
let autostart = true;

export async function mockCall<T>(cmd: string, a: Record<string, unknown> = {}): Promise<T> {
  await new Promise((r) => setTimeout(r, 60));
  const r = (v: unknown) => v as T;
  switch (cmd) {
    case "telemetry_latest":
      return r({ cpu: 8 + Math.random() * 20, ram: 54.2, ramUsed: 8.7e9, ramTotal: 16e9, up: 12_800 + Math.random() * 9000, down: 1_400_000 * Math.random() });
    case "clipboard_list": {
      const q = String(a.query ?? "").toLowerCase();
      return r(clips.filter((c) => c.content.toLowerCase().includes(q)).sort((x, y) => Number(y.pinned) - Number(x.pinned) || y.created - x.created));
    }
    case "clipboard_pin":
      clips = clips.map((c) => (c.id === a.id ? { ...c, pinned: Boolean(a.pinned) } : c));
      return r(undefined);
    case "clipboard_delete":
      clips = clips.filter((c) => c.id !== a.id);
      return r(undefined);
    case "clipboard_clear":
      clips = clips.filter((c) => c.pinned);
      return r(undefined);
    case "clipboard_copy":
      if (clips.find((c) => c.id === a.id)?.kind === "image") throw "Koryx keeps a thumbnail of copied images, not the full image, so it can't be copied back.";
      return r(undefined);
    case "snippet_list":
      return r([...snippets]);
    case "snippet_save": {
      const s = { id: (a.id as number) ?? Date.now(), title: String(a.title), body: String(a.body), created: Date.now() };
      snippets = [...snippets.filter((x) => x.id !== s.id), s];
      return r(s);
    }
    case "snippet_delete":
      snippets = snippets.filter((s) => s.id !== a.id);
      return r(undefined);
    case "display_list":
      return r(displays);
    case "display_set_brightness":
      return r(a.value);
    case "audio_list":
      return r(audio);
    case "window_list":
      return r(windows);
    case "keep_awake_status":
      return r({ active: awakeUntil !== undefined, until: awakeUntil ?? null });
    case "keep_awake_set":
      awakeUntil = a.minutes == null ? null : Date.now() + Number(a.minutes) * 60_000;
      return r({ active: true, until: awakeUntil });
    case "keep_awake_stop":
      awakeUntil = undefined;
      return r({ active: false, until: null });
    case "autostart_get":
      return r(autostart);
    case "autostart_set":
      autostart = Boolean(a.enabled);
      return r(autostart);
    case "recent_colors":
      return r(["#3B82F6", "#F97316", "#10B981", "#0F172A", "#E11D48", "#FACC15"]);
    case "hotkey_list":
      return r(hotkeys);
    case "hotkey_set":
      hotkeys = hotkeys.map((h) => (h.action === a.action ? { ...h, accelerator: String(a.accelerator), error: null } : h));
      return r(hotkeys);
    default:
      return r(undefined);
  }
}
