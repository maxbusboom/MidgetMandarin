import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { confirm } from "@tauri-apps/plugin-dialog";
import { FilePlus2, FileText, Loader2, Trash2, Upload } from "lucide-react";
import { Alert, Button, PageHeader, SearchInput, Segmented } from "./ui";

export interface LibraryEntry {
  id: number;
  filename: string;
  title: string;
  added_at: string;
  page_count: number | null;
  character_set: "simplified" | "traditional";
}

type Sort = "recent" | "title";

// Covers survive leaving and re-entering the library without re-fetching.
const thumbnailCache = new Map<number, string>();
let handledImportRequest = 0;

// SQLite's datetime('now') is UTC "YYYY-MM-DD HH:MM:SS".
function formatDate(raw: string): string {
  const d = new Date(raw.replace(" ", "T") + (raw.endsWith("Z") ? "" : "Z"));
  if (Number.isNaN(d.getTime())) return raw;
  // The year only when it isn't this year, so the card's meta line fits.
  const thisYear = d.getFullYear() === new Date().getFullYear();
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric", ...(thisYear ? {} : { year: "numeric" }) });
}

function Cover({ entry }: { entry: LibraryEntry }) {
  const [src, setSrc] = useState(thumbnailCache.get(entry.id));
  const ref = useRef<HTMLDivElement>(null);

  // Render the first page only once the card is near the viewport.
  useEffect(() => {
    if (src) return;
    const el = ref.current;
    if (!el) return;
    const io = new IntersectionObserver(
      (items) => {
        if (!items.some((i) => i.isIntersecting)) return;
        io.disconnect();
        invoke<string>("get_thumbnail", { id: entry.id })
          .then((data) => {
            thumbnailCache.set(entry.id, data);
            setSrc(data);
          })
          .catch(() => {});
      },
      { rootMargin: "400px" },
    );
    io.observe(el);
    return () => io.disconnect();
  }, [entry.id, src]);

  return (
    <div
      ref={ref}
      className="relative aspect-[1/1.38] w-full overflow-hidden rounded-lg border border-line bg-surface shadow-sm transition-all duration-200 group-hover:-translate-y-1 group-hover:shadow-lg"
    >
      {src ? (
        <img
          src={`data:image/png;base64,${src}`}
          alt=""
          draggable={false}
          className="pdf-page h-full w-full object-cover object-top"
        />
      ) : (
        // Placeholder until the page render arrives (or if it can't).
        <div className="flex h-full flex-col justify-between bg-gradient-to-br from-accent-soft to-canvas p-4">
          <span className="font-zh-simplified text-4xl font-semibold text-accent-fg opacity-60">
            {entry.character_set === "traditional" ? "繁" : "简"}
          </span>
          <span className="line-clamp-4 font-display text-sm font-medium text-fg/80">{entry.title}</span>
        </div>
      )}
    </div>
  );
}

function DocumentCard({
  entry,
  onOpen,
  onDelete,
}: {
  entry: LibraryEntry;
  onOpen: () => void;
  onDelete: (e: React.MouseEvent) => void;
}) {
  const meta = [
    entry.page_count != null ? `${entry.page_count} page${entry.page_count === 1 ? "" : "s"}` : null,
    entry.character_set === "traditional" ? "繁體" : "简体",
    formatDate(entry.added_at),
  ].filter(Boolean);

  return (
    <div className="group relative">
      <button onClick={onOpen} className="block w-full rounded-lg text-left">
        <Cover entry={entry} />
        <div className="mt-3 px-0.5">
          <div className="line-clamp-2 text-sm leading-snug font-medium text-fg" title={entry.title}>
            {entry.title}
          </div>
          <div className="mt-1 truncate text-xs text-muted">{meta.join(" · ")}</div>
        </div>
      </button>
      <button
        onClick={onDelete}
        title="Remove from library"
        aria-label={`Remove ${entry.title} from library`}
        className="absolute top-2 right-2 flex h-8 w-8 items-center justify-center rounded-full bg-surface/90 text-muted opacity-0 shadow-md backdrop-blur transition-all group-hover:-translate-y-1 group-hover:opacity-100 hover:text-danger focus-visible:opacity-100"
      >
        <Trash2 size={15} />
      </button>
    </div>
  );
}

export function Library({ onOpen, importRequest }: { onOpen: (id: number) => void; importRequest: number }) {
  const [entries, setEntries] = useState<LibraryEntry[] | null>(null);
  const [error, setError] = useState("");
  const [importing, setImporting] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<Sort>("recent");

  async function refresh() {
    try {
      setEntries(await invoke<LibraryEntry[]>("list_library"));
    } catch (e) {
      setError(String(e));
    }
  }

  useEffect(() => {
    refresh();
  }, []);

  async function handleImport() {
    if (importing) return;
    setImporting(true);
    setError("");
    try {
      await invoke("import_pdf");
      await refresh();
    } catch (e) {
      // Cancelling the file picker isn't an error worth showing.
      if (String(e) !== "no file selected") setError(String(e));
    } finally {
      setImporting(false);
    }
  }

  // ⌘O from anywhere in the app. Tracked outside the component because ⌘O
  // from another screen mounts the Library with the request already bumped.
  useEffect(() => {
    if (importRequest > handledImportRequest) {
      handledImportRequest = importRequest;
      handleImport();
    }
  }, [importRequest]);

  // Drop PDFs anywhere on the window to import them.
  useEffect(() => {
    const unlisten = getCurrentWebview().onDragDropEvent(async (event) => {
      const p = event.payload;
      if (p.type === "enter" || p.type === "over") {
        setDragging(true);
      } else if (p.type === "leave") {
        setDragging(false);
      } else if (p.type === "drop") {
        setDragging(false);
        if (p.paths.length === 0) return;
        setImporting(true);
        setError("");
        try {
          const outcome = await invoke<{ imported: LibraryEntry[]; errors: string[] }>("import_pdf_paths", {
            paths: p.paths,
          });
          if (outcome.errors.length) setError(`Couldn't import ${outcome.errors.join("; ")}`);
          await refresh();
        } catch (e) {
          setError(String(e));
        } finally {
          setImporting(false);
        }
      }
    });
    return () => {
      unlisten.then((f) => f());
    };
  }, []);

  async function handleDelete(entry: LibraryEntry, e: React.MouseEvent) {
    e.stopPropagation();
    // Browser window.confirm() isn't reliably wired up in Tauri's WKWebView —
    // it silently resolved truthy with no dialog shown in testing. The
    // dialog plugin's confirm() shows a real native OS dialog instead.
    const ok = await confirm(`Remove "${entry.title}" from your library? This cannot be undone.`, {
      title: "Remove from library",
      kind: "warning",
    });
    if (!ok) return;
    setError("");
    try {
      await invoke("delete_document", { id: entry.id });
      thumbnailCache.delete(entry.id);
      await refresh();
    } catch (e) {
      setError(String(e));
    }
  }

  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = (entries ?? []).filter((e) => !q || e.title.toLowerCase().includes(q));
    return sort === "title"
      ? [...list].sort((a, b) => a.title.localeCompare(b.title))
      : [...list].sort((a, b) => b.added_at.localeCompare(a.added_at) || b.id - a.id);
  }, [entries, query, sort]);

  const count = entries?.length ?? 0;

  return (
    <div className="relative min-h-full px-6 py-8 lg:px-10">
      <PageHeader
        title="Library"
        subtitle={entries ? `${count} document${count === 1 ? "" : "s"}` : " "}
        actions={
          <>
            {count > 0 && (
              <>
                <SearchInput value={query} onChange={setQuery} placeholder="Search titles" className="w-56" />
                <Segmented
                  value={sort}
                  onChange={setSort}
                  options={[
                    { value: "recent", label: "Recent" },
                    { value: "title", label: "Title" },
                  ]}
                />
              </>
            )}
            <Button variant="primary" icon={FilePlus2} loading={importing} onClick={handleImport} title="Import PDF (⌘O)">
              {importing ? "Importing…" : "Import PDF"}
            </Button>
          </>
        }
      />

      {error && (
        <div className="mb-6">
          <Alert tone="error" onDismiss={() => setError("")}>
            {error}
          </Alert>
        </div>
      )}

      {entries && count === 0 && !importing ? (
        <button
          onClick={handleImport}
          className="flex w-full flex-col items-center justify-center rounded-2xl border-2 border-dashed border-line bg-surface/50 px-6 py-24 text-center transition-colors hover:border-accent hover:bg-accent-soft/40"
        >
          <span className="mb-5 flex h-16 w-16 items-center justify-center rounded-2xl bg-accent-soft text-accent-fg">
            <FileText size={30} />
          </span>
          <span className="font-display text-xl font-semibold text-fg">Your library is empty</span>
          <span className="mt-2 max-w-sm text-sm text-muted">
            Import a Chinese PDF, or drop one anywhere on this window. Click any word while reading to look it up.
          </span>
        </button>
      ) : (
        <div
          className="grid gap-x-6 gap-y-8"
          style={{ gridTemplateColumns: "repeat(auto-fill, minmax(clamp(160px, 13vw, 260px), 1fr))" }}
        >
          {importing && (
            <div>
              <div className="flex aspect-[1/1.38] w-full flex-col items-center justify-center gap-3 rounded-lg border-2 border-dashed border-accent/50 bg-accent-soft/40 text-accent-fg">
                <Loader2 size={26} className="animate-spin" />
                <span className="text-xs font-medium">Importing…</span>
              </div>
            </div>
          )}
          {shown.map((entry) => (
            <DocumentCard
              key={entry.id}
              entry={entry}
              onOpen={() => onOpen(entry.id)}
              onDelete={(e) => handleDelete(entry, e)}
            />
          ))}
        </div>
      )}

      {entries && count > 0 && shown.length === 0 && (
        <p className="py-16 text-center text-sm text-muted">No titles match "{query}".</p>
      )}

      {dragging && (
        <div className="pointer-events-none fixed inset-0 z-50 flex items-center justify-center bg-app/80 p-8 backdrop-blur-sm">
          <div className="flex h-full w-full flex-col items-center justify-center rounded-3xl border-2 border-dashed border-accent bg-accent-soft/50 text-accent-fg">
            <Upload size={40} />
            <span className="mt-4 font-display text-2xl font-semibold">Drop PDFs to import</span>
          </div>
        </div>
      )}
    </div>
  );
}
