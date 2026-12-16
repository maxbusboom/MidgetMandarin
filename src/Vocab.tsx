import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { confirm } from "@tauri-apps/plugin-dialog";
import { BookMarked, Download, Trash2 } from "lucide-react";
import { displayPinyin } from "./pinyin";
import { Alert, Button, IconButton, PageHeader, SearchInput } from "./ui";

interface VocabEntry {
  id: number;
  simplified: string;
  traditional: string;
  pinyin: string;
  definition: string;
  added_at: string;
}

export function Vocab() {
  const [entries, setEntries] = useState<VocabEntry[]>([]);
  const [error, setError] = useState("");
  const [status, setStatus] = useState("");
  const [exporting, setExporting] = useState(false);
  const [query, setQuery] = useState("");

  async function refresh() {
    try {
      setEntries(await invoke<VocabEntry[]>("list_vocab"));
    } catch (e) {
      setError(String(e));
    }
  }

  useEffect(() => {
    refresh();
    // Vocab can also be added/removed from a detached dictionary window or
    // the inline WordPopup (Phase 6) — stay live rather than going stale.
    const unlisten = listen("vocab-changed", () => refresh());
    return () => {
      unlisten.then((f) => f());
    };
  }, []);

  async function handleRemove(entry: VocabEntry) {
    const ok = await confirm(`Remove "${entry.simplified}" from your vocabulary?`, {
      title: "Remove word",
      kind: "warning",
    });
    if (!ok) return;
    try {
      await invoke("remove_vocab", { id: entry.id });
      await refresh();
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleExport() {
    setError("");
    setStatus("");
    setExporting(true);
    try {
      const path = await invoke<string>("export_vocab_to_anki");
      setStatus(`Exported to ${path}`);
    } catch (e) {
      setError(String(e));
    } finally {
      setExporting(false);
    }
  }

  const q = query.trim().toLowerCase();
  const shown = q
    ? entries.filter((e) =>
        [e.simplified, e.traditional, e.pinyin, displayPinyin(e.pinyin), e.definition].some((f) => f.toLowerCase().includes(q)),
      )
    : entries;

  return (
    <div className="px-6 py-8 lg:px-10">
      <PageHeader
        title="Vocabulary"
        subtitle={`${entries.length} saved word${entries.length === 1 ? "" : "s"}`}
        actions={
          <>
            {entries.length > 0 && <SearchInput value={query} onChange={setQuery} placeholder="Search words" className="w-56" />}
            <Button
              variant="primary"
              icon={Download}
              loading={exporting}
              onClick={handleExport}
              disabled={exporting || entries.length === 0}
            >
              {exporting ? "Exporting…" : "Export to Anki"}
            </Button>
          </>
        }
      />

      <div className="space-y-3">
        {status && <Alert tone="success" onDismiss={() => setStatus("")}>{status}</Alert>}
        {error && <Alert tone="error" onDismiss={() => setError("")}>{error}</Alert>}
      </div>

      {entries.length === 0 ? (
        <div className="flex flex-col items-center justify-center rounded-2xl border-2 border-dashed border-line px-6 py-24 text-center">
          <span className="mb-5 flex h-16 w-16 items-center justify-center rounded-2xl bg-accent-soft text-accent-fg">
            <BookMarked size={30} />
          </span>
          <span className="font-display text-xl font-semibold text-fg">No saved words yet</span>
          <span className="mt-2 max-w-sm text-sm text-muted">
            Click a word while reading, then press "+ Add" to save it here for review and Anki export.
          </span>
        </div>
      ) : (
        <div className="mt-2 overflow-hidden rounded-xl border border-line bg-surface shadow-sm">
          <div className="sticky top-0 grid grid-cols-[minmax(7rem,1fr)_minmax(6rem,0.8fr)_3fr_6rem_2.5rem] gap-4 border-b border-line bg-canvas px-4 py-2 text-[11px] font-semibold tracking-wide text-faint uppercase">
            <span>Word</span>
            <span>Pinyin</span>
            <span>Meaning</span>
            <span>Added</span>
            <span />
          </div>
          {shown.map((entry) => (
            <div
              key={entry.id}
              className="group grid grid-cols-[minmax(7rem,1fr)_minmax(6rem,0.8fr)_3fr_6rem_2.5rem] items-center gap-4 border-b border-line px-4 py-3 last:border-b-0 hover:bg-subtle"
            >
              <span className="min-w-0">
                <span className="font-zh-simplified text-lg font-semibold text-fg">{entry.simplified}</span>
                {entry.traditional !== entry.simplified && (
                  <span className="font-zh-traditional ml-2 text-sm text-faint">{entry.traditional}</span>
                )}
              </span>
              <span className="text-sm text-accent-fg">{displayPinyin(entry.pinyin)}</span>
              <span className="line-clamp-2 text-sm text-muted" title={entry.definition}>
                {entry.definition}
              </span>
              <span className="text-xs text-faint">{entry.added_at.slice(0, 10)}</span>
              <IconButton
                icon={Trash2}
                label={`Remove ${entry.simplified}`}
                size="sm"
                onClick={() => handleRemove(entry)}
                className="opacity-0 group-hover:opacity-100 hover:text-danger focus-visible:opacity-100"
              />
            </div>
          ))}
          {shown.length === 0 && <p className="px-4 py-10 text-center text-sm text-muted">No words match "{query}".</p>}
        </div>
      )}
    </div>
  );
}
