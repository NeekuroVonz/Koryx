import { useCallback, useEffect, useState } from "react";
import { MonitorX, RefreshCw, Sun, Volume2, VolumeX, Music } from "lucide-react";
import { api, errorMessage } from "../lib/api";
import type { AudioSession, DisplayInfo } from "../lib/types";
import { Card, Empty, ErrorLine, IconButton, Section, Slider, useThrottle } from "../components/ui";

export function HardwareTab() {
  const [error, setError] = useState<string | null>(null);
  return (
    <div className="h-full space-y-4 overflow-y-auto px-3 pb-3">
      <ErrorLine message={error} />
      <Displays onError={setError} />
      <Mixer onError={setError} />
    </div>
  );
}

function Displays({ onError }: { onError: (m: string | null) => void }) {
  const [displays, setDisplays] = useState<DisplayInfo[] | null>(null);
  const [loading, setLoading] = useState(false);

  const load = useCallback(() => {
    setLoading(true);
    api
      .displays()
      .then(setDisplays, (e) => onError(errorMessage(e)))
      .finally(() => setLoading(false));
  }, [onError]);
  useEffect(load, [load]);

  // DDC/CI takes ~50 ms per write; send at most ~6 per second while dragging.
  const send = useThrottle((id: number, value: number) => {
    api.setBrightness(id, value).catch((e) => onError(errorMessage(e)));
  }, 160);

  return (
    <Section title="Monitor brightness" action={<IconButton label="Refresh displays" icon={RefreshCw} onClick={load} disabled={loading} />}>
      <Card>
        {displays === null ? (
          <div className="h-16" aria-busy="true" />
        ) : displays.length === 0 ? (
          <Empty icon={MonitorX} title="No adjustable monitors" hint="External monitors need DDC/CI turned on in their own on-screen menu. Laptop screens use Windows' brightness instead." />
        ) : (
          <ul className="divide-y divide-line">
            {displays.map((d) => (
              <li key={d.id} className="flex items-center gap-3 px-3 py-2.5">
                <Sun size={16} strokeWidth={1.75} className="shrink-0 text-ink-3" aria-hidden />
                <div className="min-w-0 flex-1">
                  <div className="flex items-baseline justify-between gap-2">
                    <span className="truncate text-[13px]">
                      Display {d.id + 1}
                      <span className="text-ink-3"> · {d.name}</span>
                    </span>
                    <span className="tabular shrink-0 text-[12px] text-ink-2">{percent(d)}%</span>
                  </div>
                  <Slider
                    label={`Brightness of display ${d.id + 1}`}
                    value={d.brightness}
                    min={d.min}
                    max={d.max}
                    onChange={(v) => {
                      setDisplays((all) => all?.map((x) => (x.id === d.id ? { ...x, brightness: v } : x)) ?? null);
                      send(d.id, v);
                    }}
                  />
                </div>
              </li>
            ))}
          </ul>
        )}
      </Card>
    </Section>
  );
}

const percent = (d: DisplayInfo) => (d.max > d.min ? Math.round(((d.brightness - d.min) / (d.max - d.min)) * 100) : 0);

function Mixer({ onError }: { onError: (m: string | null) => void }) {
  const [sessions, setSessions] = useState<AudioSession[] | null>(null);

  const load = useCallback(() => {
    api.audio().then(setSessions, (e) => onError(errorMessage(e)));
  }, [onError]);
  useEffect(() => {
    load();
    // Apps start and stop playing; keep the list fresh while the tab is open.
    const id = window.setInterval(load, 5000);
    return () => window.clearInterval(id);
  }, [load]);

  const sendVolume = useThrottle((pid: number, v: number) => {
    api.setVolume(pid, v).catch((e) => onError(errorMessage(e)));
  }, 60);

  const update = (pid: number, patch: Partial<AudioSession>) =>
    setSessions((all) => all?.map((s) => (s.pid === pid ? { ...s, ...patch } : s)) ?? null);

  return (
    <Section title="App volume" action={<IconButton label="Refresh apps" icon={RefreshCw} onClick={load} />}>
      <Card>
        {sessions === null ? (
          <div className="h-16" aria-busy="true" />
        ) : sessions.length === 0 ? (
          <Empty icon={Music} title="No apps are playing audio" hint="Apps appear here once they open an audio stream." />
        ) : (
          <ul className="divide-y divide-line">
            {sessions.map((s) => {
              const pct = Math.round(s.volume * 100);
              return (
                <li key={s.pid} className="flex items-center gap-2 px-2 py-2">
                  <IconButton
                    label={s.muted ? `Unmute ${s.name}` : `Mute ${s.name}`}
                    icon={s.muted ? VolumeX : Volume2}
                    className={s.muted ? "text-danger hover:text-danger" : undefined}
                    onClick={() => {
                      update(s.pid, { muted: !s.muted });
                      api.setMute(s.pid, !s.muted).catch((e) => {
                        update(s.pid, { muted: s.muted });
                        onError(errorMessage(e));
                      });
                    }}
                  />
                  <div className="min-w-0 flex-1">
                    <div className="flex items-baseline justify-between gap-2">
                      <span className="truncate text-[13px]">{s.name}</span>
                      <span className="tabular shrink-0 text-[12px] text-ink-2">{s.muted ? "Muted" : `${pct}%`}</span>
                    </div>
                    <Slider
                      label={`Volume of ${s.name}`}
                      value={pct}
                      onChange={(v) => {
                        update(s.pid, { volume: v / 100 });
                        sendVolume(s.pid, v / 100);
                      }}
                    />
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </Card>
    </Section>
  );
}
