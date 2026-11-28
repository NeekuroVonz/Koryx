// Fluent-styled primitives shared by every tab.
import { useCallback, useEffect, useRef, useState, type ButtonHTMLAttributes, type ReactNode } from "react";
import type { LucideIcon } from "lucide-react";

export const cx = (...c: (string | false | null | undefined)[]) => c.filter(Boolean).join(" ");

type Variant = "primary" | "secondary" | "ghost";

const VARIANT: Record<Variant, string> = {
  primary: "bg-accent text-on-accent hover:bg-accent-hover border-transparent",
  secondary: "bg-card text-ink border-line hover:bg-card-hover",
  ghost: "bg-transparent text-ink border-transparent hover:bg-card-hover",
};

export function Button({
  variant = "secondary",
  icon: Icon,
  children,
  className,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: Variant; icon?: LucideIcon }) {
  return (
    <button
      type="button"
      {...rest}
      className={cx(
        "focus-ring inline-flex h-8 shrink-0 items-center justify-center gap-1.5 rounded-md border px-3 text-[13px] font-medium whitespace-nowrap",
        "transition-[background-color,transform,opacity] duration-150 ease-fluent active:scale-[0.97]",
        "disabled:pointer-events-none disabled:opacity-45",
        VARIANT[variant],
        className,
      )}
    >
      {Icon && <Icon size={15} strokeWidth={1.75} aria-hidden />}
      {children}
    </button>
  );
}

export function IconButton({
  label,
  icon: Icon,
  active,
  className,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { label: string; icon: LucideIcon; active?: boolean }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      aria-pressed={active}
      {...rest}
      className={cx(
        "focus-ring inline-flex size-7 shrink-0 items-center justify-center rounded-md",
        "transition-[background-color,color,transform] duration-150 ease-fluent hover:bg-card-hover active:scale-[0.94]",
        "disabled:pointer-events-none disabled:opacity-35",
        active ? "text-accent" : "text-ink-3 hover:text-ink",
        className,
      )}
    >
      <Icon size={15} strokeWidth={1.75} aria-hidden fill={active ? "currentColor" : "none"} />
    </button>
  );
}

export function Switch({
  checked,
  onChange,
  label,
  disabled,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={cx(
        "focus-ring relative inline-flex h-5 w-10 shrink-0 items-center rounded-full border transition-colors duration-150",
        "disabled:opacity-45",
        checked ? "border-transparent bg-accent" : "border-line-strong bg-transparent",
      )}
    >
      <span
        className={cx(
          "absolute size-3 rounded-full transition-[transform,background-color] duration-200 ease-fluent",
          checked ? "translate-x-[23px] bg-on-accent" : "translate-x-[4px] bg-ink-2",
        )}
      />
    </button>
  );
}

export function Slider({
  value,
  min = 0,
  max = 100,
  onChange,
  label,
  disabled,
}: {
  value: number;
  min?: number;
  max?: number;
  onChange: (v: number) => void;
  label: string;
  disabled?: boolean;
}) {
  const fill = max > min ? ((value - min) / (max - min)) * 100 : 0;
  return (
    <input
      type="range"
      min={min}
      max={max}
      value={value}
      aria-label={label}
      disabled={disabled}
      onChange={(e) => onChange(Number(e.target.value))}
      style={{ ["--fill" as string]: `${fill}%` }}
      className="w-full min-w-0 disabled:opacity-45"
    />
  );
}

export function Section({ title, action, children }: { title: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section className="anim-rise">
      <div className="mb-1.5 flex h-7 items-center justify-between gap-2 px-1">
        <h2 className="text-[12px] font-semibold tracking-wide text-ink-2">{title}</h2>
        {action}
      </div>
      {children}
    </section>
  );
}

export function Card({ className, children }: { className?: string; children: ReactNode }) {
  return <div className={cx("rounded-lg border border-line bg-card", className)}>{children}</div>;
}

export function Empty({ icon: Icon, title, hint }: { icon: LucideIcon; title: string; hint?: string }) {
  return (
    <div className="flex flex-col items-center justify-center gap-1.5 px-6 py-10 text-center">
      <Icon size={28} strokeWidth={1.5} className="mb-1 text-ink-3" aria-hidden />
      <p className="font-semibold text-ink">{title}</p>
      {hint && <p className="max-w-[260px] text-[12px] text-ink-3">{hint}</p>}
    </div>
  );
}

export function ErrorLine({ message }: { message: string | null }) {
  if (!message) return null;
  return (
    <p role="alert" className="anim-rise px-1 py-1 text-[12px] text-danger">
      {message}
    </p>
  );
}

/** Briefly marks a key (e.g. an item id) as "copied" for instant feedback. */
export function useFlash(ms = 1200) {
  const [key, setKey] = useState<string | number | null>(null);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const flash = useCallback(
    (k: string | number) => {
      setKey(k);
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => setKey(null), ms);
    },
    [ms],
  );
  return [key, flash] as const;
}

/** Runs `fn` at most once per `ms` while called repeatedly, always ending with the last value (slider drags). */
export function useThrottle<A extends unknown[]>(fn: (...args: A) => void, ms: number) {
  const last = useRef(0);
  const pending = useRef<number | undefined>(undefined);
  const latest = useRef(fn);
  latest.current = fn;
  useEffect(() => () => window.clearTimeout(pending.current), []);
  return useCallback(
    (...args: A) => {
      const wait = last.current + ms - Date.now();
      window.clearTimeout(pending.current);
      if (wait <= 0) {
        last.current = Date.now();
        latest.current(...args);
      } else {
        pending.current = window.setTimeout(() => {
          last.current = Date.now();
          latest.current(...args);
        }, wait);
      }
    },
    [ms],
  );
}
