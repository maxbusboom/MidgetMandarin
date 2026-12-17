import { useEffect, useState, type ReactNode } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { Check, Monitor, Moon, Sun } from "lucide-react";
import { AiSettingsSection } from "./AiSettings";
import { HighlightIntensity } from "./HighlightIntensity";
import { SplitterSettingsSection } from "./SplitterSettings";
import { fontFamilyFor, ReadingControls, useReadingSettings } from "./ReadingSettings";
import { isDark, POS_CATEGORIES, THEMES, useAppearanceContext, type Theme } from "./theme";
import { Card, PageHeader, Segmented, Toggle } from "./ui";

function Section({ id, title, description, children }: { id: string; title: string; description?: string; children: ReactNode }) {
  return (
    <section id={id} className="scroll-mt-8">
      <h2 className="font-display text-xl font-semibold text-fg">{title}</h2>
      {description && <p className="mt-1 text-sm text-muted">{description}</p>}
      <Card className="mt-4 p-5">{children}</Card>
    </section>
  );
}

function Row({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-6 py-3 first:pt-0 last:pb-0">
      <div>
        <div className="text-sm font-medium text-fg">{label}</div>
        {hint && <div className="mt-0.5 text-xs text-muted">{hint}</div>}
      </div>
      {children}
    </div>
  );
}

// A miniature of the app drawn in the theme's own colours.
function ThemeCard({ theme, dark, selected, onSelect }: { theme: Theme; dark: boolean; selected: boolean; onSelect: () => void }) {
  const p = theme[dark ? "dark" : "light"];
  const hl = theme.hl[dark ? "dark" : "light"];
  return (
    <button
      onClick={onSelect}
      aria-pressed={selected}
      className={`group rounded-xl border-2 p-1.5 text-left transition-colors ${
        selected ? "border-accent" : "border-transparent hover:border-line"
      }`}
    >
      <div className="flex h-24 overflow-hidden rounded-lg border" style={{ background: p.app, borderColor: p.line }}>
        <div className="flex w-1/4 flex-col gap-1.5 p-2" style={{ background: p.canvas }}>
          <div className="h-3 w-3 rounded-sm" style={{ background: p.accent }} />
          <div className="h-1.5 rounded-full" style={{ background: p.accentSoft }} />
          <div className="h-1.5 rounded-full" style={{ background: p.line }} />
        </div>
        <div className="flex flex-1 flex-col gap-1.5 p-2.5">
          <div className="flex items-center justify-between">
            <div className="h-2 w-10 rounded-full" style={{ background: p.fg }} />
            <div className="h-3 w-8 rounded" style={{ background: p.accent }} />
          </div>
          <div className="flex flex-1 gap-1.5">
            {[0, 1, 2].map((i) => (
              <div key={i} className="flex-1 rounded border" style={{ background: p.surface, borderColor: p.line }}>
                <div className="m-1 h-1 rounded-full" style={{ background: p.muted, opacity: 0.5 }} />
              </div>
            ))}
          </div>
        </div>
      </div>
      <div className="mt-2 flex items-center justify-between px-1">
        <span className="text-sm font-medium text-fg">
          {theme.name} <span className="font-zh-simplified text-muted">{theme.zh}</span>
        </span>
        <span className="flex items-center gap-1" title="Noun, verb, adjective highlight colours">
          {[hl.n, hl.v, hl.a].map((c) => (
            <span key={c} className="h-2.5 w-2.5 rounded-full" style={{ background: `rgb(${c} / 0.6)` }} />
          ))}
          {selected && <Check size={15} className="ml-1 text-accent" />}
        </span>
      </div>
    </button>
  );
}

// A sentence that uses every part of speech the reader colours.
const PREVIEW: [string, string][] = [
  ["我们", "hl-r"], ["在", "hl-p"], ["三", "hl-m"], ["个", "hl-m"], ["细胞", "hl-n"], ["中", "hl-n"], ["研究", "hl-v"],
  ["了", "hl-u"], ["线粒体", "hl-n"], ["的", "hl-u"], ["重要", "hl-a"], ["作用", "hl-n"], ["，", ""], ["而且", "hl-c"],
  ["结果", "hl-n"], ["非常", "hl-d"], ["清楚", "hl-a"], ["，", ""], ["可谓", ""], ["一举两得", "hl-i"], ["。", ""],
];

/** The example sentence as both reader views draw it, so the highlight
 * intensity can be judged before opening a document: Reflow tints behind
 * the text, and a stand-in PDF page (white paper, black serif type, the
 * dark-mode page treatment) with the same blended overlay boxes the
 * Original view puts on top of a real page. */
function HighlightPreview() {
  return (
    <div className="grid gap-3 sm:grid-cols-2">
      <figure>
        <figcaption className="mb-1.5 text-xs text-faint">Reflow</figcaption>
        <div className="font-zh-simplified rounded-lg border border-line bg-app px-4 py-3 text-[15px] leading-loose text-fg">
          {PREVIEW.map(([text, cls], i) => (
            <span key={i} className={cls}>
              {text}
            </span>
          ))}
        </div>
      </figure>
      <figure>
        <figcaption className="mb-1.5 text-xs text-faint">Original page</figcaption>
        {/* isolate: the overlays blend with this paper only, as on a page */}
        <div className="relative isolate overflow-hidden rounded-lg border border-line text-[15px] leading-loose">
          <div aria-hidden className="pdf-page bg-white px-4 py-3 text-black" style={{ fontFamily: PAGE_FONT }}>
            {PREVIEW.map(([text], i) => (
              <span key={i}>{text}</span>
            ))}
          </div>
          <div className="absolute inset-0 px-4 py-3 text-transparent select-none" style={{ fontFamily: PAGE_FONT }}>
            {PREVIEW.map(([text, cls], i) => (
              <span key={i} className={`ov-hover ${cls.replace("hl-", "ov-")}`}>
                {text}
              </span>
            ))}
          </div>
        </div>
      </figure>
    </div>
  );
}

const PAGE_FONT = '"Songti SC", "Noto Serif SC", "STSong", serif';

export function Settings() {
  const { appearance, update } = useAppearanceContext();
  const { settings, update: updateReading } = useReadingSettings();
  const [version, setVersion] = useState("");
  const dark = isDark(appearance);

  useEffect(() => {
    getVersion().then(setVersion).catch(() => {});
  }, []);

  return (
    <div className="mx-auto max-w-3xl px-6 py-8 lg:px-10">
      <PageHeader title="Settings" />

      <div className="space-y-10">
        <Section id="appearance" title="Appearance" description="Themes come in a light and a dark version each.">
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
            {THEMES.map((t) => (
              <ThemeCard key={t.id} theme={t} dark={dark} selected={appearance.theme === t.id} onSelect={() => update({ theme: t.id })} />
            ))}
          </div>

          <div className="mt-5 divide-y divide-line border-t border-line pt-5">
            <Row label="Mode" hint="System follows your Mac's light or dark setting.">
              <Segmented
                value={appearance.mode}
                onChange={(mode) => update({ mode })}
                options={[
                  { value: "system", label: <><Monitor size={14} /> System</> },
                  { value: "light", label: <><Sun size={14} /> Light</> },
                  { value: "dark", label: <><Moon size={14} /> Dark</> },
                ]}
              />
            </Row>
            <Row label="PDF pages in dark mode" hint="White pages can be dimmed, or inverted to light-on-dark.">
              <Segmented
                value={appearance.darkPages}
                onChange={(darkPages) => update({ darkPages })}
                options={[
                  { value: "normal", label: "Normal" },
                  { value: "dim", label: "Dimmed" },
                  { value: "invert", label: "Inverted" },
                ]}
              />
            </Row>
            <Row label="Highlight parts of speech" hint="Faint tints for nouns, verbs, particles and more while reading. Also the highlighter button in the reader.">
              <Toggle label="Highlight parts of speech" checked={appearance.highlights} onChange={(highlights) => update({ highlights })} />
            </Row>
            {appearance.highlights && (
              <div className="py-3">
                <Row label="Highlight intensity" hint="Words stay readable and colours stay visible at every setting. Also in the reader's colour key.">
                  <HighlightIntensity className="w-56" />
                </Row>
                <div className="mt-3">
                  <HighlightPreview />
                </div>
              </div>
            )}
            {appearance.highlights && (
              <div className="py-3">
                <div className="text-sm font-medium text-fg">Parts of speech to colour</div>
                <div className="mt-2 flex flex-wrap gap-1.5">
                  {POS_CATEGORIES.map((c) => {
                    const on = !appearance.posOff.includes(c.id);
                    return (
                      <button
                        key={c.id}
                        role="switch"
                        aria-checked={on}
                        onClick={() =>
                          update({
                            posOff: on ? [...appearance.posOff, c.id] : appearance.posOff.filter((x) => x !== c.id),
                          })
                        }
                        className={`flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-xs transition-colors ${
                          on ? "border-line bg-surface text-fg" : "border-dashed border-line text-faint line-through"
                        }`}
                      >
                        {c.id === "i" ? (
                          <span className={`font-zh-simplified text-[10px] ${on ? "hl-i" : ""}`}>成</span>
                        ) : (
                          <span className={`h-2.5 w-2.5 rounded-full ${on ? `sw-${c.id}` : "bg-line"}`} />
                        )}
                        {c.label}
                      </button>
                    );
                  })}
                </div>
              </div>
            )}
            {appearance.highlights && (
              <Row label="Show colour key" hint="A legend in the corner of the reader; click a part of speech there to switch its colour on or off.">
                <Toggle label="Show colour key" checked={appearance.legend} onChange={(legend) => update({ legend })} />
              </Row>
            )}
          </div>
        </Section>

        <Section id="reading" title="Reading" description="Applies to the Reflow view. Also available from the Aa button while reading.">
          <div
            className="mb-5 rounded-lg border border-line bg-app px-5 py-4 text-fg"
            style={{
              fontFamily: fontFamilyFor("simplified", settings.font_family),
              fontSize: settings.font_size,
              lineHeight: settings.line_height,
            }}
          >
            {PREVIEW.map(([text, cls], i) => (
              <span key={i} className={cls}>
                {text}
              </span>
            ))}
          </div>
          <ReadingControls settings={settings} onChange={updateReading} />
        </Section>

        <Section id="splitter" title="Word splitter" description="How the text is divided into words for colouring and lookup.">
          <SplitterSettingsSection />
        </Section>

        <Section id="ai" title="AI" description="Optional help from a language model, using your own API key.">
          <AiSettingsSection />
        </Section>

        <Section id="about" title="About">
          <div className="space-y-3 text-sm text-muted">
            <p>
              <span className="font-medium text-fg">Midget Mandarin</span>
              {version && <> version {version}</>}. Everything except the optional AI features works offline.
            </p>
            <div>
              <div className="mb-1 font-medium text-fg">Dictionary data</div>
              <ul className="list-inside list-disc space-y-0.5">
                <li>CC-CEDICT (CC BY-SA 4.0)</li>
                <li>Wiktionary, via kaikki.org (CC BY-SA 4.0)</li>
                <li>Wikidata (CC0)</li>
                <li>Unicode Unihan database</li>
              </ul>
            </div>
            <div>
              <div className="mb-1 font-medium text-fg">Fonts</div>
              <p>Inter, Source Serif 4, Noto Sans and Noto Serif CJK (SIL Open Font License).</p>
            </div>
          </div>
        </Section>
      </div>
    </div>
  );
}
