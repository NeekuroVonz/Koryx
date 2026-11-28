import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Activity, ClipboardList, MonitorCog, Wrench, type LucideIcon } from "lucide-react";
import { api, isTauri, on } from "../lib/api";
import { cx } from "../components/ui";
import { ClipboardTab } from "../views/ClipboardTab";
import { HardwareTab } from "../views/HardwareTab";
import { ToolsTab } from "../views/ToolsTab";
import { StatsTab } from "../views/StatsTab";

export type Tab = "clipboard" | "hardware" | "tools" | "stats";

const TABS: { id: Tab; label: string; icon: LucideIcon }[] = [
  { id: "clipboard", label: "Clipboard", icon: ClipboardList },
  { id: "hardware", label: "Hardware", icon: MonitorCog },
  { id: "tools", label: "Tools", icon: Wrench },
  { id: "stats", label: "Stats", icon: Activity },
];

export function Popover() {
  const [tab, setTab] = useState<Tab>("clipboard");
  const tabRefs = useRef<Record<Tab, HTMLButtonElement | null>>({ clipboard: null, hardware: null, tools: null, stats: null });

  // Alt+V and the tray ask for a specific tab.
  useEffect(() => on<Tab>("navigate", (e) => setTab(e.payload)), []);

  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.key === "Escape" && !e.defaultPrevented) api.hidePopover();
      if (e.ctrlKey && /^[1-4]$/.test(e.key)) {
        e.preventDefault();
        setTab(TABS[Number(e.key) - 1].id);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // Roving focus between tabs (WAI-ARIA tabs pattern).
  const onTabKey = (e: KeyboardEvent<HTMLDivElement>) => {
    const i = TABS.findIndex((t) => t.id === tab);
    const next = e.key === "ArrowRight" ? i + 1 : e.key === "ArrowLeft" ? i - 1 : e.key === "Home" ? 0 : e.key === "End" ? TABS.length - 1 : null;
    if (next === null) return;
    e.preventDefault();
    const id = TABS[(next + TABS.length) % TABS.length].id;
    setTab(id);
    tabRefs.current[id]?.focus();
  };

  return (
    <div className={cx("flex h-full w-full justify-center", !isTauri() && "items-center bg-[#d9dde3] p-4 dark:bg-[#111]")}>
      <div
        className={cx(
          "flex h-full w-full flex-col overflow-hidden bg-canvas",
          // Browser preview only: draw the real popover size and frame.
          !isTauri() && "max-h-[560px] max-w-[380px] rounded-lg border border-line shadow-2xl",
        )}
      >
        <header className="flex shrink-0 items-center gap-2 px-3 pt-3 pb-2">
          <div className="flex items-center gap-2 pr-1">
            <span className="grid size-6 place-items-center rounded-md bg-accent font-display text-[13px] font-bold text-on-accent">K</span>
            <span className="font-display text-[14px] font-semibold">Koryx</span>
          </div>
          <div role="tablist" aria-label="Sections" onKeyDown={onTabKey} className="ml-auto flex gap-0.5 rounded-lg bg-layer p-0.5">
            {TABS.map((t, i) => {
              const selected = t.id === tab;
              return (
                <button
                  key={t.id}
                  ref={(el) => {
                    tabRefs.current[t.id] = el;
                  }}
                  type="button"
                  role="tab"
                  id={`tab-${t.id}`}
                  aria-selected={selected}
                  aria-controls={`panel-${t.id}`}
                  tabIndex={selected ? 0 : -1}
                  title={`${t.label} (Ctrl+${i + 1})`}
                  onClick={() => setTab(t.id)}
                  className={cx(
                    "focus-ring relative inline-flex h-7 items-center gap-1.5 rounded-md px-2 text-[12px] font-medium transition-colors duration-150",
                    selected ? "bg-card text-ink shadow-sm" : "text-ink-3 hover:text-ink",
                  )}
                >
                  <t.icon size={14} strokeWidth={1.75} aria-hidden />
                  <span className={cx(!selected && "sr-only")}>{t.label}</span>
                </button>
              );
            })}
          </div>
        </header>

        <main
          role="tabpanel"
          id={`panel-${tab}`}
          aria-labelledby={`tab-${tab}`}
          className="min-h-0 flex-1 overflow-hidden"
        >
          {tab === "clipboard" && <ClipboardTab />}
          {tab === "hardware" && <HardwareTab />}
          {tab === "tools" && <ToolsTab />}
          {tab === "stats" && <StatsTab />}
        </main>
      </div>
    </div>
  );
}
