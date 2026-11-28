import { useCallback, useEffect, useState, useSyncExternalStore } from "react";
import {
  AppWindow,
  Check,
  Coffee,
  Copy,
  ExternalLink,
  Keyboard,
  Pin,
  Pipette,
  RefreshCw,
  ScanText,
} from "lucide-react";
import { api, errorMessage, isTauri, on } from "../lib/api";
import { accelerator, countdown, formatColor, isUrl, type ColorFormat } from "../lib/format";
import type { HotkeyAction, HotkeyBinding, KeepAwakeStatus, PickedColor, SnipResult, WindowInfo } from "../lib/types";
import { Button, Card, ErrorLine, IconButton, Section, Switch, cx, useFlash } from "../components/ui";

// Picks and snips finish while the popover is hidden (and this tab may not be mounted),
// so results are kept at module level from the moment the bundle loads.
type Capture = { color: PickedColor | null; snip: SnipResult | null };
let capture: Capture = { color: null, snip: null };
const subscribers = new Set<() => void>();
const setCapture = (patch: Partial<Capture>) => {
  capture = { ...capture, ...patch };
  subscribers.forEach((fn) => fn());
};
if (isTauri()) {
  on<PickedColor>("color-picked", (e) => setCapture({ color: e.payload }));
  on<SnipResult>("snip-result", (e) => setCapture({ snip: e.payload }));
}
const useCapture = () =>
  useSyncExternalStore(
    (fn) => (subscribers.add(fn), () => void subscribers.delete(fn)),
    () => capture,
  );

const ACTION_LABEL: Record<HotkeyAction, string> = {
  clipboard: "Open clipboard",
  colorPicker: "Color picker",
  ocr: "Screen OCR / QR",
  alwaysOnTop: "Pin active window on top",
};

export function ToolsTab() {
  const [error, setError] = useState<string | null>(null);
  const [hotkeys, setHotkeys] = useState<HotkeyBinding[]>([]);
  useEffect(() => {
    api.hotkeys().then(setHotkeys, (e) => setError(errorMessage(e)));
  }, []);
  const keyFor = (a: HotkeyAction) => hotkeys.find((h) => h.action === a && !h.error)?.accelerator;

  return (
    <div className="h-full space-y-4 overflow-y-auto px-3 pb-3">
      <ErrorLine message={error} />
      <div className="anim-rise grid grid-cols-2 gap-2">
        <QuickAction icon={Pipette} title="Pick a color" shortcut={keyFor("colorPicker")} onClick={() => api.startPicker().catch((e) => setError(errorMessage(e)))} />
        <QuickAction icon={ScanText} title="Grab text or QR" shortcut={keyFor("ocr")} onClick={() => api.startSnip().catch((e) => setError(errorMessage(e)))} />
      </div>
      <LastCapture onError={setError} />
      <Colors onError={setError} />
      <KeepAwake onError={setError} />
      <Windows onError={setError} />
      <Settings hotkeys={hotkeys} setHotkeys={setHotkeys} onError={setError} />
    </div>
  );
}

function QuickAction({ icon: Icon, title, shortcut, onClick }: { icon: typeof Pipette; title: string; shortcut?: string; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="focus-ring group flex flex-col items-start gap-2 rounded-lg border border-line bg-card p-3 text-left transition-[background-color,transform] duration-150 ease-fluent hover:bg-card-hover active:scale-[0.98]"
    >
      <span className="grid size-8 place-items-center rounded-md bg-accent-soft text-accent">
        <Icon size={16} strokeWidth={1.9} aria-hidden />
      </span>
      <span className="text-[13px] font-semibold">{title}</span>
      {shortcut && <kbd className="rounded border border-line bg-layer px-1.5 font-sans text-[11px] text-ink-3">{shortcut}</kbd>}
    </button>
  );
}

function LastCapture({ onError }: { onError: (m: string | null) => void }) {
  const { color, snip } = useCapture();
  const [copied, flash] = useFlash();
  if (!color && !snip) return null;
  const copy = (text: string, key: string) =>
    api.copyText(text).then(() => flash(key), (e) => onError(errorMessage(e)));
  const snipText = snip?.qr[0] ?? snip?.text.trim() ?? "";

  return (
    <Section title="Last capture">
      <Card className="divide-y divide-line">
        {color && (
          <div className="flex items-center gap-3 px-3 py-2.5">
            <span className="size-9 shrink-0 rounded-md border border-line" style={{ background: color.hex }} aria-hidden />
            <div className="flex min-w-0 flex-1 flex-wrap gap-1">
              {(["hex", "rgb", "hsl"] as const).map((f) => (
                <button
                  key={f}
                  type="button"
                  onClick={() => copy(color[f], f)}
                  className="focus-ring inline-flex items-center gap-1 rounded border border-line bg-layer px-1.5 py-0.5 font-mono text-[11px] hover:bg-card-hover"
                  title={`Copy ${f.toUpperCase()}`}
                >
                  {copied === f ? <Check size={11} className="text-success" aria-hidden /> : null}
                  {color[f]}
                </button>
              ))}
            </div>
          </div>
        )}
        {snip && snipText && (
          <div className="flex items-start gap-2 px-3 py-2.5">
            <p className="line-clamp-4 min-w-0 flex-1 text-[12px] break-words whitespace-pre-wrap select-text">
              {snip.qr.length > 0 && <span className="mr-1 rounded bg-accent-soft px-1 text-[10px] font-semibold text-accent">QR</span>}
              {snipText}
            </p>
            <div className="flex shrink-0">
              {isUrl(snipText) && <IconButton label="Open link" icon={ExternalLink} onClick={() => api.openUrl(snipText.trim())} />}
              <IconButton label="Copy" icon={copied === "snip" ? Check : Copy} onClick={() => copy(snipText, "snip")} />
            </div>
          </div>
        )}
      </Card>
    </Section>
  );
}

function Colors({ onError }: { onError: (m: string | null) => void }) {
  const [colors, setColors] = useState<string[]>([]);
  const [format, setFormat] = useState<ColorFormat>("hex");
  const [copied, flash] = useFlash();
  const { color } = useCapture();
  useEffect(() => {
    api.recentColors().then(setColors, (e) => onError(errorMessage(e)));
  }, [color, onError]);
  if (colors.length === 0) return null;

  return (
    <Section
      title="Recent colors"
      action={
        <div className="flex rounded-md bg-layer p-0.5" role="radiogroup" aria-label="Copy format">
          {(["hex", "rgb", "hsl"] as const).map((f) => (
            <button
              key={f}
              type="button"
              role="radio"
              aria-checked={format === f}
              onClick={() => setFormat(f)}
              className={cx("focus-ring h-6 rounded px-2 text-[11px] font-semibold uppercase", format === f ? "bg-card text-ink shadow-sm" : "text-ink-3 hover:text-ink")}
            >
              {f}
            </button>
          ))}
        </div>
      }
    >
      <div className="flex flex-wrap gap-1.5 px-1">
        {colors.map((hex) => {
          const value = formatColor(hex, format);
          return (
            <button
              key={hex}
              type="button"
              title={`Copy ${value}`}
              aria-label={`Copy ${value}`}
              onClick={() => api.copyText(value).then(() => flash(hex), (e) => onError(errorMessage(e)))}
              className="focus-ring relative grid size-8 place-items-center rounded-md border border-line transition-transform duration-150 ease-fluent hover:scale-110"
              style={{ background: hex }}
            >
              {copied === hex && (
                <span className="grid size-5 place-items-center rounded-full bg-black/55 text-white">
                  <Check size={12} aria-hidden />
                </span>
              )}
            </button>
          );
        })}
      </div>
    </Section>
  );
}

const PRESETS: { label: string; minutes: number | null }[] = [
  { label: "Indefinite", minutes: null },
  { label: "30 min", minutes: 30 },
  { label: "1 hour", minutes: 60 },
  { label: "2 hours", minutes: 120 },
];

function KeepAwake({ onError }: { onError: (m: string | null) => void }) {
  const [status, setStatus] = useState<KeepAwakeStatus>({ active: false, until: null });
  const [, tick] = useState(0);

  useEffect(() => {
    api.keepAwake().then(setStatus, (e) => onError(errorMessage(e)));
    return on<KeepAwakeStatus>("keep-awake", (e) => setStatus(e.payload));
  }, [onError]);
  useEffect(() => {
    if (!status.until) return;
    const id = window.setInterval(() => {
      tick((n) => n + 1);
      if (status.until && Date.now() >= status.until) setStatus({ active: false, until: null });
    }, 1000);
    return () => window.clearInterval(id);
  }, [status.until]);

  const run = (p: Promise<KeepAwakeStatus>) => p.then(setStatus, (e) => onError(errorMessage(e)));

  return (
    <Section title="Keep awake">
      <Card className="p-3">
        <div className="flex items-center gap-3">
          <span className={cx("grid size-8 shrink-0 place-items-center rounded-md", status.active ? "bg-success-soft text-success" : "bg-layer text-ink-3")}>
            <Coffee size={16} strokeWidth={1.9} aria-hidden />
          </span>
          <div className="min-w-0 flex-1" aria-live="polite">
            <div className="text-[13px] font-semibold">{status.active ? "Screen stays on" : "Off"}</div>
            <div className="tabular text-[12px] text-ink-3">
              {status.active ? (status.until ? `${countdown(status.until)} left` : "Until you turn it off") : "Windows sleeps on its normal schedule"}
            </div>
          </div>
          <Switch
            label="Keep awake"
            checked={status.active}
            onChange={(v) => run(v ? api.startKeepAwake(null) : api.stopKeepAwake())}
          />
        </div>
        <div className="mt-3 grid grid-cols-4 gap-1">
          {PRESETS.map((p) => {
            const selected = status.active && (p.minutes === null ? status.until === null : false);
            return (
              <Button key={p.label} className={cx("h-7 px-1 text-[12px]", selected && "border-accent text-accent")} onClick={() => run(api.startKeepAwake(p.minutes))}>
                {p.label}
              </Button>
            );
          })}
        </div>
      </Card>
    </Section>
  );
}

function Windows({ onError }: { onError: (m: string | null) => void }) {
  const [windows, setWindows] = useState<WindowInfo[] | null>(null);
  const load = useCallback(() => {
    api.windows().then(setWindows, (e) => onError(errorMessage(e)));
  }, [onError]);
  useEffect(load, [load]);

  const toggle = (w: WindowInfo) => {
    setWindows((all) => all?.map((x) => (x.hwnd === w.hwnd ? { ...x, topmost: !w.topmost } : x)) ?? null);
    api.setTopmost(w.hwnd, !w.topmost).catch((e) => {
      onError(errorMessage(e));
      load();
    });
  };

  return (
    <Section title="Always on top" action={<IconButton label="Refresh windows" icon={RefreshCw} onClick={load} />}>
      <Card>
        {windows === null ? (
          <div className="h-12" aria-busy="true" />
        ) : windows.length === 0 ? (
          <p className="px-3 py-4 text-center text-[12px] text-ink-3">No open windows found.</p>
        ) : (
          <ul className="max-h-52 divide-y divide-line overflow-y-auto">
            {windows.map((w) => (
              <li key={w.hwnd} className="flex items-center gap-2.5 px-3 py-1.5">
                {w.icon ? (
                  <img src={w.icon} alt="" className="size-4 shrink-0" />
                ) : (
                  <AppWindow size={16} strokeWidth={1.75} className="shrink-0 text-ink-3" aria-hidden />
                )}
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[13px]">{w.title}</div>
                  {w.process && <div className="truncate text-[11px] text-ink-3">{w.process}</div>}
                </div>
                <IconButton label={w.topmost ? `Unpin ${w.title}` : `Keep ${w.title} on top`} icon={Pin} active={w.topmost} onClick={() => toggle(w)} />
              </li>
            ))}
          </ul>
        )}
      </Card>
    </Section>
  );
}

function Settings({
  hotkeys,
  setHotkeys,
  onError,
}: {
  hotkeys: HotkeyBinding[];
  setHotkeys: (h: HotkeyBinding[]) => void;
  onError: (m: string | null) => void;
}) {
  const [autostart, setAutostart] = useState<boolean | null>(null);
  const [recording, setRecording] = useState<HotkeyAction | null>(null);

  useEffect(() => {
    api.autostart().then(setAutostart, (e) => onError(errorMessage(e)));
  }, [onError]);

  useEffect(() => {
    if (!recording) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") return setRecording(null);
      const acc = accelerator(e);
      if (!acc) return;
      setRecording(null);
      api.setHotkey(recording, acc).then(setHotkeys, (err) => onError(errorMessage(err)));
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [recording, setHotkeys, onError]);

  return (
    <Section title="Settings">
      <Card className="divide-y divide-line">
        <div className="flex items-center justify-between gap-3 px-3 py-2.5">
          <div>
            <div className="text-[13px]">Start with Windows</div>
            <div className="text-[11px] text-ink-3">Koryx waits quietly in the tray</div>
          </div>
          <Switch
            label="Start with Windows"
            checked={autostart ?? false}
            disabled={autostart === null}
            onChange={(v) => {
              setAutostart(v);
              api.setAutostart(v).then(setAutostart, (e) => {
                onError(errorMessage(e));
                api.autostart().then(setAutostart);
              });
            }}
          />
        </div>
        <div className="px-3 py-2.5">
          <div className="mb-1.5 flex items-center gap-1.5 text-[13px]">
            <Keyboard size={14} strokeWidth={1.75} className="text-ink-3" aria-hidden />
            Shortcuts
          </div>
          <ul className="space-y-1">
            {hotkeys.map((h) => (
              <li key={h.action} className="flex items-center justify-between gap-2">
                <div className="min-w-0">
                  <div className="truncate text-[12px] text-ink-2">{ACTION_LABEL[h.action]}</div>
                  {h.error && <div className="text-[11px] text-danger">Taken by another app. Pick another shortcut.</div>}
                </div>
                <button
                  type="button"
                  onClick={() => setRecording(recording === h.action ? null : h.action)}
                  aria-label={`Change shortcut for ${ACTION_LABEL[h.action]}, currently ${h.accelerator}`}
                  className={cx(
                    "focus-ring h-7 min-w-20 shrink-0 rounded-md border px-2 font-mono text-[11px] transition-colors",
                    recording === h.action ? "border-accent bg-accent-soft text-accent" : h.error ? "border-danger text-danger" : "border-line bg-layer hover:bg-card-hover",
                  )}
                >
                  {recording === h.action ? "Press keys…" : h.accelerator}
                </button>
              </li>
            ))}
          </ul>
          {recording && <p className="mt-1.5 text-[11px] text-ink-3">Hold Ctrl, Alt, Shift or Win plus a key. Esc cancels.</p>}
        </div>
      </Card>
    </Section>
  );
}
