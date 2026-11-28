// Mirrors src-tauri/src/models.rs (serde camelCase).

export type Telemetry = {
  cpu: number;
  ram: number;
  ramUsed: number;
  ramTotal: number;
  /** Bytes per second. */
  up: number;
  down: number;
};

export type ClipKind = "text" | "files" | "image";

export type ClipEntry = {
  id: number;
  kind: ClipKind;
  content: string;
  thumb: string | null;
  pinned: boolean;
  created: number;
};

export type Snippet = { id: number; title: string; body: string; created: number };

export type DisplayInfo = { id: number; name: string; brightness: number; min: number; max: number };

export type AudioSession = { pid: number; name: string; volume: number; muted: boolean };

export type WindowInfo = {
  hwnd: number;
  title: string;
  process: string;
  icon: string | null;
  topmost: boolean;
};

export type KeepAwakeStatus = { active: boolean; until: number | null };

export type SnipResult = { text: string; qr: string[] };

export type PickedColor = { hex: string; rgb: string; hsl: string };

export type PickerFrame = { x: number; y: number; color: PickedColor; pixels: string[] };

export type HotkeyAction = "clipboard" | "colorPicker" | "ocr" | "alwaysOnTop";

export type HotkeyBinding = { action: HotkeyAction; accelerator: string; error: string | null };
