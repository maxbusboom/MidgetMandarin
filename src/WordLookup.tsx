import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";
import { displayPinyin } from "./pinyin";

type Source = "paper" | "user" | "cedict" | "wiktionary" | "wikidata" | "unihan";

interface Sense {
  simplified: string;
  traditional: string;
  pinyin: string;
  definitions: string[];
  source: Source;
  kind: string;
  vocab_id: number | null;
}

interface Piece {
  text: string;
  pinyin: string;
  gloss: string;
  source: Source | "";
}

interface LookupResult {
  word: string;
  senses: Sense[];
  more: Sense[];
  phrases: Piece[];
  words: Piece[];
  chars: Piece[];
  literal: string | null;
  origin: string | null;
  is_idiom: boolean;
}

const SOURCE_LABEL: Record<Source, string> = {
  paper: "This document",
  user: "Your correction",
  cedict: "CC-CEDICT",
  wiktionary: "Wiktionary",
  wikidata: "Wikidata",
  unihan: "Unihan",
};

const SOURCE_BADGE: Record<Source, string> = {
  paper: "bg-amber-100 text-amber-800",
  user: "bg-violet-100 text-violet-800",
  cedict: "bg-gray-100 text-gray-600",
  wiktionary: "bg-sky-100 text-sky-800",
  wikidata: "bg-emerald-100 text-emerald-800",
  unihan: "bg-gray-100 text-gray-600",
};

// Attribution for whatever dictionary data is on screen (CC BY-SA requires it).
const CREDIT: Partial<Record<Source, string>> = {
  cedict: "CC-CEDICT (CC BY-SA 4.0)",
  wiktionary: "Wiktionary (CC BY-SA 4.0)",
  wikidata: "Wikidata (CC0)",
  unihan: "Unicode Unihan",
};

function SourceBadge({ source }: { source: Source }) {
  return <span className={`rounded px-1 text-[10px] ${SOURCE_BADGE[source]}`}>{SOURCE_LABEL[source]}</span>;
}

// The dictionary lookup + vocab-toggle + AI-help guts, shared between the
// inline WordPopup and the detachable DictionaryWindow (Phase 6) so both
// stay in sync without duplicating the logic. Shows the multi-pass lookup
// from src-tauri/src/lookup.rs: glossaries, dictionary senses, "part of"
// phrases, the word/character breakdown and collapsed specialist meanings.
export function WordLookupPanel({
  word,
  sourceDocId,
  context,
  offset,
  headerActions,
}: {
  word: string;
  sourceDocId: number | null;
  context?: string;
  offset?: number;
  headerActions?: React.ReactNode;
}) {
  // Clicking a phrase or breakdown piece looks it up in place; `trail` is
  // the way back.
  const [query, setQuery] = useState(word);
  const [trail, setTrail] = useState<string[]>([]);
  const [result, setResult] = useState<LookupResult | null>(null);
  const [error, setError] = useState("");
  const [showMore, setShowMore] = useState(false);
  const [fixing, setFixing] = useState(false);
  const [fixEnglish, setFixEnglish] = useState("");
  const [fixPinyin, setFixPinyin] = useState("");
  const [aiHelp, setAiHelp] = useState("");
  const [aiLoading, setAiLoading] = useState(false);
  const [aiError, setAiError] = useState("");

  useEffect(() => {
    setQuery(word);
    setTrail([]);
  }, [word, context, offset]);

  // Only the latest request may set the result: clicking quickly (or the
  // query resetting to a new word) can leave an older lookup in flight.
  const requestId = useRef(0);
  const load = useCallback(() => {
    const id = ++requestId.current;
    setError("");
    invoke<LookupResult>("lookup_word", {
      word: query,
      context: context ?? null,
      // The offset only locates the originally clicked word in the context.
      offset: query === word ? (offset ?? null) : null,
      docId: sourceDocId,
    })
      .then((r) => id === requestId.current && setResult(r))
      .catch((e) => id === requestId.current && setError(String(e)));
  }, [query, word, context, offset, sourceDocId]);

  useEffect(() => {
    setResult(null);
    setShowMore(false);
    setFixing(false);
    setAiHelp("");
    setAiError("");
    load();
  }, [load]);

  function goTo(text: string) {
    if (text === query) return;
    setTrail((t) => [...t, query]);
    setQuery(text);
  }

  function goBack() {
    const prev = trail[trail.length - 1];
    if (!prev) return;
    setTrail(trail.slice(0, -1));
    setQuery(prev);
  }

  async function toggleVocab(sense: Sense) {
    try {
      if (sense.vocab_id != null) {
        await invoke("remove_vocab", { id: sense.vocab_id });
      } else {
        await invoke("add_vocab", {
          simplified: sense.simplified,
          traditional: sense.traditional,
          pinyin: sense.pinyin,
          definition: sense.definitions.join("; "),
          sourceDocId,
        });
      }
      // Lets any open Vocab panel / other DictionaryWindow refresh — vocab
      // membership is shared state across windows (Phase 6).
      emit("vocab-changed");
      load();
    } catch (e) {
      setError(String(e));
    }
  }

  async function saveFix() {
    try {
      await invoke("save_correction", { term: query, pinyin: fixPinyin, english: fixEnglish });
      setFixing(false);
      load();
    } catch (e) {
      setError(String(e));
    }
  }

  async function deleteFix() {
    try {
      await invoke("delete_correction", { term: query });
      load();
    } catch (e) {
      setError(String(e));
    }
  }

  function startFix() {
    const mine = result?.senses.find((s) => s.source === "user");
    setFixEnglish(mine?.definitions[0] ?? "");
    setFixPinyin(mine ? mine.pinyin : "");
    setFixing(true);
  }

  async function runAi(action: "sentence" | "explain") {
    setAiLoading(true);
    setAiError("");
    try {
      setAiHelp(
        action === "sentence"
          ? await invoke<string>("ai_use_in_sentence", { word: query })
          : await invoke<string>("ai_explain_span", { span: query, context: context || query }),
      );
    } catch (e) {
      setAiError(String(e));
    } finally {
      setAiLoading(false);
    }
  }

  const r = result;
  const sources = new Set<Source>();
  r?.senses.forEach((s) => sources.add(s.source));
  if (showMore) r?.more.forEach((s) => sources.add(s.source));
  [...(r?.phrases ?? []), ...(r?.words ?? []), ...(r?.chars ?? [])].forEach((p) => p.source && sources.add(p.source));
  const credits = [...sources].map((s) => CREDIT[s]).filter(Boolean);

  return (
    <div>
      <div className="mb-2 flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-baseline gap-2">
          {trail.length > 0 && (
            <button onClick={goBack} className="shrink-0 text-xs text-blue-600 hover:underline" title="Back">
              ← {trail[trail.length - 1]}
            </button>
          )}
          <span className="font-zh-simplified truncate text-lg font-semibold">{query}</span>
          {r?.is_idiom && <span className="shrink-0 rounded bg-amber-100 px-1 text-[10px] text-amber-800">idiom</span>}
        </div>
        {headerActions}
      </div>

      {error && <p className="text-sm text-red-600">{error}</p>}
      {!error && !r && <p className="text-sm text-gray-400">Looking up…</p>}

      {r && (
        <div className="space-y-3">
          {r.phrases.length > 0 && (
            <div className="rounded bg-amber-50 p-2">
              <p className="mb-1 text-[10px] font-semibold uppercase tracking-wide text-amber-700">Part of</p>
              {r.phrases.map((p) => (
                <button
                  key={p.text}
                  onClick={() => goTo(p.text)}
                  className="block w-full text-left text-sm hover:underline"
                >
                  <span className="font-zh-simplified font-medium">{p.text}</span>{" "}
                  <span className="text-gray-600">{p.gloss}</span>
                </button>
              ))}
            </div>
          )}

          {r.senses.length === 0 && <p className="text-sm text-gray-400">No dictionary entry for the whole word.</p>}

          {r.senses.length > 0 && (
            <div className="space-y-2">
              {r.senses.map((s, i) => (
                <div key={i} className="border-t border-gray-100 pt-2 first:border-t-0 first:pt-0">
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-1.5">
                      <SourceBadge source={s.source} />
                      <span className="text-sm text-gray-500">{displayPinyin(s.pinyin)}</span>
                      {s.source === "user" && (
                        <button onClick={deleteFix} title="Remove your correction" className="text-xs text-gray-400 hover:text-red-600">
                          ✕
                        </button>
                      )}
                    </div>
                    <button
                      onClick={() => toggleVocab(s)}
                      className={`shrink-0 rounded px-2 py-0.5 text-xs ${
                        s.vocab_id != null ? "bg-red-100 text-red-700" : "bg-blue-100 text-blue-700"
                      }`}
                    >
                      {s.vocab_id != null ? "− Remove" : "+ Add"}
                    </button>
                  </div>
                  <p className="text-sm">{s.definitions.join("; ")}</p>
                </div>
              ))}
            </div>
          )}

          {(r.literal || r.origin) && (
            <div className="space-y-0.5 text-xs text-gray-600">
              {r.literal && (
                <p>
                  <span className="font-semibold">Literally:</span> {r.literal}
                </p>
              )}
              {r.origin && (
                <p>
                  <span className="font-semibold">Origin:</span> {r.origin}
                </p>
              )}
            </div>
          )}

          {r.words.length > 0 && (
            <div>
              <p className="mb-1 text-[10px] font-semibold uppercase tracking-wide text-gray-400">Words</p>
              <div className="flex flex-wrap gap-1">
                {r.words.map((p, i) => (
                  <button
                    key={i}
                    onClick={() => goTo(p.text)}
                    title={p.gloss}
                    className="rounded border border-gray-200 px-1.5 py-0.5 text-left hover:bg-gray-50"
                  >
                    <span className="font-zh-simplified">{p.text}</span>{" "}
                    <span className="text-[11px] text-gray-500">{p.gloss.split(";")[0]}</span>
                  </button>
                ))}
              </div>
            </div>
          )}

          {r.chars.length > 0 && (
            <div>
              <p className="mb-1 text-[10px] font-semibold uppercase tracking-wide text-gray-400">Characters</p>
              <div className="space-y-0.5">
                {r.chars.map((p, i) => (
                  <button
                    key={i}
                    onClick={() => goTo(p.text)}
                    className="flex w-full items-baseline gap-2 rounded px-1 text-left hover:bg-gray-50"
                  >
                    <span className="font-zh-simplified text-base">{p.text}</span>
                    <span className="w-14 shrink-0 text-xs text-gray-500">{displayPinyin(p.pinyin)}</span>
                    <span className="truncate text-xs text-gray-700" title={p.gloss}>
                      {p.gloss || "—"}
                    </span>
                  </button>
                ))}
              </div>
            </div>
          )}

          {r.more.length > 0 && (
            <div>
              <button onClick={() => setShowMore((v) => !v)} className="text-xs text-blue-600 hover:underline">
                {showMore ? "▾" : "▸"} More meanings ({r.more.length})
              </button>
              {showMore && (
                <div className="mt-1 space-y-1.5">
                  {r.more.map((s, i) => (
                    <div key={i} className="text-sm">
                      <SourceBadge source={s.source} />{" "}
                      <span className="text-xs text-gray-500">{displayPinyin(s.pinyin)}</span>
                      <p>{s.definitions.join("; ")}</p>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}

          <div className="border-t border-gray-100 pt-2">
            {fixing ? (
              <div className="space-y-1">
                <input
                  value={fixEnglish}
                  onChange={(e) => setFixEnglish(e.target.value)}
                  onKeyDown={(e) => e.key === "Enter" && fixEnglish.trim() && saveFix()}
                  placeholder="Your translation"
                  autoFocus
                  className="w-full rounded border border-gray-300 px-2 py-1 text-sm"
                />
                <input
                  value={fixPinyin}
                  onChange={(e) => setFixPinyin(e.target.value)}
                  onKeyDown={(e) => e.key === "Enter" && fixEnglish.trim() && saveFix()}
                  placeholder="Pinyin (optional)"
                  className="w-full rounded border border-gray-300 px-2 py-1 text-sm"
                />
                <div className="flex justify-end gap-2 text-xs">
                  <button onClick={() => setFixing(false)} className="text-gray-500 hover:underline">
                    Cancel
                  </button>
                  <button
                    onClick={saveFix}
                    disabled={!fixEnglish.trim()}
                    className="rounded bg-blue-600 px-2 py-0.5 text-white disabled:opacity-40"
                  >
                    Save
                  </button>
                </div>
              </div>
            ) : (
              <div className="flex flex-wrap gap-1">
                {!aiHelp && !aiLoading && (
                  <>
                    {r.senses.length > 0 ? (
                      <button
                        onClick={() => runAi("sentence")}
                        className="rounded bg-gray-100 px-2 py-1 text-xs text-gray-700 hover:bg-gray-200"
                      >
                        ✨ Use in a sentence
                      </button>
                    ) : null}
                    {(r.senses.length === 0 || r.is_idiom) && (
                      <button
                        onClick={() => runAi("explain")}
                        className="rounded bg-gray-100 px-2 py-1 text-xs text-gray-700 hover:bg-gray-200"
                      >
                        ✨ {r.senses.length === 0 ? "Ask AI about this" : "Explain in context"}
                      </button>
                    )}
                  </>
                )}
                <button onClick={startFix} className="rounded bg-gray-100 px-2 py-1 text-xs text-gray-700 hover:bg-gray-200">
                  ✎ Fix translation
                </button>
              </div>
            )}
            {aiLoading && <p className="mt-1 text-xs text-gray-400">Asking AI…</p>}
            {aiError && <p className="mt-1 text-xs text-red-600">{aiError}</p>}
            {aiHelp && <p className="mt-1 whitespace-pre-wrap text-sm">{aiHelp}</p>}
          </div>

          {credits.length > 0 && <p className="text-[10px] text-gray-400">Sources: {credits.join(" · ")}</p>}
        </div>
      )}
    </div>
  );
}
