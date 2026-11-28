// Typed wrappers over the Rust commands registered in src-tauri/src/lib.rs.
import { invoke } from "@tauri-apps/api/core";
import { listen, type EventCallback } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { mockCall } from "./mock";
import type {
  AudioSession,
  ClipEntry,
  DisplayInfo,
  HotkeyAction,
  HotkeyBinding,
  KeepAwakeStatus,
  Snippet,
  SnipResult,
  Telemetry,
  WindowInfo,
} from "./types";

export const isTauri = () => "__TAURI_INTERNALS__" in window;

/** Outside the desktop app (plain `npm run dev`) commands hit an in-memory mock so the UI can be built in a browser. */
function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return isTauri() ? invoke<T>(cmd, args) : mockCall<T>(cmd, args);
}

/** Subscribes to a backend event; returns an unsubscribe function that is safe to call early. */
export function on<T>(event: string, handler: EventCallback<T>): () => void {
  if (!isTauri()) return () => {};
  const pending = listen<T>(event, handler);
  return () => {
    pending.then((un) => un()).catch(() => {});
  };
}

/** Rust errors arrive as plain strings (AppError serializes to its message). */
export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "Something went wrong.";
}

export const api = {
  hidePopover: () => call<void>("popover_hide"),
  telemetry: () => call<Telemetry | null>("telemetry_latest"),

  clips: (query: string) => call<ClipEntry[]>("clipboard_list", { query }),
  pinClip: (id: number, pinned: boolean) => call<void>("clipboard_pin", { id, pinned }),
  deleteClip: (id: number) => call<void>("clipboard_delete", { id }),
  clearClips: () => call<void>("clipboard_clear"),
  /** `paste` also pastes into the app you came from, as plain text. */
  useClip: (id: number, paste: boolean) => call<void>("clipboard_copy", { id, paste }),
  copyText: (text: string) => call<void>("copy_text", { text }),

  snippets: () => call<Snippet[]>("snippet_list"),
  saveSnippet: (id: number | null, title: string, body: string) =>
    call<Snippet>("snippet_save", { id, title, body }),
  deleteSnippet: (id: number) => call<void>("snippet_delete", { id }),
  useSnippet: (id: number, paste: boolean) => call<void>("snippet_use", { id, paste }),

  displays: () => call<DisplayInfo[]>("display_list"),
  setBrightness: (id: number, value: number) => call<number>("display_set_brightness", { id, value }),
  audio: () => call<AudioSession[]>("audio_list"),
  setVolume: (pid: number, volume: number) => call<void>("audio_set_volume", { pid, volume }),
  setMute: (pid: number, muted: boolean) => call<void>("audio_set_mute", { pid, muted }),

  windows: () => call<WindowInfo[]>("window_list"),
  setTopmost: (hwnd: number, topmost: boolean) => call<void>("window_set_topmost", { hwnd, topmost }),
  keepAwake: () => call<KeepAwakeStatus>("keep_awake_status"),
  /** `minutes` null = until turned off. */
  startKeepAwake: (minutes: number | null) => call<KeepAwakeStatus>("keep_awake_set", { minutes }),
  stopKeepAwake: () => call<KeepAwakeStatus>("keep_awake_stop"),
  autostart: () => call<boolean>("autostart_get"),
  setAutostart: (enabled: boolean) => call<boolean>("autostart_set", { enabled }),

  startPicker: () => call<void>("picker_start"),
  recentColors: () => call<string[]>("recent_colors"),
  startSnip: () => call<void>("snip_start"),
  finishSnip: (x: number, y: number, width: number, height: number) =>
    call<SnipResult>("snip_finish", { x, y, width, height }),
  cancelSnip: () => call<void>("snip_cancel"),

  hotkeys: () => call<HotkeyBinding[]>("hotkey_list"),
  setHotkey: (action: HotkeyAction, accelerator: string) =>
    call<HotkeyBinding[]>("hotkey_set", { action, accelerator }),

  openUrl: (url: string) => (isTauri() ? openUrl(url) : Promise.resolve(void window.open(url, "_blank"))),
};
