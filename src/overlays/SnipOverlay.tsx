import { useEffect, useRef, useState, type PointerEvent } from "react";
import { api, errorMessage, on } from "../lib/api";

type Rect = { x: number; y: number; w: number; h: number };

const normalize = (a: { x: number; y: number }, b: { x: number; y: number }): Rect => ({
  x: Math.min(a.x, b.x),
  y: Math.min(a.y, b.y),
  w: Math.abs(a.x - b.x),
  h: Math.abs(a.y - b.y),
});

/** Fullscreen transparent window: drag a box; Rust captures it, runs OCR + QR and copies the result. */
export function SnipOverlay() {
  const [start, setStart] = useState<{ x: number; y: number } | null>(null);
  const [rect, setRect] = useState<Rect | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const root = useRef<HTMLDivElement>(null);

  // The window is reused between snips.
  useEffect(
    () =>
      on("snip-start", () => {
        setStart(null);
        setRect(null);
        setBusy(false);
        setError(null);
        root.current?.focus();
      }),
    [],
  );

  useEffect(() => {
    root.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") api.cancelSnip();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const down = (e: PointerEvent) => {
    if (busy || e.button !== 0) return;
    (e.target as Element).setPointerCapture(e.pointerId);
    setError(null);
    setStart({ x: e.clientX, y: e.clientY });
    setRect({ x: e.clientX, y: e.clientY, w: 0, h: 0 });
  };
  const move = (e: PointerEvent) => {
    if (start) setRect(normalize(start, { x: e.clientX, y: e.clientY }));
  };
  const up = async () => {
    if (!start || !rect) return;
    setStart(null);
    if (rect.w < 4 || rect.h < 4) {
      setRect(null);
      return;
    }
    setBusy(true);
    try {
      await api.finishSnip(rect.x, rect.y, rect.w, rect.h);
    } catch (e) {
      // The overlay is already hidden on success or failure; show why if it comes back.
      setError(errorMessage(e));
    } finally {
      setBusy(false);
      setRect(null);
    }
  };

  return (
    <div
      ref={root}
      tabIndex={-1}
      role="application"
      aria-label="Drag to select the area to capture. Press Escape to cancel."
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onContextMenu={(e) => {
        e.preventDefault();
        api.cancelSnip();
      }}
      className="fixed inset-0 cursor-crosshair outline-none select-none"
      style={{ background: rect ? "transparent" : "rgba(0,0,0,0.35)" }}
    >
      {rect && (
        <div
          className="absolute border-2 border-white"
          style={{
            left: rect.x,
            top: rect.y,
            width: rect.w,
            height: rect.h,
            // Dim everything outside the selection.
            boxShadow: "0 0 0 100vmax rgba(0,0,0,0.35), 0 0 0 1px rgba(0,0,0,0.6) inset",
          }}
        >
          <span className="tabular absolute -top-6 left-0 rounded bg-black/75 px-1.5 py-0.5 font-mono text-[11px] whitespace-nowrap text-white">
            {Math.round(rect.w)} × {Math.round(rect.h)}
          </span>
        </div>
      )}
      {!start && (
        <div className="pointer-events-none absolute top-6 left-1/2 -translate-x-1/2 rounded-full bg-black/75 px-4 py-2 text-[13px] text-white shadow-lg">
          {error ?? "Drag over text or a QR code · Esc to cancel"}
        </div>
      )}
    </div>
  );
}
