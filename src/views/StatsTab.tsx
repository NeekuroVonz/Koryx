import { useEffect, useState } from "react";
import { ArrowDown, ArrowUp, Cpu, MemoryStick } from "lucide-react";
import { api, isTauri, on } from "../lib/api";
import { bytes, rate } from "../lib/format";
import type { Telemetry } from "../lib/types";
import { Card, Section, cx } from "../components/ui";

const HISTORY = 30; // 30 samples × 2 s = the last minute

export function StatsTab() {
  const [samples, setSamples] = useState<Telemetry[]>([]);

  useEffect(() => {
    const push = (t: Telemetry | null) => t && setSamples((s) => [...s.slice(-(HISTORY - 1)), t]);
    api.telemetry().then(push);
    const off = on<Telemetry>("telemetry", (e) => push(e.payload));
    // Browser preview has no backend events; poll the mock instead.
    const id = isTauri() ? undefined : window.setInterval(() => api.telemetry().then(push), 2000);
    return () => {
      off();
      window.clearInterval(id);
    };
  }, []);

  const t = samples[samples.length - 1];
  if (!t) {
    return <p className="px-4 py-10 text-center text-ink-3">Collecting the first sample…</p>;
  }

  return (
    <div className="h-full space-y-4 overflow-y-auto px-3 pb-3">
      <Section title="Live usage">
        <div className="grid grid-cols-2 gap-2">
          <Meter icon={Cpu} label="CPU" value={t.cpu} detail="All cores" series={samples.map((s) => s.cpu)} />
          <Meter icon={MemoryStick} label="Memory" value={t.ram} detail={`${bytes(t.ramUsed)} of ${bytes(t.ramTotal)}`} series={samples.map((s) => s.ram)} />
        </div>
      </Section>
      <Section title="Network">
        <Card className="divide-y divide-line">
          <NetRow icon={ArrowDown} label="Download" value={t.down} series={samples.map((s) => s.down)} />
          <NetRow icon={ArrowUp} label="Upload" value={t.up} series={samples.map((s) => s.up)} />
        </Card>
      </Section>
      <p className="px-1 text-[11px] text-ink-3">Updates every 2 seconds. The tray icon tooltip shows the same numbers.</p>
    </div>
  );
}

function Meter({ icon: Icon, label, value, detail, series }: { icon: typeof Cpu; label: string; value: number; detail: string; series: number[] }) {
  const pct = Math.max(0, Math.min(100, value));
  const tone = pct >= 90 ? "bg-danger" : pct >= 75 ? "bg-warn" : "bg-accent";
  return (
    <Card className="flex flex-col gap-2 p-3">
      <div className="flex items-center gap-1.5 text-[12px] text-ink-2">
        <Icon size={14} strokeWidth={1.75} aria-hidden />
        {label}
      </div>
      <div className="tabular font-display text-[26px] leading-none font-semibold">
        {Math.round(pct)}
        <span className="text-[14px] font-normal text-ink-3">%</span>
      </div>
      <div className="h-1.5 overflow-hidden rounded-full bg-layer" role="meter" aria-label={`${label} usage`} aria-valuenow={Math.round(pct)} aria-valuemin={0} aria-valuemax={100}>
        <div className={cx("h-full rounded-full transition-[width] duration-500 ease-fluent", tone)} style={{ width: `${pct}%` }} />
      </div>
      <Sparkline values={series} max={100} />
      <div className="truncate text-[11px] text-ink-3">{detail}</div>
    </Card>
  );
}

function NetRow({ icon: Icon, label, value, series }: { icon: typeof Cpu; label: string; value: number; series: number[] }) {
  return (
    <div className="flex items-center gap-3 px-3 py-2.5">
      <span className="grid size-7 shrink-0 place-items-center rounded-md bg-accent-soft text-accent">
        <Icon size={14} strokeWidth={2} aria-hidden />
      </span>
      <div className="min-w-0">
        <div className="text-[12px] text-ink-2">{label}</div>
        <div className="tabular text-[15px] font-semibold">{rate(value)}</div>
      </div>
      <div className="ml-auto w-28">
        <Sparkline values={series} max={Math.max(...series, 1)} />
      </div>
    </div>
  );
}

function Sparkline({ values, max }: { values: number[]; max: number }) {
  const w = 120;
  const h = 28;
  if (values.length < 2) return <div style={{ height: h }} />;
  const step = w / (HISTORY - 1);
  const offset = w - (values.length - 1) * step;
  const pts = values.map((v, i) => `${(offset + i * step).toFixed(1)},${(h - (Math.min(v, max) / max) * (h - 2) - 1).toFixed(1)}`);
  return (
    <svg viewBox={`0 0 ${w} ${h}`} preserveAspectRatio="none" className="h-7 w-full text-accent" aria-hidden>
      <polyline points={`${offset},${h} ${pts.join(" ")} ${w},${h}`} fill="currentColor" opacity="0.12" stroke="none" />
      <polyline points={pts.join(" ")} fill="none" stroke="currentColor" strokeWidth="1.5" vectorEffect="non-scaling-stroke" strokeLinejoin="round" />
    </svg>
  );
}
