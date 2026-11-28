import { useEffect, useState } from "react";
import { Info } from "lucide-react";
import { isTauri, on } from "../lib/api";

declare global {
  interface Window {
    /** Seeded by Rust when it creates this window, before the event listener exists. */
    __KORYX_TOAST__?: string;
  }
}

/** Small message pill above the tray; Rust shows and hides the window. */
export function Toast() {
  const [toast, setToast] = useState({ text: window.__KORYX_TOAST__ ?? (isTauri() ? "" : "Pinned on top: Calculator"), n: 0 });
  useEffect(() => on<string>("toast", (e) => setToast((t) => ({ text: e.payload, n: t.n + 1 }))), []);
  if (!toast.text) return null;

  return (
    <div className="flex h-full w-full items-center justify-center p-1.5">
      <div
        key={toast.n}
        role="status"
        className="anim-pop flex max-w-full items-center gap-2 rounded-full border border-line bg-card px-4 py-2 text-[13px] text-ink shadow-lg"
      >
        <Info size={15} className="shrink-0 text-accent" aria-hidden />
        <span className="truncate">{toast.text}</span>
      </div>
    </div>
  );
}
