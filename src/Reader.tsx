import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { HighlightIntensity } from "./HighlightIntensity";
import { WordPopup } from "./WordPopup";
import { ChatPanel } from "./ChatPanel";
import { fontFamilyFor, ReadingSettingsPopover, useReadingSettings } from "./ReadingSettings";
import {
  AlignLeft,
  ChevronDown,
  ChevronLeft,
  ChevronUp,
  ExternalLink,
  FileText,
  Loader2,
  Highlighter,
  MessageSquare,
  Palette,
  Type,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { IconButton, Segmented } from "./ui";
import { POS_CATEGORIES, useAppearanceContext, type PosCategory } from "./theme";

// A key to the part-of-speech colours, floating in the reader's corner.
// Each row switches its colour on or off. Hidden entirely when highlighting
// is off (toolbar button); collapses to a small button.
function HighlightLegend() {
  const { appearance, update } = useAppearanceContext();
  if (!appearance.highlights) return null;
  if (!appearance.legend) {
    return (
      <div className="absolute bottom-5 left-5 z-20 rounded-full border border-line bg-surface/95 shadow-lg backdrop-blur">
        <IconButton icon={Palette} label="Show colour key" size="sm" className="rounded-full" onClick={() => update({ legend: true })} />
      </div>
    );
  }
  const off = new Set(appearance.posOff);
  function toggle(id: PosCategory) {
    update({ posOff: off.has(id) ? appearance.posOff.filter((c) => c !== id) : [...appearance.posOff, id] });
  }
  return (
    <div className="absolute bottom-5 left-5 z-20 w-48 rounded-xl border border-line bg-surface/95 p-2 text-xs shadow-lg backdrop-blur">
      <div className="mb-1 flex items-center justify-between pl-1.5">
        <span className="text-[10px] font-semibold tracking-wide text-faint uppercase">Colour key</span>
        <button
          onClick={() => update({ legend: false })}
          title="Hide colour key"
          aria-label="Hide colour key"
          className="rounded p-0.5 text-faint hover:bg-subtle hover:text-fg"
        >
          <X size={13} />
        </button>
      </div>
      <HighlightIntensity className="mb-1 px-1.5 py-1" />
      {POS_CATEGORIES.map((c) => {
        const on = !off.has(c.id);
        return (
          <button
            key={c.id}
            onClick={() => toggle(c.id)}
            role="switch"
            aria-checked={on}
            title={on ? `Stop colouring ${c.label.toLowerCase()}s` : `Colour ${c.label.toLowerCase()}s`}
            className={`flex w-full items-center gap-2 rounded-md px-1.5 py-1 text-left transition-colors hover:bg-subtle ${
              on ? "text-fg" : "text-faint"
            }`}
          >
            {c.id === "i" ? (
              <span className={`font-zh-simplified w-5 shrink-0 text-[10px] ${on ? "hl-i" : ""}`}>成</span>
            ) : (
              <span className={`h-3 w-5 shrink-0 rounded-sm ${on ? `sw-${c.id}` : "border border-line"}`} />
            )}
            <span className={`flex-1 ${on ? "" : "line-through"}`}>{c.label}</span>
            <span className="font-zh-simplified text-faint">{c.example}</span>
          </button>
        );
      })}
    </div>
  );
}

// "i" = idiom/proverb the sidecar merged into one token (sidecar/segmentation.py).
// Other letters are parts of speech (theme.ts POS_CATEGORIES); "o" is uncoloured.
type Bucket = "n" | "v" | "a" | "d" | "r" | "m" | "p" | "c" | "u" | "o" | "i";
type Token = [string, Bucket];
type ContentItem =
  | { type: "text"; tokens: Token[] }
  | { type: "image"; data: string; ext: string; width: number; height: number };

interface DocumentText {
  title: string;
  character_set: "simplified" | "traditional";
  page_count: number | null;
  extracted_text: string;
  content_blocks: ContentItem[][] | null;
  ai_split_pending: number;
}

interface WordBox {
  text: string;
  pos: Bucket;
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

interface PageImage {
  image_data: string;
  width: number;
  height: number;
  words: WordBox[];
}

// `offset` is where `word` starts in `context`, in characters (code points),
// so the lookup can find longer phrases around the click.
type WordClick = (word: string, position: { x: number; y: number }, context?: string, offset?: number) => void;

const charLength = (s: string) => Array.from(s).length;

// Faint per PLAN.md's "faintly highlighted" — light tints only, everything
// else (particles, punctuation, numbers, ...) stays plain. Colours live in
// index.css (hl-*) so they follow light/dark mode and can be switched off.
const BUCKET_CLASS = (b: Bucket) => (b === "o" ? "" : `hl-${b}`);

function Reflow({
  blocks,
  plainText,
  textStyle,
  onWordClick,
}: {
  blocks: ContentItem[][] | null;
  plainText: string;
  textStyle: React.CSSProperties;
  onWordClick: WordClick;
}) {
  if (!blocks) {
    // Pre-Phase-2 imports have no content_blocks — fall back to plain text
    // rather than crash on the missing structure.
    return <div className="whitespace-pre-wrap text-fg" style={textStyle}>{plainText}</div>;
  }

  return (
    <div style={textStyle} className="text-fg">
      {blocks.map((page, pageIdx) => (
        <div key={pageIdx} className="whitespace-pre-wrap">
          {pageIdx > 0 && (
            <div className="my-8 flex items-center gap-3 font-sans text-[11px] tracking-wide text-faint" aria-hidden>
              <span className="h-px flex-1 bg-line" />
              {pageIdx + 1}
              <span className="h-px flex-1 bg-line" />
            </div>
          )}
          {page.map((item, itemIdx) =>
            item.type === "image" ? (
              <img
                key={itemIdx}
                src={`data:image/${item.ext};base64,${item.data}`}
                alt=""
                className="my-4 max-w-full rounded-lg border border-line"
              />
            ) : (
              <span key={itemIdx}>
                {(() => {
                  const sentenceContext = item.tokens.map(([t]) => t).join("");
                  let offset = 0;
                  return item.tokens.map(([text, bucket], tokenIdx) => {
                    const tokenOffset = offset;
                    offset += charLength(text);
                    return text.trim() ? (
                      <span
                        key={tokenIdx}
                        onClick={(e) =>
                          onWordClick(text, { x: e.clientX, y: e.clientY }, sentenceContext, tokenOffset)
                        }
                        className={`word-hover cursor-pointer rounded-sm ${BUCKET_CLASS(bucket)}`}
                      >
                        {text}
                      </span>
                    ) : (
                      <span key={tokenIdx}>{text}</span>
                    );
                  });
                })()}
              </span>
            ),
          )}
        </div>
      ))}
    </div>
  );
}

// Same faint tint used in Reflow, but with alpha so the underlying rendered
// glyphs (baked into the page image) stay legible under the highlight.
const OVERLAY_BUCKET_CLASS = (b: Bucket) => (b === "o" ? "" : `ov-${b}`);

// Neighbouring words on the page stand in for a sentence: enough for the
// lookup to spot a compound or idiom the click is part of.
const PAGE_CONTEXT_WORDS = 10;

const ZOOM_MIN = 0.5;
const ZOOM_MAX = 2;
const ZOOM_STEP = 0.1;

function PageSlot({
  id,
  pageNumber,
  containerWidth,
  zoom,
  splitVersion,
  onWordClick,
}: {
  id: number;
  pageNumber: number;
  containerWidth: number;
  zoom: number;
  splitVersion: number;
  onWordClick: WordClick;
}) {
  const [page, setPage] = useState<PageImage | null>(null);
  // The split the loaded words came from; a new one (splitter changed, AI
  // split finished) re-fetches them while the old page stays on screen.
  const [loadedVersion, setLoadedVersion] = useState(-1);
  const [shouldLoad, setShouldLoad] = useState(false);
  const [error, setError] = useState("");
  const [scale, setScale] = useState(1);
  const rootRef = useRef<HTMLDivElement>(null);
  const imgRef = useRef<HTMLImageElement>(null);

  // Load lazily (with a generous rootMargin so it's ready just before it
  // scrolls into view) rather than fetching every page up front. This only
  // decides *whether* to load — which page is "current" for the page
  // indicator is computed separately in the parent from scroll position, so
  // there's a single source of truth instead of every page's observer
  // racing to report itself.
  useEffect(() => {
    const el = rootRef.current;
    if (!el) return;
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) setShouldLoad(true);
      },
      { root: null, rootMargin: "800px 0px", threshold: 0 },
    );
    io.observe(el);
    return () => io.disconnect();
  }, []);

  useEffect(() => {
    if (!shouldLoad || loadedVersion === splitVersion) return;
    setLoadedVersion(splitVersion);
    invoke<PageImage>("get_page_image", { id, pageNumber })
      .then(setPage)
      .catch((e) => setError(String(e)));
  }, [shouldLoad, loadedVersion, splitVersion, id, pageNumber]);

  function updateScale() {
    if (imgRef.current) {
      setScale(imgRef.current.clientWidth / imgRef.current.naturalWidth);
    }
  }
  useEffect(updateScale, [page, containerWidth, zoom]);

  const displayWidth = Math.max(1, containerWidth * zoom);
  const placeholderHeight = page ? displayWidth * (page.height / page.width) : displayWidth * 1.414;

  return (
    <div ref={rootRef} className="mb-6 flex justify-center" data-page-number={pageNumber}>
      {error ? (
        <p className="text-sm text-danger">{error}</p>
      ) : page ? (
        <div className="relative" style={{ width: displayWidth }}>
          <img
            ref={imgRef}
            src={`data:image/png;base64,${page.image_data}`}
            alt={`Page ${pageNumber + 1}`}
            onLoad={updateScale}
            className="pdf-page w-full rounded-sm shadow-lg ring-1 ring-black/5"
          />
          {page.words.map((w, i) => (
            <div
              key={i}
              onClick={(e) => {
                const before = page.words.slice(Math.max(0, i - PAGE_CONTEXT_WORDS), i).map((x) => x.text).join("");
                const after = page.words.slice(i, i + PAGE_CONTEXT_WORDS + 1).map((x) => x.text).join("");
                onWordClick(w.text, { x: e.clientX, y: e.clientY }, before + after, charLength(before));
              }}
              title={w.text}
              className={`ov-hover absolute cursor-pointer ${OVERLAY_BUCKET_CLASS(w.pos)}`}
              style={{
                left: w.x0 * scale,
                top: w.y0 * scale,
                width: (w.x1 - w.x0) * scale,
                height: (w.y1 - w.y0) * scale,
              }}
            />
          ))}
        </div>
      ) : (
        <div
          className="animate-pulse rounded-sm bg-subtle"
          style={{ width: displayWidth, height: placeholderHeight }}
        />
      )}
    </div>
  );
}

function OriginalPages({
  id,
  pageCount,
  splitVersion,
  onWordClick,
}: {
  id: number;
  pageCount: number;
  splitVersion: number;
  onWordClick: WordClick;
}) {
  const [visiblePage, setVisiblePage] = useState(0);
  const [zoom, setZoom] = useState(1);
  const [containerWidth, setContainerWidth] = useState(0);
  const scrollRef = useRef<HTMLDivElement>(null);
  const pageRefs = useRef<(HTMLDivElement | null)[]>([]);

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const ro = new ResizeObserver(([entry]) => setContainerWidth(entry.contentRect.width));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // The "current" page for the indicator/Prev-Next is whichever page has
  // the most vertical overlap with the scroll viewport — computed directly
  // from layout on every scroll rather than from per-page visibility
  // callbacks, so there's exactly one deterministic answer even mid-scroll.
  useEffect(() => {
    const container = scrollRef.current;
    if (!container) return;
    let raf = 0;
    function updateVisiblePage() {
      raf = 0;
      const containerRect = container!.getBoundingClientRect();
      let best = 0;
      let bestOverlap = -Infinity;
      pageRefs.current.forEach((el, idx) => {
        if (!el) return;
        const rect = el.getBoundingClientRect();
        const overlap = Math.min(rect.bottom, containerRect.bottom) - Math.max(rect.top, containerRect.top);
        if (overlap > bestOverlap) {
          bestOverlap = overlap;
          best = idx;
        }
      });
      setVisiblePage(best);
    }
    function onScroll() {
      if (!raf) raf = requestAnimationFrame(updateVisiblePage);
    }
    updateVisiblePage();
    container.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      container.removeEventListener("scroll", onScroll);
      if (raf) cancelAnimationFrame(raf);
    };
  }, [pageCount]);

  function scrollToPage(n: number) {
    pageRefs.current[n]?.scrollIntoView({ behavior: "smooth", block: "start" });
  }

  const zoomOut = () => setZoom((z) => Math.max(ZOOM_MIN, +(z - ZOOM_STEP).toFixed(2)));
  const zoomIn = () => setZoom((z) => Math.min(ZOOM_MAX, +(z + ZOOM_STEP).toFixed(2)));

  return (
    <div className="relative h-full">
      <div ref={scrollRef} className="h-full overflow-y-auto bg-canvas px-8 pt-8 pb-24">
        {Array.from({ length: pageCount }, (_, pageNumber) => (
          <div
            key={pageNumber}
            ref={(el) => {
              pageRefs.current[pageNumber] = el;
            }}
          >
            <PageSlot
              id={id}
              pageNumber={pageNumber}
              containerWidth={containerWidth}
              zoom={zoom}
              splitVersion={splitVersion}
              onWordClick={onWordClick}
            />
          </div>
        ))}
      </div>

      {/* Floating page and zoom controls, like a PDF viewer's. */}
      <div className="absolute bottom-5 left-1/2 flex -translate-x-1/2 items-center gap-0.5 rounded-full border border-line bg-surface/95 px-2 py-1 text-sm shadow-xl backdrop-blur">
        <IconButton icon={ChevronUp} label="Previous page" size="sm" disabled={visiblePage === 0} onClick={() => scrollToPage(visiblePage - 1)} />
        <span className="min-w-[5.5rem] text-center tabular-nums text-fg">
          {visiblePage + 1} <span className="text-faint">/ {pageCount}</span>
        </span>
        <IconButton
          icon={ChevronDown}
          label="Next page"
          size="sm"
          disabled={visiblePage >= pageCount - 1}
          onClick={() => scrollToPage(visiblePage + 1)}
        />
        <span className="mx-1.5 h-5 w-px bg-line" />
        <IconButton icon={ZoomOut} label="Zoom out" size="sm" disabled={zoom <= ZOOM_MIN} onClick={zoomOut} />
        <button
          onClick={() => setZoom(1)}
          title="Fit page to window width"
          className="h-7 min-w-[3.5rem] rounded-md px-1 tabular-nums text-muted hover:bg-subtle hover:text-fg"
        >
          {Math.round(zoom * 100)}%
        </button>
        <IconButton icon={ZoomIn} label="Zoom in" size="sm" disabled={zoom >= ZOOM_MAX} onClick={zoomIn} />
      </div>
    </div>
  );
}

export function Reader({ id, onBack }: { id: number; onBack: () => void }) {
  const [doc, setDoc] = useState<DocumentText | null>(null);
  const [charSet, setCharSet] = useState<"simplified" | "traditional">("simplified");
  const [view, setView] = useState<"reflow" | "pages">("pages");
  const [error, setError] = useState("");
  const [popup, setPopup] = useState<{
    word: string;
    position: { x: number; y: number };
    context?: string;
    offset?: number;
  } | null>(null);
  const [showSettings, setShowSettings] = useState(false);
  const [showChat, setShowChat] = useState(false);
  const { settings, update: updateSettings } = useReadingSettings();
  const { appearance, update: updateAppearance } = useAppearanceContext();

  // Bumped when the word split changes under an open document: the user
  // picked another splitter, or the AI splitter finished. Re-fetching the
  // document re-splits it (library.rs get_document).
  const [splitVersion, setSplitVersion] = useState(0);
  const [aiSplit, setAiSplit] = useState<{ done: number; total: number } | null>(null);
  const [aiSplitError, setAiSplitError] = useState("");

  useEffect(() => {
    invoke<DocumentText>("get_document", { id })
      .then((d) => {
        setDoc(d);
        if (splitVersion === 0) setCharSet(d.character_set);
        setAiSplit(d.ai_split_pending > 0 ? { done: 0, total: d.ai_split_pending } : null);
      })
      .catch((e) => setError(String(e)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, splitVersion]);

  useEffect(() => {
    const unlisteners = [
      listen("splitter-changed", () => {
        setAiSplitError("");
        setSplitVersion((v) => v + 1);
      }),
      listen<{ doc_id: number; done: number; total: number }>("ai-split-progress", (e) => {
        if (e.payload.doc_id === id) setAiSplit({ done: e.payload.done, total: e.payload.total });
      }),
      listen<{ doc_id: number; failed: number; error: string | null }>("ai-split-finished", (e) => {
        if (e.payload.doc_id !== id) return;
        setAiSplit(null);
        if (e.payload.error) setAiSplitError(e.payload.error);
        setSplitVersion((v) => v + 1);
      }),
    ];
    return () => unlisteners.forEach((u) => u.then((f) => f()));
  }, [id]);

  // If the dictionary has been detached into its own window (Phase 6),
  // route clicks there via a broadcast event instead of opening the inline
  // popup — otherwise both would show for the same click.
  async function handleWordClick(
    word: string,
    position: { x: number; y: number },
    context?: string,
    offset?: number,
  ) {
    const dictWindow = await WebviewWindow.getByLabel("dictionary");
    if (dictWindow) {
      await emit("word-selected", { word, context: context ?? null, offset: offset ?? null, sourceDocId: id });
      await dictWindow.setFocus();
      return;
    }
    setPopup({ word, position, context, offset });
  }

  async function handleDetachChat() {
    const existing = await WebviewWindow.getByLabel("chat");
    if (existing) {
      await existing.setFocus();
    } else {
      new WebviewWindow("chat", {
        url: `/?panel=chat&docId=${id}`,
        title: doc ? `Chat — ${doc.title}` : "Chat",
        width: 420,
        height: 700,
      });
    }
    setShowChat(false);
  }

  return (
    <div className="flex h-full flex-col">
      <header className="relative z-30 flex h-14 shrink-0 items-center gap-3 border-b border-line bg-surface px-3">
        <button
          onClick={onBack}
          className="flex h-9 shrink-0 items-center gap-1 rounded-lg pr-3 pl-2 text-sm font-medium text-muted transition-colors hover:bg-subtle hover:text-fg"
        >
          <ChevronLeft size={18} />
          Library
        </button>
        <span className="h-6 w-px shrink-0 bg-line" />
        <div className="min-w-0 flex-1">
          <h1 className="truncate font-display text-base font-semibold text-fg" title={doc?.title}>
            {doc?.title ?? ""}
          </h1>
        </div>

        <div className="flex shrink-0 items-center gap-2">
          {aiSplit && (
            <span
              className="flex items-center gap-1.5 rounded-full bg-accent-soft px-2.5 py-1 text-xs font-medium text-accent-fg"
              title="Your AI model is splitting this document into words. Colours and clickable words update when it's done."
            >
              <Loader2 size={12} className="animate-spin" />
              AI splitting {aiSplit.done}/{aiSplit.total}
            </span>
          )}
          {aiSplitError && (
            <button
              onClick={() => setAiSplitError("")}
              className="max-w-56 truncate rounded-full bg-danger-soft px-2.5 py-1 text-xs font-medium text-danger"
              title={`AI word splitting stopped: ${aiSplitError} (click to dismiss)`}
            >
              AI splitting stopped
            </button>
          )}
          {view === "reflow" && (
            <>
              <Segmented
                size="sm"
                value={charSet}
                onChange={setCharSet}
                options={[
                  { value: "simplified", label: <span className="font-zh-simplified">简体</span>, title: "Simplified characters" },
                  { value: "traditional", label: <span className="font-zh-traditional">繁體</span>, title: "Traditional characters" },
                ]}
              />
              <div className="relative">
                <IconButton icon={Type} label="Reading settings" active={showSettings} onClick={() => setShowSettings((s) => !s)} />
                {showSettings && (
                  <ReadingSettingsPopover settings={settings} onChange={updateSettings} onClose={() => setShowSettings(false)} />
                )}
              </div>
            </>
          )}
          <Segmented
            value={view}
            onChange={(v) => {
              setView(v);
              setShowSettings(false);
            }}
            options={[
              { value: "pages", label: <><FileText size={14} /> Original</>, title: "The PDF's own pages" },
              { value: "reflow", label: <><AlignLeft size={14} /> Reflow</>, title: "Text only, in your reading settings" },
            ]}
          />
          <IconButton
            icon={Highlighter}
            label={appearance.highlights ? "Turn off part-of-speech colours" : "Turn on part-of-speech colours"}
            active={appearance.highlights}
            onClick={() => updateAppearance({ highlights: !appearance.highlights })}
          />
          <span className="h-6 w-px bg-line" />
          <IconButton icon={MessageSquare} label="Chat about this document" active={showChat} onClick={() => setShowChat((s) => !s)} />
          <IconButton icon={ExternalLink} label="Open chat in a separate window" onClick={handleDetachChat} />
        </div>
      </header>

      <div className="relative min-h-0 flex-1">
        {doc && <HighlightLegend />}
        {error && <p className="p-6 text-sm text-danger">{error}</p>}

        {doc && view === "reflow" && (
          <div className="h-full overflow-y-auto">
            <div
              className="mx-auto px-8 py-12"
              // The width setting is a share of the window, capped so lines stay
              // a readable length on a large screen.
              style={{ width: `${settings.text_width_pct}%`, maxWidth: settings.font_size * 48 + 64 }}
            >
              <h1 className="font-display text-3xl font-semibold text-fg">{doc.title}</h1>
              {doc.page_count != null && (
                <p className="mt-1 mb-8 text-sm text-muted">
                  {doc.page_count} page{doc.page_count === 1 ? "" : "s"}
                </p>
              )}
              <Reflow
                blocks={doc.content_blocks}
                plainText={doc.extracted_text}
                textStyle={{
                  fontFamily: fontFamilyFor(charSet, settings.font_family),
                  fontSize: settings.font_size,
                  lineHeight: settings.line_height,
                }}
                onWordClick={handleWordClick}
              />
            </div>
          </div>
        )}

        {doc && view === "pages" && (
          // Full width regardless of the Reflow-only text-width setting — the
          // zoom control is Original Pages' own way to scale to the screen.
          <OriginalPages id={id} pageCount={doc.page_count ?? 1} splitVersion={splitVersion} onWordClick={handleWordClick} />
        )}
      </div>

      {popup && (
        <WordPopup
          word={popup.word}
          position={popup.position}
          context={popup.context}
          offset={popup.offset}
          sourceDocId={id}
          onClose={() => setPopup(null)}
        />
      )}

      {showChat && <ChatPanel docId={id} onClose={() => setShowChat(false)} />}
    </div>
  );
}
