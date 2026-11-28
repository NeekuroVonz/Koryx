import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import {
  Check,
  ClipboardList,
  Copy,
  FileStack,
  Image as ImageIcon,
  Pencil,
  Pin,
  Plus,
  Search,
  TextQuote,
  Trash2,
  Type,
} from "lucide-react";
import { api, errorMessage, on } from "../lib/api";
import { timeAgo } from "../lib/format";
import type { ClipEntry, Snippet } from "../lib/types";
import { Button, Empty, ErrorLine, IconButton, cx, useFlash } from "../components/ui";

type View = "history" | "snippets";

export function ClipboardTab() {
  const [view, setView] = useState<View>("history");
  const [query, setQuery] = useState("");
  const [error, setError] = useState<string | null>(null);
  const search = useRef<HTMLInputElement>(null);

  useEffect(() => {
    search.current?.focus();
    const refocus = () => search.current?.focus();
    window.addEventListener("focus", refocus);
    return () => window.removeEventListener("focus", refocus);
  }, []);

  return (
    <div className="flex h-full flex-col">
      <div className="flex shrink-0 items-center gap-2 px-3 pb-2">
        <label className="relative flex min-w-0 flex-1 items-center">
          <Search size={14} className="pointer-events-none absolute left-2.5 text-ink-3" aria-hidden />
          <input
            ref={search}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={view === "history" ? "Search clipboard" : "Search snippets"}
            aria-label={view === "history" ? "Search clipboard history" : "Search snippets"}
            className="focus-ring h-8 w-full rounded-md border border-line bg-field pr-2 pl-8 text-[13px] placeholder:text-ink-3 focus-visible:ring-offset-0"
          />
        </label>
        <div className="flex shrink-0 rounded-md bg-layer p-0.5" role="radiogroup" aria-label="Show">
          {(["history", "snippets"] as const).map((v) => (
            <button
              key={v}
              type="button"
              role="radio"
              aria-checked={view === v}
              onClick={() => {
                setView(v);
                setError(null);
                search.current?.focus();
              }}
              className={cx(
                "focus-ring h-7 rounded px-2.5 text-[12px] font-medium capitalize transition-colors",
                view === v ? "bg-card text-ink shadow-sm" : "text-ink-3 hover:text-ink",
              )}
            >
              {v}
            </button>
          ))}
        </div>
      </div>
      <div className="px-3">
        <ErrorLine message={error} />
      </div>
      {view === "history" ? (
        <History query={query} searchRef={search} onError={setError} />
      ) : (
        <Snippets query={query} searchRef={search} onError={setError} />
      )}
    </div>
  );
}

type ListProps = {
  query: string;
  searchRef: React.RefObject<HTMLInputElement | null>;
  onError: (m: string | null) => void;
};

/** Arrow keys move the selection while focus stays in the search box. */
function useListNav(count: number, searchRef: ListProps["searchRef"], keys: (e: globalThis.KeyboardEvent, index: number) => boolean) {
  const [index, setIndex] = useState(0);
  const listRef = useRef<HTMLUListElement>(null);
  useEffect(() => setIndex((i) => Math.min(i, Math.max(0, count - 1))), [count]);
  useEffect(() => {
    listRef.current?.querySelector<HTMLElement>(`[data-index="${index}"]`)?.scrollIntoView({ block: "nearest" });
  }, [index]);
  useEffect(() => {
    const input = searchRef.current;
    if (!input) return;
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        setIndex((i) => Math.max(0, Math.min(count - 1, i + (e.key === "ArrowDown" ? 1 : -1))));
      } else if (count > 0 && keys(e, index)) {
        e.preventDefault();
      }
    };
    input.addEventListener("keydown", onKey);
    return () => input.removeEventListener("keydown", onKey);
  }, [count, index, keys, searchRef]);
  return { index, setIndex, listRef };
}

function History({ query, searchRef, onError }: ListProps) {
  const [items, setItems] = useState<ClipEntry[] | null>(null);
  const [copied, flash] = useFlash();

  const load = useCallback(() => {
    api.clips(query).then(setItems, (e) => onError(errorMessage(e)));
  }, [query, onError]);

  useEffect(load, [load]);
  useEffect(() => on("clipboard-changed", load), [load]);
  useEffect(() => {
    window.addEventListener("focus", load);
    return () => window.removeEventListener("focus", load);
  }, [load]);

  const act = useCallback(
    async (fn: () => Promise<unknown>) => {
      onError(null);
      try {
        await fn();
        load();
      } catch (e) {
        onError(errorMessage(e));
      }
    },
    [load, onError],
  );

  const use = useCallback(
    (item: ClipEntry, paste: boolean) =>
      act(async () => {
        await api.useClip(item.id, paste);
        flash(item.id);
      }),
    [act, flash],
  );

  const list = items ?? [];
  const keys = useCallback(
    (e: globalThis.KeyboardEvent, i: number) => {
      const item = list[i];
      if (!item) return false;
      if (e.key === "Enter") return void use(item, !e.ctrlKey), true;
      if (e.ctrlKey && e.key.toLowerCase() === "p") return void act(() => api.pinClip(item.id, !item.pinned)), true;
      if (e.shiftKey && e.key === "Delete") return void act(() => api.deleteClip(item.id)), true;
      return false;
    },
    [list, use, act],
  );
  const { index, setIndex, listRef } = useListNav(list.length, searchRef, keys);

  if (items === null) return <div className="flex-1" aria-busy="true" />;

  return (
    <>
      {list.length === 0 ? (
        <div className="flex-1">
          <Empty
            icon={ClipboardList}
            title={query ? "No matches" : "Nothing copied yet"}
            hint={query ? "Try a shorter search." : "Copy text, files or images anywhere and they show up here. Press Alt+V to open this list."}
          />
        </div>
      ) : (
        <ul ref={listRef} className="min-h-0 flex-1 space-y-1 overflow-y-auto px-3 pb-2" aria-label="Clipboard history">
          {list.map((item, i) => {
            const image = item.kind === "image";
            const selected = i === index;
            return (
              <li
                key={item.id}
                data-index={i}
                aria-selected={selected}
                onMouseEnter={() => setIndex(i)}
                className={cx(
                  "group anim-rise flex items-start gap-2.5 rounded-lg border px-2.5 py-2 transition-colors duration-100",
                  selected ? "border-line-strong bg-card-hover" : "border-line bg-card",
                )}
              >
                <button
                  type="button"
                  disabled={image}
                  onClick={() => use(item, true)}
                  title={image ? "Images are kept as thumbnails only" : "Paste (Enter)"}
                  className="focus-ring flex min-w-0 flex-1 items-start gap-2.5 rounded text-left disabled:cursor-default"
                >
                  <KindBadge item={item} />
                  <span className="min-w-0 flex-1">
                    <span
                      className={cx(
                        "block text-[13px] break-words text-ink",
                        item.kind === "files" ? "line-clamp-2 font-mono text-[12px]" : "line-clamp-3",
                      )}
                    >
                      {item.kind === "files" ? item.content.split("\n").map((p) => p.split("\\").pop()).join(", ") : item.content}
                    </span>
                    <span className="mt-0.5 block text-[11px] text-ink-3">
                      {copied === item.id ? (
                        <span className="inline-flex items-center gap-1 font-medium text-success">
                          <Check size={12} aria-hidden /> Copied
                        </span>
                      ) : (
                        <>
                          {timeAgo(item.created)}
                          {item.kind === "files" && ` · ${item.content.split("\n").length} file(s)`}
                          {image && " · thumbnail only"}
                        </>
                      )}
                    </span>
                  </span>
                </button>
                <div
                  className={cx(
                    "flex shrink-0 items-center transition-opacity duration-100",
                    selected || item.pinned ? "opacity-100" : "opacity-0 group-focus-within:opacity-100 group-hover:opacity-100",
                  )}
                >
                  <IconButton label={item.pinned ? "Unpin (Ctrl+P)" : "Pin (Ctrl+P)"} icon={Pin} active={item.pinned} onClick={() => act(() => api.pinClip(item.id, !item.pinned))} />
                  {!image && <IconButton label="Copy without pasting (Ctrl+Enter)" icon={Copy} onClick={() => use(item, false)} />}
                  <IconButton label="Delete (Shift+Delete)" icon={Trash2} onClick={() => act(() => api.deleteClip(item.id))} />
                </div>
              </li>
            );
          })}
        </ul>
      )}
      <footer className="flex shrink-0 items-center justify-between gap-2 border-t border-line px-3 py-1.5 text-[11px] text-ink-3">
        <span className="truncate">Enter paste · Ctrl+Enter copy</span>
        {list.some((c) => !c.pinned) && (
          <button type="button" onClick={() => act(api.clearClips)} className="focus-ring shrink-0 rounded px-1 font-medium text-ink-2 hover:text-ink">
            Clear unpinned
          </button>
        )}
      </footer>
    </>
  );
}

function KindBadge({ item }: { item: ClipEntry }) {
  if (item.thumb) {
    return <img src={item.thumb} alt="" className="size-10 shrink-0 rounded border border-line object-cover" />;
  }
  const Icon = item.kind === "files" ? FileStack : item.kind === "image" ? ImageIcon : Type;
  return (
    <span className="mt-0.5 grid size-6 shrink-0 place-items-center rounded bg-layer text-ink-3">
      <Icon size={13} strokeWidth={1.75} aria-hidden />
    </span>
  );
}

function Snippets({ query, searchRef, onError }: ListProps) {
  const [items, setItems] = useState<Snippet[] | null>(null);
  const [editing, setEditing] = useState<Snippet | "new" | null>(null);
  const [copied, flash] = useFlash();

  const load = useCallback(() => {
    api.snippets().then(setItems, (e) => onError(errorMessage(e)));
  }, [onError]);
  useEffect(load, [load]);

  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (items ?? []).filter((s) => !q || s.title.toLowerCase().includes(q) || s.body.toLowerCase().includes(q));
  }, [items, query]);

  const use = useCallback(
    async (s: Snippet, paste: boolean) => {
      onError(null);
      try {
        await api.useSnippet(s.id, paste);
        flash(s.id);
      } catch (e) {
        onError(errorMessage(e));
      }
    },
    [flash, onError],
  );

  const keys = useCallback(
    (e: globalThis.KeyboardEvent, i: number) => {
      const s = shown[i];
      if (!s || editing) return false;
      if (e.key === "Enter") return void use(s, !e.ctrlKey), true;
      return false;
    },
    [shown, use, editing],
  );
  const { index, setIndex, listRef } = useListNav(shown.length, searchRef, keys);

  if (items === null) return <div className="flex-1" aria-busy="true" />;

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {editing ? (
        <SnippetEditor
          snippet={editing === "new" ? null : editing}
          onDone={(saved) => {
            setEditing(null);
            if (saved) load();
            searchRef.current?.focus();
          }}
          onError={onError}
        />
      ) : shown.length === 0 ? (
        <div className="flex-1">
          <Empty
            icon={TextQuote}
            title={query ? "No matching snippets" : "No snippets yet"}
            hint="Save text you paste often, like an email sign-off, an address or a prompt."
          />
        </div>
      ) : (
        <ul ref={listRef} className="min-h-0 flex-1 space-y-1 overflow-y-auto px-3 pb-2" aria-label="Snippets">
          {shown.map((s, i) => (
            <li
              key={s.id}
              data-index={i}
              aria-selected={i === index}
              onMouseEnter={() => setIndex(i)}
              className={cx(
                "group anim-rise flex items-start gap-2 rounded-lg border px-2.5 py-2 transition-colors duration-100",
                i === index ? "border-line-strong bg-card-hover" : "border-line bg-card",
              )}
            >
              <button type="button" onClick={() => use(s, true)} title="Paste (Enter)" className="focus-ring min-w-0 flex-1 rounded text-left">
                <span className="block truncate text-[13px] font-semibold">{s.title}</span>
                <span className="mt-0.5 line-clamp-2 block text-[12px] break-words text-ink-3">
                  {copied === s.id ? <span className="font-medium text-success">Copied</span> : s.body}
                </span>
              </button>
              <div className={cx("flex shrink-0 items-center", i === index ? "opacity-100" : "opacity-0 group-focus-within:opacity-100 group-hover:opacity-100")}>
                <IconButton label="Copy without pasting" icon={Copy} onClick={() => use(s, false)} />
                <IconButton label="Edit" icon={Pencil} onClick={() => setEditing(s)} />
                <IconButton
                  label="Delete"
                  icon={Trash2}
                  onClick={() => api.deleteSnippet(s.id).then(load, (e) => onError(errorMessage(e)))}
                />
              </div>
            </li>
          ))}
        </ul>
      )}
      {!editing && (
        <footer className="flex shrink-0 items-center justify-between gap-2 border-t border-line px-3 py-1.5">
          <span className="truncate text-[11px] text-ink-3">Enter paste · Ctrl+Enter copy</span>
          <Button variant="ghost" icon={Plus} className="h-7 px-2" onClick={() => setEditing("new")}>
            New snippet
          </Button>
        </footer>
      )}
    </div>
  );
}

function SnippetEditor({
  snippet,
  onDone,
  onError,
}: {
  snippet: Snippet | null;
  onDone: (saved: boolean) => void;
  onError: (m: string | null) => void;
}) {
  const [title, setTitle] = useState(snippet?.title ?? "");
  const [body, setBody] = useState(snippet?.body ?? "");
  const [saving, setSaving] = useState(false);

  const save = async () => {
    setSaving(true);
    onError(null);
    try {
      await api.saveSnippet(snippet?.id ?? null, title, body);
      onDone(true);
    } catch (e) {
      onError(errorMessage(e));
      setSaving(false);
    }
  };

  const onKey = (e: KeyboardEvent) => {
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      onDone(false);
    }
    if (e.key === "Enter" && e.ctrlKey) {
      e.preventDefault();
      save();
    }
  };

  return (
    <form
      className="anim-rise flex min-h-0 flex-1 flex-col gap-2 px-3 pb-3"
      onKeyDown={onKey}
      onSubmit={(e) => {
        e.preventDefault();
        save();
      }}
    >
      <label className="flex flex-col gap-1 text-[12px] font-medium text-ink-2">
        Title
        <input
          autoFocus
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          placeholder="e.g. Bank details"
          className="focus-ring h-8 rounded-md border border-line bg-field px-2 text-[13px] font-normal text-ink focus-visible:ring-offset-0"
        />
      </label>
      <label className="flex min-h-0 flex-1 flex-col gap-1 text-[12px] font-medium text-ink-2">
        Text
        <textarea
          value={body}
          onChange={(e) => setBody(e.target.value)}
          placeholder="The text Koryx pastes for you"
          className="focus-ring min-h-24 flex-1 resize-none rounded-md border border-line bg-field p-2 text-[13px] font-normal text-ink focus-visible:ring-offset-0"
        />
      </label>
      <div className="flex justify-end gap-2">
        <Button onClick={() => onDone(false)}>Cancel</Button>
        <Button type="submit" variant="primary" disabled={saving || !title.trim() || !body}>
          {snippet ? "Save changes" : "Save snippet"}
        </Button>
      </div>
    </form>
  );
}
