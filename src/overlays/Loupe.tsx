import { useEffect, useState } from "react";
import { isTauri, on } from "../lib/api";
import type { PickerFrame } from "../lib/types";

const GRID = 11; // must match GRID in capture.rs

// Browser preview: a static frame so the loupe can be styled without the backend.
const SAMPLE: PickerFrame | null = isTauri()
  ? null
  : {
      x: 812,
      y: 440,
      color: { hex: "#3B82F6", rgb: "rgb(59, 130, 246)", hsl: "hsl(217, 91%, 60%)" },
      pixels: Array.from({ length: GRID * GRID }, (_, i) => (Math.floor(i / GRID) + (i % GRID)) % 3 === 0 ? "#1E40AF" : "#3B82F6"),
    };

/** Magnified pixels around the cursor while the colour picker runs (window ignores the mouse). */
export function Loupe() {
  const [frame, setFrame] = useState<PickerFrame | null>(SAMPLE);
  useEffect(() => on<PickerFrame>("picker-frame", (e) => setFrame(e.payload)), []);
  if (!frame) return null;
  const center = Math.floor((GRID * GRID) / 2);

  return (
    <div className="flex h-full w-full items-start justify-center p-1.5">
      <div className="w-full overflow-hidden rounded-xl border border-black/20 bg-[#202020] shadow-xl">
        <div className="grid" style={{ gridTemplateColumns: `repeat(${GRID}, 1fr)` }}>
          {frame.pixels.map((c, i) => (
            <div
              key={i}
              className="aspect-square"
              style={{ background: c, outline: i === center ? "2px solid white" : undefined, outlineOffset: -2, boxShadow: i === center ? "0 0 0 1px black" : undefined, zIndex: i === center ? 1 : undefined }}
            />
          ))}
        </div>
        <div className="flex items-center gap-2 px-2.5 py-2 text-white">
          <span className="size-5 shrink-0 rounded border border-white/30" style={{ background: frame.color.hex }} />
          <div className="min-w-0 leading-tight">
            <div className="font-mono text-[13px] font-semibold">{frame.color.hex}</div>
            <div className="truncate font-mono text-[10px] text-white/65">{frame.color.rgb}</div>
          </div>
        </div>
        <div className="border-t border-white/10 px-2.5 py-1 text-[10px] text-white/60 whitespace-nowrap">Click copies · Esc cancels</div>
      </div>
    </div>
  );
}
