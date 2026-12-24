# Changes

A log of code changes made with Claude, newest last. Each entry gives its date (from the git commit), what changed, where, and why.

---

## 1. Mac application and installer — 2026-12-03 (commit 20efdab)

**Goal:** build Midget Mandarin as a standalone macOS app with a DMG installer.

- **`scripts/build-sidecar.sh`** (new): freezes the Python sidecar (FastAPI on 127.0.0.1:7420) into a self-contained folder with PyInstaller, so the installed app needs no Python. It bundles jieba's dictionary, genanki, uvicorn and PyMuPDF.
- **`src-tauri/src/sidecar.rs`**:
  - Debug builds run the repo's venv `sidecar/main.py`.
  - Release builds run the frozen binary from `Contents/Resources/sidecar/`.
  - The health check retries for up to 15 seconds while the sidecar starts.
  - The sidecar is started with `MIDGET_MANDARIN_EXIT_WITH_PARENT`.
- **`sidecar/main.py`**: a watchdog thread exits the sidecar when the app quits or crashes, so no orphan process keeps port 7420.
- **`src-tauri/src/cedict.rs`** and **`lib.rs`**: `cedict.sqlite` is opened from the app's resource folder in release builds and from the repo in debug builds.
- **`src-tauri/tauri.conf.json`**:
  - Bundles `cedict.sqlite` and the sidecar as resources.
  - Sets the DMG target, minimum macOS version and copyright.
- **`package.json`**: adds the `build:sidecar` and `dist:mac` scripts.
- **`.gitignore`**: ignores the PyInstaller output.

## 2. pkuseg word segmentation — 2026-12-15 (commit 263a0a2)

**Goal:** a more accurate Chinese word splitter than jieba, especially for technical text.

- **`sidecar/segmentation.py`**:
  - **pkuseg is the main segmenter:** it uses spacy-pkuseg with the `spacy_ontonotes` model and part-of-speech tagging. jieba remains the fallback if pkuseg can't load.
  - **Exact text partition:** pkuseg drops whitespace, so a realignment step makes the tokens cover the original text exactly. Highlight offsets stay correct.
  - **Highlighting:** only Chinese tokens get part-of-speech colours. pkuseg tags English words as verbs, so non-Chinese tokens are plain.
  - **Offline:** pkuseg's model download function is disabled, so it never goes to the network. `PKUSEG_HOME` points at the bundled models.
- **`sidecar/main.py`**: warms up the segmenter at startup, so the first page isn't slow.
- **`scripts/build-sidecar.sh`**:
  - Downloads the pkuseg models into `sidecar/pkuseg_models` if they are missing, and bundles them.
  - Adds `--collect-all srsly`. Without it the frozen app silently fell back to jieba.
- **`sidecar/requirements.txt`**: adds `spacy-pkuseg==1.0.2`.
- **`sidecar/pdf_extract.py`**: comment updates only.

## 3. Multi-pass word lookup — 2026-12-15 (commit c2e8bf3)

**Goal:** better translations for scientific, mathematical and literary text. Clicking a word now checks several sources in order, and every lookup also shows a word and character breakdown.

### Lookup order (`src-tauri/src/lookup.rs`, new)
1. **The paper's own glossary:** terms the author defined in the PDF, e.g. 线粒体自噬(mitophagy).
2. **The user's corrections** (from "✎ Fix translation").
3. **CC-CEDICT:**
   - Entries that only say "variant of / see / used in / surname / abbr." count as weak.
   - References are followed one step (綫 → 線).
4. **Specialist dictionaries (Wiktionary, then Wikidata):**
   - When CC-CEDICT is weak or missing, their senses are shown in full.
   - Otherwise only meanings CC-CEDICT doesn't already give, under a collapsed "More meanings".
5. **"Part of":** longer dictionary entries or idioms that contain the clicked word in its sentence.
6. **Breakdown:**
   - Splits the phrase into dictionary words (forward or backward maximum matching), then into characters.
   - Each character's meaning follows the reading the whole phrase uses (怒发冲冠: 发 = fà "hair").
   - Idioms add **Literally** and **Origin** lines.
7. **Unihan:** last resort for single characters.

### New Rust modules
- **`src-tauri/src/specialist.rs`**: reads `specialist.sqlite` (entries, characters, phrases).
- **`src-tauri/src/glossary.rs`**:
  - Paper-glossary and user-correction storage.
  - The `save_correction` and `delete_correction` commands.
- **`src-tauri/src/lookup.rs`**: the `lookup_word` command. It replaces the old one in `vocab.rs`.

### Changes to existing Rust files
- **`src-tauri/src/library.rs`**: the first time a document is opened, it asks the sidecar for author-defined term/English pairs and saves them. This is best-effort.
- **`src-tauri/src/cedict.rs`**: adds `exists()`.
- **`sidecar.rs`**:
  - Adds `extract_glossary()`.
  - Passes the idiom list path to the sidecar.
- **`lib.rs`**: registers the new modules and commands.
- **`vocab.rs`**: the old lookup code is removed.
- **`src-tauri/migrations/schema.sql`** and **`db.rs`**:
  - New tables `paper_glossary` and `user_glossary`.
  - New column `library.glossary_extracted`.

### Sidecar (Python)
- **`sidecar/paper_glossary.py`** (new): finds "中文术语(English term)" pairs in document text and skips figure and table references.
- **`sidecar/main.py`**: adds a `/glossary` endpoint.
- **`sidecar/segmentation.py`**:
  - English, numbers and ASCII punctuation are split off before pkuseg runs. This fixes garbled words next to brackets, e.g. 线粒体自噬(mitophagy).
  - Known idioms are merged into single tokens tagged `"i"`.

### Dictionary data pipeline
- **`data/specialist/fetch_wikidata.py`** (new):
  - Downloads Chinese/English labels for scientific items: taxa, genes, proteins, diseases, compounds, minerals, maths and physics concepts, units, and similar.
  - Uses QLever, with the Wikidata query service as a fallback.
- **`data/specialist/build_specialist.py`** (new): builds `specialist.sqlite` and `idioms.txt` from:
  - Wiktionary, via the kaikki.org export
  - Wikidata
  - Unihan
- **`scripts/build-dictionaries.sh`** (new) and **`package.json`**:
  - Add `npm run build:dictionaries`.
  - `dist:mac` now runs it first.
- **`src-tauri/tauri.conf.json`**:
  - Bundles `specialist.sqlite` and `idioms.txt`.
  - The copyright line credits all data sources.
- **`.gitignore`**: ignores the downloaded sources, the pkuseg models and the generated idiom list.

### Front end
- **`src/WordLookup.tsx`** (rewritten), sections in order:
  - "Part of"
  - senses with source badges
  - Literally / Origin
  - Words and Characters breakdown (clickable, with a back link)
  - "More meanings"
  - "✎ Fix translation"
  - AI buttons
  - a sources credit footer
- **`src/pinyin.ts`** (new): converts numbered pinyin to tone marks.
- **`src/Reader.tsx`**:
  - Idioms get a dotted underline.
  - Clicks pass the word's position in its sentence, so "Part of" can look around it.
- **`src/WordPopup.tsx`** and **`src/DictionaryWindow.tsx`**: pass the position through; the popup is taller and wider.

### Also included in this commit
- **`offline-dictionary-pipeline/`**: the earlier draft, now superseded. It includes a `__pycache__/*.pyc` file and can be deleted.

## 4. Original Pages is the default view — 2026-12-15 (included in commit c2e8bf3)

**Goal:** documents open showing the PDF's own pages instead of reflowed text.

- **`src/Reader.tsx`**:
  - The reader's initial view is now `"pages"` instead of `"reflow"`.
  - The **Original Pages** button now comes before **Reflow** in the toggle.
  - The choice is not saved, so each document opens in Original Pages.

## 5. Added this changes log — 2026-12-15 (commit b69ac53)

- **`changes.md`** (new): this file. From now on, each code change made with Claude gets an entry here.

## 6. Removed the superseded draft folder — 2026-12-15 (commit b69ac53)

**Goal:** remove dead code that commit c2e8bf3 picked up by accident.

- **`offline-dictionary-pipeline/`** (deleted): the earlier draft of the dictionary pipeline. Removed files:
  - `scripts/build_dictionary.py`
  - `sidecar/paper_glossary.py` and its compiled `__pycache__/*.pyc`
  - `src-tauri/src/dictionary.rs`
- **Why it's safe:** nothing imports or builds from the folder. Its work now lives in:
  - `data/specialist/`
  - `sidecar/paper_glossary.py`
  - `src-tauri/src/lookup.rs`

## 7. Added dates to this log — 2026-12-15 (commit 886a5cb)

- **`changes.md`**: every entry heading now carries its date, taken from the commit's git date.

## 8. Interface redesign: themes, dark mode, new fonts, sidebar, Settings screen — 2026-12-16 (commit 63bfc50)

**Goal:** a better-looking interface that uses the whole screen in fullscreen, with one colour system, better fonts, dark mode, several themes to choose from, and a proper Settings screen.

### Foundations
- **`src/theme.ts`** (new): five built-in themes, each with a light and a dark version:
  - Cinnabar 朱砂 (default)
  - Jade 翡翠
  - Indigo 靛青
  - Sepia 茶褐
  - Graphite 墨
- **Appearance settings:** theme, mode (System / Light / Dark), word-type highlights on/off, and how PDF pages look in dark mode (normal / dimmed / inverted).
  - They are kept in `localStorage`, so they apply before the first paint with no flash of the wrong theme.
  - A change in one window reaches the detached chat and dictionary windows through an `appearance-changed` event.
  - The native macOS title bar follows the mode too.
- **`src/index.css`** (rewritten):
  - Maps the theme colours to Tailwind classes (`bg-surface`, `text-muted`, `border-line`, `bg-accent` and so on). No screen uses raw gray or blue any more.
  - Sets the fonts: Inter for English text and Source Serif 4 for headings, while Noto Sans/Serif stay for Chinese.
  - Adds focus outlines.
  - Reader highlight colours are now classes (`hl-*` for reflowed text, `ov-*` on PDF pages) with light and dark versions.
  - Adds the dark-mode dimming and inverting of PDF pages.
- **`src/ui.tsx`** (new): shared parts:
  - `Button`, `IconButton`, `Segmented` (two-way switch), `Toggle`
  - `Badge`, `Alert`, `TextInput`, `SearchInput`, `PageHeader`, `Card`
- **`src/main.tsx`**: loads the bundled fonts and applies the saved theme before the first render.
- **`index.html`**: the page title is now "Midget Mandarin".
- **`package.json`**: adds the `@fontsource-variable/inter`, `@fontsource-variable/source-serif-4` and `lucide-react` (icons) dependencies.
  - All are bundled into the app, so it stays offline.

### Layout and screens
- **`src/App.tsx`** (rewritten):
  - A left sidebar (Library, Vocabulary with a word count, Settings, and a light/dark/system button) replaces the three header buttons.
  - Below 1024 px wide the sidebar shows icons only.
  - The reader still takes the whole window.
  - Shortcuts: ⌘O imports a PDF, ⌘, opens Settings.
- **`src/Library.tsx`** (rewritten):
  - The grid adds columns and grows its cards to fill the window, so fullscreen is no longer mostly empty space.
  - Each card shows the first page of the document as its cover, with the title, page count, 简体/繁體 and date added.
  - A search box and Recent/Title sorting.
  - PDFs can be dragged onto the window to import them.
  - An "Importing…" card appears while an import runs.
  - New empty state.
  - Cancelling the file picker no longer shows an error.
- **`src/Settings.tsx`** (new): one Settings screen with four sections:
  - **Appearance:** theme cards that show each theme's colours, the mode, PDF pages in dark mode, and highlights.
  - **Reading:** the same controls as the reader's Aa button, plus a live preview sentence.
  - **AI.**
  - **About:** version, dictionary data credits, font licences.
- **`src/AiSettings.tsx`**: now a section of Settings (`AiSettingsSection`) instead of its own page.
- **`src/ReadingSettings.tsx`**: the controls are pulled out into `ReadingControls`, used by both the popover and Settings.
- **`src/Vocab.tsx`**:
  - A table with word, pinyin with tone marks, meaning and date.
  - Search, an Export to Anki button with an icon, and an empty state.
  - The back button is gone; the sidebar handles navigation.

### Reader and dictionary
- **`src/Reader.tsx`**:
  - **Toolbar:** a compact bar with back to Library, the document title, the 简体/繁體 switch, Aa, the Original/Reflow switch, and chat icons.
  - **Original pages:** shown as sheets of paper on a tinted backdrop, with a floating page and zoom bar at the bottom (click the percentage to fit the width).
  - **Reflow:** page dividers with page numbers. Line length is capped on large screens (about 48 characters at 100% width), so text stays readable in fullscreen.
- **`src/WordLookup.tsx`**, **`src/WordPopup.tsx`**, **`src/DictionaryWindow.tsx`**, **`src/ChatPanel.tsx`**:
  - Restyled with the theme colours; source badges work in dark mode.
  - The popup uses icon buttons and closes with Esc.
  - Chat has message bubbles and opens below the reader's toolbar.

### Backend
- **`src-tauri/src/library.rs`**:
  - New `import_pdf_paths` command for drag-and-drop. It imports each file separately and reports non-PDFs and failures by name.
  - The import code is shared with `import_pdf` (`import_path`).
  - New `get_thumbnail` command: renders page 1 at 60 dpi through the sidecar and caches it in `library/thumbnails/`. The cached cover is deleted with its document.
- **`src-tauri/src/lib.rs`**: registers the two commands.
- **`src-tauri/capabilities/default.json`**: allows `core:window:allow-set-theme` (title bar follows the mode).
- **`src-tauri/tauri.conf.json`**: the window opens at 1200×800, with a minimum size of 900×600.

## 9. Softer, theme-matched word highlighting with a colour key — 2026-12-16 (commit ff2a3a4)

**Goal:** make the noun/verb/adjective highlighting less intense, colour it to match each theme, and show what the colours mean.

- **`src/theme.ts`**:
  - **Highlight colours per theme:** each theme now has its own noun, verb, adjective and idiom-underline colours, in light and dark versions, chosen to sit with that theme's palette. For example, Cinnabar uses muted steel blue, sage, terracotta and ochre; Sepia uses dusty blue, olive, rust and brown.
  - **How they're applied:** `applyAppearance` sets them as the `--hl-*` CSS variables.
  - **New setting:** `legend` (show or hide the colour key), on by default.
- **`src/index.css`**:
  - **Highlight colours:** these no longer live in the CSS; theme.ts sets them.
  - **Lower opacities:**
    - Reflow text: 10% (was 14%) in light mode, 14% (was 20%) in dark.
    - On PDF pages: 20% (was 28%) in light mode, 24% (was 32%) in dark.
    - Idiom underline: now 75–80% instead of solid.
  - **Hovering a word on a PDF page** now tints it with the theme's accent instead of amber.
  - **Swatch classes:** new `sw-*` classes for the legend.
- **`src/Reader.tsx`**:
  - New `HighlightLegend`: a small "Colour key" card in the reader's bottom-left corner (Noun, Verb, Adjective, and 成语 for Idiom), drawn in the current theme's colours.
  - The ✕ hides it to a small palette button that brings it back.
  - It doesn't appear when highlighting is turned off.
- **`src/Settings.tsx`**:
  - New "Show colour key" switch under Appearance, shown while highlighting is on.
  - Each theme card shows that theme's three highlight colours.

## 10. Re-joining split words (恶性 + 肿瘤 → 恶性肿瘤), and colouring 区别词 as adjectives — 2026-12-16 (commit ff2a3a4)

**Goal:** fix words the splitter breaks apart. One fragment came out uncoloured beside a coloured word (恶性 / 肿瘤), and a click looked up only half the word. The rule: an uncoloured fragment is joined to its left or right neighbour when the two together are a CC-CEDICT word, otherwise left alone.

### Testing before implementing
- **The rule as first proposed** (join any uncoloured token when the pair is a dictionary word) was run over the full text of the library's documents (about 54,000 characters) and over sentences written to break it. It went wrong often, nearly always through grammar words:
  - 细胞中的作用 → 中的 (中 + 的); 30 times in the library text alone
  - 对本研究 → 对本
  - 门把手 → 门把
  - 来了一个人 → 一个人 (CC-CEDICT: "alone")
- **With the guards below,** it made no wrong joins on the library text, on 34 hand-written test sentences, or on 24 adverb + verb traps (才能, 都会, 将来, 还是, 都要, 均能 …).
- **Correct joins it makes:**
  - 随机效应, 恶性肿瘤, 良性肿瘤, 单克隆抗体
  - 后验概率 (from 后 + 验概率), 先验概率, 置信区间 (from 置信区 + 间)
  - 中位数, 本体论, 等高线, 周围神经, 双侧/单侧, 人工智能
  - 不能, 较大, 一种, …

### Changes
- **`sidecar/segmentation.py`**:
  - **`_merge_fragments`:** any token that isn't a noun, verb or adjective may join its left or right neighbour if the pair is a CC-CEDICT word.
    - The longest result wins; on a tie, the side that is a noun, verb or adjective.
    - A joined token doesn't join again.
    - It takes the tag of its content part, so 恶性肿瘤 is coloured as a noun.
  - **Never joined:**
    - the particles 的 地 得 了 着 过 之 所 and 吗 呢 吧 啊 么
    - prepositions (p), conjunctions (c), modal particles (y), punctuation and whitespace
    - a number + measure word that is already a unit (tag m, 2+ characters, e.g. 一个)
  - **CC-CEDICT word list:** read from `cedict.sqlite`, whose path comes from `MIDGET_MANDARIN_CEDICT` (falls back to the repo copy). If it's missing, nothing is joined.
  - **`_realign` / jieba fallback:** now keep the tagger's tags so the join can use them. Colouring happens after joining.
  - **`_bucket`:** tag b (区别词: 恶性, 随机, 主要, 急性) is now coloured as an adjective instead of left plain.
  - **Unchanged:** tokens still reproduce the input text exactly. Checked on all 1,105 test lines.
- **`src-tauri/src/sidecar.rs`**: passes `MIDGET_MANDARIN_CEDICT` to the sidecar.
- **`src-tauri/src/cedict.rs`**: `cedict_path` is now public for that.

### Effect
- **Original Pages** view uses the new splitting immediately (words are worked out when a page is shown).
- **Reflow** view of documents imported earlier keeps the old splitting until the PDF is re-imported, because its words were stored at import.

## 11. Re-joining words split into two coloured halves (线 + 粒体 → 线粒体) — 2026-12-16 (commit ff2a3a4)

**Goal:** extend entry 10 to splits where both halves got a colour, e.g. 线/n + 粒体/n. Entry 10 only joined uncoloured fragments.

### Testing before implementing
Every place where two adjacent coloured tokens together form a CC-CEDICT word was listed. Sources: the library's documents plus 34 new test sentences of compounds and ambiguous phrases (学生会, 研究生命, 发展中国家, 天气预报说明天 …).

- **At least one half is not a word on its own:** 6 different joins, all correct:
  - 线粒体 (线 + 粒体)
  - 后验概率 (后验 + 概率)
  - 正态分布 (正态 + 分布)
  - 中性粒细胞 (中性粒 + 细胞)
  - 中位数 (中位 + 数)
  - 近似解 (近 + 似解)
- **Both halves are real words:** about 50 different joins. Most are reasonable compounds (临床医学, 自然语言, 深度学习), but some are wrong in context:
  - 每一研究报告多个效应量 ("each study reports …") → 研究报告 "research report"
  - 概率比为1 → 比为

### Rule implemented
Two adjacent coloured tokens are joined only when the pair is a CC-CEDICT word **and** at least one half is not a dictionary word by itself, i.e. it really is a fragment. Two real words are left separate. The lookup's "Part of" already offers the compound (深度 → 深度学习).

### Changes
- **`sidecar/segmentation.py`**:
  - `_merge_fragments` now also joins a coloured token with the coloured token after it, under that rule.
  - The joined word is a noun if its first half is a noun; otherwise it takes the second half's tag.
  - The comment block records the test results and the 研究报告 counter-example.
- **Checked:** tokens still reproduce the input text exactly on all 1,139 test lines.

### Effect
- **Needs a restart:** the sidecar must be restarted to pick this up (restart `npm run tauri dev`). After that, Original Pages view uses it immediately.
- **Reflow:** documents imported earlier need re-importing.

## 12. Colours for every part of speech, and switches to turn highlighting on and off — 2026-12-16 (commit ff2a3a4)

**Goal:** colour all the main parts of speech, not just nouns, verbs and adjectives, and make highlighting easy to switch on and off, as a whole and per category.

### Categories
Grouped from the splitter's PKU tags:

| Category | Tags | Examples |
|---|---|---|
| Noun | n*, s (place), t (time), f (localizer), j (abbreviation) | 书, 家里, 今天, 中 |
| Verb | v* | 看 |
| Adjective | a*, b (区别词), z (状态词) | 好, 恶性 |
| Adverb | d | 很 |
| Pronoun | r | 我 |
| Number & measure | m, q | 三 个 |
| Preposition | p | 在 |
| Conjunction | c | 和 |
| Particle | u, y | 的 了 着 过 吗 呢 吧 |
| Idiom | idiom list, dotted underline | 成语 |

Interjections, onomatopoeia, morphemes and punctuation stay uncoloured.

### Changes
- **`sidecar/segmentation.py`**:
  - New `_CATEGORY` table maps a tag's first letter to its category; `_bucket` uses it.
  - Fragment re-joining (entries 10–11) still looks only at nouns, verbs and adjectives.
- **`src/theme.ts`**:
  - New `POS_CATEGORIES` (label and example for each).
  - **Colours:**
    - Noun, verb and adjective keep each theme's hand-picked colours.
    - Adverb, pronoun, number, preposition and conjunction use shared hues (violet, rose, gold, teal, periwinkle) at each theme's own saturation (`posSaturation`: 14% for Graphite up to 42% for Indigo), with lighter versions in dark mode.
    - Particles use the theme's own grey.
  - New `posOff` appearance setting: the categories switched off. It's written to `<html data-hl-off="…">`.
- **`src/index.css`**:
  - Classes `hl-*` (reflow), `ov-*` (PDF pages) and `sw-*` (swatches) for all nine colours.
  - Rules that blank everything when highlighting is off, or one category when it's in `data-hl-off`.
  - The hover tint still shows on uncoloured words.
- **`src/Reader.tsx`**:
  - New highlighter button in the toolbar turns all part-of-speech colours on or off.
  - The colour key now lists all ten categories with an example word. Clicking a row turns that colour on or off; switched-off rows are struck through.
- **`src/Settings.tsx`**:
  - "Highlight parts of speech" switch.
  - New "Parts of speech to colour" chips to switch each category.
  - The preview sentence now uses every category.

### Effect
- **Original Pages:** shows the new categories once the sidecar restarts (restart `npm run tauri dev`).
- **Reflow:** documents imported earlier show only noun, verb and adjective colours until re-imported.

## 13. Neural word splitter (ONNX) and hard test cases — 2026-12-17 (commit 4e30991)

**Goal:** split words and tag parts of speech from context, using a small transformer that runs on the Mac without PyTorch, and measure it against the old splitter on cases written to be hard.

### Results

| | pkuseg (old) | LTP-base, ONNX int8 (new) |
|---|---|---|
| Hard cases (`sidecar/tests/hard_cases.py`) | 85 / 106 | **98 / 106** |
| UD Chinese GSDSimp test set, word F1 | 81.5 | **84.1** |
| UD Chinese GSDSimp test set, part-of-speech accuracy on correct words | 74.3 | **76.0** |
| Time to split a 35k-character paper | 0.2 s | 4.8 s |
| Added to the app | — | about 150 MB (model 103 MB, runtime about 48 MB) |

- **UD test set:** 500 sentences from a published treebank nobody here wrote, used as the held-out check so the model wasn't picked on my own cases. Its word standard differs from PKU's, which holds every splitter's absolute numbers down.
- **Models compared:**

  | Model | UD word F1 | Hard cases | Size (int8) |
  |---|---|---|---|
  | LTP-tiny | 83.0 | 95 | — |
  | LTP-small | 83.4 | 96 | 13 MB |
  | LTP-base | 84.2 | 97 | 103 MB |

  Base was chosen because correctness came first. Small is a re-export away (see below).
- **ONNX export:** reproduces PyTorch exactly. int8 compression costs at most 0.07 F1 points.
- **Where the new splitter still fails:** 美国会 (read as 美 / 国会), 从马上 ("off the horse", read as 马上 "at once"), 不在家 (在家 kept as one word), 双侧, 自噬, 新冠病毒, 带货, 学而时习之.
- **Where pkuseg failed but the new one doesn't:** 从小学钢琴, 将来上海, 使用户, 和尚未, 人才能, 把手伸, 门把手, 得 meaning "must", 三本书, 一起 as a measure word, 结直肠癌, 幽门螺杆菌, 粒線體, and others.
- **Robustness:** every page of the 3 library PDFs extracted and rendered, plus 128 earlier adversarial lines. Zero partition errors, zero fallbacks.

### Licence (decide before distributing a build)
- LTP's models are free for research by universities and individuals; commercial use, or use by other organisations, needs a paid licence from HIT-SCIR (car@ir.hit.edu.cn).
- HanLP's Chinese models are research and teaching only, and CKIP's are GPL-3.0.
- So the model is never downloaded automatically and is not in git.

### Changes
- **`sidecar/neural_segmenter.py`** (new): runs the exported model with ONNX Runtime.
  - **Input handling:**
    - Text is cut into pieces that fit the model's 512-token window: at sentence ends first, then at clause punctuation, then at a fixed length as a last resort.
    - Traditional characters are converted to simplified for the model's input only, character by character, using a table built from CC-CEDICT. The output always uses the original characters.
  - **Words and tags:**
    - Each word takes the part of speech predicted at its first character.
    - Whitespace never ends up inside a word.
- **`sidecar/segmentation.py`:**
  - **Backend choice:** the neural backend is used automatically when `sidecar/neural_model/` exists. `MIDGET_MANDARIN_SEGMENTER=pkuseg` forces the old splitter, and pkuseg is the fallback if the model is missing, fails, or its output doesn't rebuild the input.
  - **Context:** the model sees the whole text, Latin words and numbers included. Its words are then cut at Latin runs so those stay single uncoloured tokens, as before.
  - **Fragment re-joining (entries 10–11):** not applied to the model's output, because it would override its contextual choices.
  - **LTP's "i" (set phrase) tag:** never chosen. LTP's training data gives it to fixed terms too (恶性肿瘤/i), and it isn't a part of speech, so each word takes its most likely real tag instead. Idiom underlining still comes from the idiom list.
- **`sidecar/pdf_extract.py`:**
  - The word boxes for Original Pages now split each whole text block at once, as Reflow does, instead of each PDF line separately.
  - Words keep their sentence context across line breaks, and the two views agree.
  - A word that wraps onto the next line still gets one box per line.
- **`sidecar/tests/hard_cases.py`** (new):
  - 106 cases in 10 groups: overlapping ambiguity, context-dependent part of speech, medical/technical terms, names and new words, idioms, mixed scripts (full-width forms, emoji, characters outside the Basic Multilingual Plane), traditional characters, classical/formal Chinese, reduplication, and a paragraph longer than the model window.
  - Checks are lenient about word size and strict about wrong boundaries.
  - **Two cases amended after the first run** (both are word-size questions, and the change applies to both splitters equally):
    - 学而时习之 as a single token is accepted (it's a quotation in the idiom list).
    - 阿尔伯特·爱因斯坦 as one word is accepted (the PKU standard for transliterated full names).
- **`sidecar/tests/run_hard_cases.py`** (new): scores one or both backends; `-v` lists every failure.
- **`sidecar/tests/ud_benchmark.py`** (new): scores a backend on a Universal Dependencies .conllu file.
- **`scripts/export_neural_model.py`** (new):
  - Exports an LTP checkpoint's encoder and its word-splitting and part-of-speech heads to ONNX, optionally compressed to int8.
  - Needs a throwaway PyTorch environment, described in the script.
  - The installed model is `LTP/base --int8`.
- **`scripts/build-sidecar.sh`:**
  - Bundles `sidecar/neural_model/` only if it exists, with a licence reminder.
  - Adds hidden imports for the neural modules.
  - Drops onnxruntime's unused 35 MB C library.
- **`sidecar/requirements.txt`:** adds `onnxruntime==1.32.0` and `tokenizers==0.23.3`. tokenizers 1.0.0 is an unreleased rework with a different API.
- **`.gitignore`:** ignores `sidecar/neural_model`.

### Effect
- **Restart needed:** restart `npm run tauri dev` so the sidecar loads the model.
- **Original Pages:** uses it straight away.
- **Reflow:** documents imported earlier keep their old split until re-imported.

## 14. Word splitter setting: pkuseg, LTP base, LTP small or your AI model — 2026-12-17 (commit 4e30991)

**Goal:** let the user choose how text is split into words, with a short explanation of what the splitter does for them.

### What the user sees
- **Settings → Word splitter**, a new section between Reading and AI:
  - **Explanation:** a short paragraph saying that Chinese has no spaces, so the splitter decides where words start and end, which drives the colours and what a click looks up (从小 vs 小学 in 他从小学钢琴).
  - **Four options**, each with a description and its trade-offs (online or offline, size, speed): **LTP base** (most accurate offline), **LTP small**, **pkuseg** and **Your AI model** (labelled with the provider and model).
  - **LTP options** are disabled and marked "Not installed" when their model files are missing, and carry a note on LTP's research licence.
  - **The AI option** is disabled until AI features are on and a key is saved (it says which step is missing), and warns that document text is sent to the provider. The section updates as soon as AI settings change.
- **Switching splitters:**
  - A document is re-split with the new choice the next time it's opened. No re-import is needed.
  - An open document updates straight away: the text re-renders in Reflow, and the clickable words reload in Original Pages, keeping the page image and scroll position.
- **AI splitting:**
  - A document is split with the best local splitter first, then refined by the AI model in the background.
  - The reader header shows "AI splitting n/N"; colours and clickable words update when it finishes.
  - If the provider fails (no network, bad key), an "AI splitting stopped" pill gives the error on hover. Paragraphs already done are kept.

### Changes
- **`src-tauri/src/splitter.rs`** (new):
  - **Commands:** `get_splitter_options` (choice, installed local splitters, AI readiness) and `set_splitter` (emits `splitter-changed`).
  - **AI split cache** (`ai_splits`, keyed by paragraph text and `provider:model`, so each paragraph is sent once per model):
    - `apply_cached` puts cached splits into a document and lists the paragraphs still missing.
    - `page_overrides` gives the same splits to the page view.
  - **Background job** (`spawn_ai_split`):
    - Paragraphs are cut into sentence-sized pieces (≤300 characters) and sent in batches of up to 1,200 characters, 3 requests at a time.
    - A piece whose words don't rebuild it is retried once on its own.
    - Each finished paragraph is checked by the sidecar and cached.
    - Emits `ai-split-progress` and `ai-split-finished`. One job per document at a time.
  - Tests: choice storage and resolution, cache application, piece cutting.
- **`src-tauri/src/ai.rs`:**
  - `Provider::chat` takes `max_tokens`: chat stays at 1024; splitting scales with the text.
  - OpenAI requests now send `max_completion_tokens`.
  - **New AI helpers:** `AiConfig`, `ai_config`, `ai_status`, `current_model_key`, and `split_pieces`. `split_pieces` uses a fixed prompt asking for PKU-style tags as JSON and checks each piece's words against its text.
  - Test for reply parsing, including code fences, a dropped character, and a non-JSON reply.
- **`src-tauri/src/library.rs`:**
  - **Import:** uses the chosen local splitter and records which splitter ran (`library.segmenter`).
  - **`get_document`:**
    - Re-splits when the stored splitter differs from the one now chosen.
    - With the AI option, applies cached AI splits, starts the job for the rest, and returns `ai_split_pending`.
  - **`get_page_image`:** passes the splitter and, with the AI option, that page's cached splits.
- **`src-tauri/src/sidecar.rs`:**
  - `extract_content` and `render_page` take a splitter (and `render_page` takes overrides).
  - New `segmenters()` and `finalize()`.
- **Database:**
  - `library.segmenter` column, added by migration for existing databases.
  - New `ai_splits` table.
- **`sidecar/segmentation.py`:**
  - Splitters are named and chosen per request (`tag_tokens(text, backend)`). LTP models load from `neural_models/<name>`.
  - **Fallbacks:** an unknown or missing splitter becomes the best installed one, and a failing neural model falls through to the other model, then pkuseg.
  - New `available_backends`, `resolve_backend`, and `finalize`. `finalize` checks AI words against the text, re-inserts whitespace, keeps Latin runs whole, maps tags to colours and marks idioms.
- **`sidecar/main.py`:**
  - `/extract` and `/page` accept `segmenter`; `/page` also accepts `overrides`.
  - New `GET /segmenters` and `POST /finalize` (422 when the words don't rebuild the text).
- **`sidecar/pdf_extract.py`:**
  - Reports which splitter ran.
  - The word boxes use a block's override tokens when given (ignored if they don't rebuild the block).
- **Models:** moved to `sidecar/neural_models/ltp-base/` and `sidecar/neural_models/ltp-small/` (both int8). `.gitignore`, `scripts/build-sidecar.sh` and `scripts/export_neural_model.py` updated for the new layout.
- **`sidecar/tests/run_hard_cases.py`, `ud_benchmark.py`:** take splitter names (`pkuseg`, `ltp-base`, `ltp-small`) and default to every one installed. Current scores: pkuseg 85, LTP small 98, LTP base 98 of 106.
- **Front end:**
  - `src/SplitterSettings.tsx` (new) and `src/Settings.tsx` (new section).
  - `src/AiSettings.tsx` announces changes (`ai-settings-changed`).
  - **`src/Reader.tsx`:**
    - New `splitVersion` re-fetches the document and page words after a splitter change or a finished AI split.
    - AI progress and error pills in the header.

### Checks
- **Rust tests:** 30 pass.
- **Front end:** the type check and production build pass.
- **Sidecar, live:**
  - Each splitter can be picked by name, and an unknown one falls back to LTP base.
  - Overrides replace a block's word boxes.
  - `/finalize` rejects a split with missing characters.
- **Not yet run against a real AI provider**, since that spends the user's credits. Reply parsing and checking are covered by tests.

## 15. Highlight intensity slider — 2026-12-17 (committed in "Add highlight intensity slider with previews")

**Goal:** let the user make the part-of-speech colours fainter or stronger, without the highlights or the words under them ever becoming unreadable or invisible.

### What the user sees
- **Where:** a Faint ↔ Strong slider in **Settings → Appearance** ("Highlight intensity") and at the top of the reader's colour key. It only appears while highlighting is on.
- **Behaviour:** double-click resets it. The midpoint is the previous look, so nothing changes until it's moved.

### How the limits were set
- **The scale:** the slider maps 0 / 50 / 100 to these fixed opacities per view and mode:

  | | Light | Dark |
  |---|---|---|
  | Reflow tints | 0.075 / 0.10 / 0.30 | 0.06 / 0.14 / 0.34 |
  | Page overlays | 0.08 / 0.20 / 0.55 | 0.12 / 0.24 / 0.55 |
  | Idiom underline | 0.40 / 0.75 / 1 | 0.45 / 0.80 / 1 |

- **Faint end:** measured, not guessed. It's the lowest opacity at which every colour of every theme still differs visibly from the page (CIE76 ΔE ≥ 3; worst case 3.1, Graphite's preposition colour in dark mode). Grey particles needed the most.
- **Strong end in Reflow:** body text keeps at least 5.9:1 contrast on its tint in every theme and mode (WCAG AA asks 4.5:1; worst case Sepia dark, prepositions).
- **Strong end on Original Pages:** the coloured boxes sit on top of the page image, so a strong colour would cover the printed words. They are now blended with the page instead:
  - **Normal pages (`multiply`):** white paper takes the tint and black text stays black.
  - **Inverted dark pages (`screen`):** light text stays light.

  So the printed words keep their own colour at any setting. At the default opacity the paper looks the same as before, and text under a highlight is now slightly crisper.

### Changes
- **`src/theme.ts`:**
  - New `hlIntensity` appearance setting (0–100, default 50), kept with the other appearance settings and shared across windows.
  - New `HL_ALPHA_RANGE` holds the limits above.
  - `applyAppearance` sets `--hl-alpha`, `--hl-overlay-alpha` and `--hl-underline-alpha` from the setting.
- **`src/index.css`:**
  - Page overlays (`.ov-hover`) blend with `multiply`, or `screen` on inverted dark pages.
  - The fixed opacities remain only as defaults before theme.ts runs.
- **`src/HighlightIntensity.tsx`** (new): the slider.
- **`src/Settings.tsx`:** new "Highlight intensity" row; the Reading preview shows the change live.
- **`src/Reader.tsx`:** the slider in the colour key.

### Checks
- **Contrast and visibility:** a script computes the limits against every theme's real colours (described above). It lives in the scratchpad and isn't committed.
- **Build:** the type check and production build pass.
- **Not yet seen on screen.**

## 16. Preview text for the highlight intensity — 2026-12-17 (committed in "Add highlight intensity slider with previews")

**Goal:** show how the highlights will look at the chosen intensity before opening a PDF.

### Changes
- **`src/Settings.tsx`**: new `HighlightPreview` under the "Highlight intensity" slider in Settings → Appearance. It shows the example sentence (every part of speech plus an idiom) in two panels, both updating live as the slider moves:
  - **Reflow:** the sentence on the app background, tinted the way the Reflow view tints text.
  - **Original page:** a stand-in PDF page, drawn the same way the Original view draws a real page:
    - white paper and black serif type (Songti / Noto Serif SC);
    - the dark-mode page treatment (`.pdf-page`: dimmed or inverted);
    - transparent overlay boxes (`ov-*`) on top, blended with the paper as on a real page (multiply, or screen on inverted pages).
- The `isolate` on the page panel keeps the blend to its own paper, as each page image does in the reader.

### Checks
- The type check and production build pass. Not yet seen on screen.

## 17. Stop tracking Python cache files — 2026-12-17 (committed in "Add highlight intensity slider with previews")

**Goal:** keep compiled Python files out of git.

- Commit 4e30991 picked up `sidecar/tests/__pycache__/*.pyc`. These are removed from git (the files stay on disk).
- `.gitignore` now ignores every `__pycache__/` folder, not only `sidecar/__pycache__`.

## 18. A real README — 2026-12-17 (commit ba714b4)

**Goal:** replace the unchanged Tauri starter-template README ("Tauri + React + Typescript … Recommended IDE Setup") with one that describes this project.

### Changes
- **`README.md`** rewritten:
  - **About the app:** what it does, a feature list, and how it works (shell, interface, Python sidecar, dictionaries; where user data is stored).
  - **Building:**
    - requirements;
    - first-time setup in the order that works (`tauri dev` needs the dictionaries and the frozen sidecar to exist, and the Python environment must be made with 3.12, since macOS's `python3` is 3.9);
    - development and release builds;
    - how to export the optional LTP models.
  - **Testing:** how to run the tests, with current word-splitting results.
  - **Project layout.**
  - **Licences**, with two flags:
    - PyMuPDF is AGPL-3.0, so a distributed build must make its source available (or use a commercial licence);
    - LTP's models are for research use only.
- The project has no licence file of its own; the README says so rather than inventing one.

## 19. Desktop and web architecture plan — 2026-12-17 (commit 876daac)

**Goal:** record the plan for shipping the app as both a desktop app and a web app without the two drifting apart.

### Changes
- **`docs/desktop-and-web.md`** (new): the plan. It covers:
  - how the code stands today;
  - the architecture: one bridge file for the interface, one engine crate, one command list generating both shells, the same sidecar, bundled fonts;
  - how parity is enforced;
  - the order of work;
  - decisions still open: who the web version is for, LTP licensing, PyMuPDF licensing.
- No code changed.

## 20. Desktop and web, phase 1: the platform boundary — 2026-12-23 (committed in "Route all Tauri access through src/platform")

**Goal:** phase 1 of `docs/desktop-and-web.md`. Every screen reaches Tauri through one folder, so a web version can later supply the same interface without touching any screen. Desktop behaviour is unchanged.

### Changes
- **`src/platform/`** (new):
  - `types.ts`: the `Platform` interface, described by what the app needs, not by what Tauri offers:
    - `call` runs an engine command;
    - `on` and `broadcast` handle app-wide events;
    - `confirm` and `onFileDrop`;
    - `windowExists`, `focusWindow` and `openWindow` for the detached dictionary and chat windows;
    - `setWindowTheme` and `appVersion`.
  - `types.ts` also lists every engine command as a `Command` type, so a mistyped command name fails the type check.
  - `tauri.ts`: the desktop implementation. `on` and `onFileDrop` return a plain unsubscribe function instead of Tauri's promise of one, which removes the `unlisten.then((f) => f())` boilerplate from every screen.
  - `index.ts`: exports `platform`. A web version will be chosen here later.
- **14 interface files** now import `platform` instead of `@tauri-apps/*`:
  - App, AiSettings, ChatPanel, DictionaryWindow, Library, Reader, ReadingSettings, Settings, SplitterSettings, Vocab, WordLookup, WordPopup and theme.
  - Event handlers now receive the payload directly instead of Tauri's event wrapper.
- **`scripts/check-platform-imports.mjs`** (new), run as `npm run check:platform` and at the start of `npm run build`. It fails the build:
  - if any file outside `src/platform/` imports `@tauri-apps/*` or uses Tauri's `__TAURI…__` globals;
  - if the `Command` list differs from the commands registered in `src-tauri/src/lib.rs`.
  - Both failures were tried deliberately and caught.
- **`src-tauri/src/lib.rs`:** removed `greet`, the unused "Hello from Rust" example left over from the Tauri template. The new check found it. `sidecar_health` was also unused but is kept, and is now listed in `Command`, since a web server will need the same health check.
- **README:** a "The platform boundary" section, the new folder in the project layout, and the check in the tests block.
- **`docs/desktop-and-web.md`:** status now says phase 1 is done.

### Verification
- The platform check, the TypeScript check, `npm run build` and `cargo check` all pass.
- Not yet clicked through in the running app.

## 21. Desktop and web, phase 2: the engine crate — 2026-12-23 (committed in "Move the core into an engine crate and generate commands from one list")

**Goal:** phase 2 of `docs/desktop-and-web.md`. Everything the app does moves into a Rust library with no Tauri dependency, so a web server can later wrap the same engine. The desktop app behaves as before.

### Layout
- **`Cargo.toml`** (new, repository root): a Cargo workspace with two members.
  - The build output and `Cargo.lock` now live at the root. The release app is now at `target/release/bundle/macos/`.
  - The lockfile was moved, not regenerated, so every dependency version is unchanged.
- **`engine/`** (new crate, `midget-mandarin-engine`, used as `engine`):
  - The 12 modules moved here with `git mv`, so their history follows them: ai, anki, cedict, db, glossary, library, lookup, settings, sidecar, specialist, splitter, vocab.
  - `migrations/schema.sql` moved with them.
  - Its dependencies are the old ones minus Tauri, the dialog plugin and keyring.
- **`src-tauri/`** is now only the desktop shell:
  - `lib.rs`: setup and the command list;
  - `commands.rs`: the 27 commands, each a thin wrapper with the same name and arguments as before, so the interface is untouched;
  - `keychain.rs`, `resources.rs` and `sidecar_process.rs`.

### How the engine meets the platform
- **`Engine`** (`engine/src/lib.rs`) owns the app database and both dictionaries. Each command is a public method, written next to its logic in an `impl Engine` block in its module.
- **Two traits the shell supplies:**
  - `Events`, for app-wide events. The desktop sends a Tauri event to every window.
  - `Secrets`, for API keys. The desktop uses the macOS keychain, under the same service and account names as before, so keys you've already saved still work.
- **`EngineConfig`** says where data and dictionaries live. Debug builds still read the dictionaries from the repository, and release builds from the app bundle. That choice is now made in the shell's `resources.rs`.
- **Moved out of the engine into the shell:**
  - The PDF picker and the Anki save dialog. The engine takes a path. It gained `check_vocab_exportable`, so an empty vocab list still shows its message without opening a save dialog.
  - Starting and stopping the sidecar process. The engine keeps only the HTTP client.
- **The AI splitter's background job** now holds the engine and uses `tokio::spawn`, instead of a Tauri app handle and Tauri's runtime.

### Checks
- `scripts/check-platform-imports.mjs` now also fails if `engine/Cargo.toml` lists Tauri or keyring, or if engine code uses `tauri::` or `keyring::`. A deliberate violation was caught.
- New test `engine_runs_with_injected_platform`: it opens a real engine with in-memory secrets and recorded events. It then checks vocab, keys, the splitter-changed event and the message for a missing dictionary.

### Docs
- **README:** the "How it works" table, the release path, `cargo test --workspace` from the root, the project layout, and how to add a command in the new layout.
- **`.vscode/launch.json`:** points at the new debug binary path.
- Two comments now point at `engine/src/lookup.rs`.
- **`docs/desktop-and-web.md`:** status now says phases 1 and 2 are done.

### Verification
- `cargo test --workspace`: 31 passed. That is the 30 existing tests, now in the engine, plus the new one, with the sidecar running.
- `cargo check` passes with no warnings in debug and release mode. The platform check and the TypeScript check pass.
- `tauri build --bundles app` produced the app at the new path, with the sidecar, dictionaries and idiom list bundled, at the same size of about 406 MB.
- The running development app rebuilt itself from the new layout and started its sidecar, which answered its health check.
- Not yet clicked through.
- The old `src-tauri/target` folder, about 11 GB of build output, is no longer used. It is git-ignored and was left in place.

## 22. Never freeze the app on the keychain — 2026-12-23 (committed in "Move the core into an engine crate and generate commands from one list")

**Goal:** after entry 21, macOS asked "Midget Mandarin wants to use your confidential information stored in com.midgetmandarin.app in your keychain", and the app froze until the user answered, so Settings couldn't be reached. macOS ties a keychain item to the exact program that saved it. The development build moved and was rebuilt, so macOS asked again, and it will ask again after every Rust rebuild in development. The prompt itself is expected. The freeze was a bug that existed before entry 21. The fix makes sure the app never waits on the keychain.

### Causes
- `has_api_key`, `save_api_key` and `delete_api_key` were plain (non-async) Tauri commands. Tauri runs those on the main thread, so while the keychain waited for an answer, every window was stuck.
- The splitter settings (`ai_status`) and AI splitting on document open (`ai_config`) read the keychain while holding the database lock. Every other request queued behind the prompt.

### Changes
- **The engine reads secrets on a background thread, never under a lock, and remembers the answer for the session** (`Engine::secret`, `set_secret`, `delete_secret` in `engine/src/lib.rs`):
  - Reads run in `tokio::task::spawn_blocking`.
  - The cache sits behind an async lock, so a second request for the same key waits for the first prompt instead of opening another, without tying up a thread.
  - Saving or deleting a key updates the cache.
  - A failed read, such as a refused prompt, isn't remembered, so the next request asks again.
- **`ai_status` and `ai_config`** are now engine methods. They read settings under the database lock, release it, and only then read the key. `get_document` and `get_splitter_options` were reordered to match.
- **The API key methods are async.**
- **All 27 Tauri commands are now `async`**, so none runs on the main thread. A command waiting on anything now waits off the main thread, and the windows stay responsive.
- **The `Secrets` trait's documentation** says calls may block and how the engine handles that.

### Tests
- New `keychain_prompt_blocks_nothing_else` uses a fake keychain that hangs like an unanswered prompt. While the prompt is open, vocab and settings still answer at once. Two simultaneous key requests cause exactly one keychain read.
- `engine_runs_with_injected_platform` updated for the async key methods.
- `cargo test --workspace`: 32 passed. The first run lost the two sidecar tests to the development app restarting its sidecar mid-test. The rerun after it came back passed.
- `cargo check` in debug and release mode: no warnings. The platform check passes.

### Not changed
- Development builds still use the keychain, so the prompt still appears after a Rust rebuild. Click "Always Allow". Now it no longer blocks the app. A development-only file store would avoid the prompt but keep the key unencrypted on disk. It was offered and not chosen.

## 23. Desktop and web, phase 3: one command list generates everything — 2026-12-23 (committed in "Move the core into an engine crate and generate commands from one list")

**Goal:** phase 3 of `docs/desktop-and-web.md`. Commands are listed once. The desktop's handlers, a web server's routing table and the interface's TypeScript types are all generated from that list, so they can't drift apart.

### The list
- **`engine/src/commands.rs`** (new): `for_each_command!` holds every command once, with its arguments and result.
  - **`engine` section:** 25 commands that are one `Engine` method each, marked `sync` or `async`.
  - **`shell` section:** `import_pdf` and `export_vocab_to_anki`, which need the platform's file dialogs. Each shell writes these itself, and a shell that leaves one out doesn't compile.
- **Built from the list:**
  - **`Engine::dispatch(command, args)`**: the routing table a web server will use. It takes JSON with camelCase argument names, as the interface sends them, and returns JSON. It accepts no-argument calls sent as `null`, and left-out optional arguments. It rejects unknown commands, bad arguments, and shell commands.
  - **`COMMAND_NAMES`**.
- **A command listed but not implemented fails to compile**, naming the missing method. This was tried with a made-up `archive_document`.

### The desktop shell
- **`src-tauri/src/commands.rs`** now generates its 25 engine wrappers from the list. Only the two dialog commands are written by hand.
- **`lib.rs`** registers `commands::handler()`, which is also generated, in place of the hand-kept list of 27.
- **The handler and the dialog commands are generic over Tauri's runtime**, so tests can use Tauri's mock runtime.

### TypeScript
- **ts-rs 12** (new engine dependency) derives `TS` on the engine's result structs.
- **Configured so 64-bit integers become `number`**, matching the JSON that arrives in JavaScript.
- **Where the interface knew more than Rust, the Rust fields now say it:** the dictionary `source` names, `character_set`, the splitter `choice`, `font_family`, the AI `provider` and the chat `role`.
- **Two values the engine passes through unread are `unknown`:** `DocumentText.content_blocks` and the page image.
- **`engine/src/typescript.rs`** and the `export-ts` binary (`npm run gen:types`) write `src/platform/generated.ts`. It contains the structs, one field per line with their doc comments, plus `CommandArgs`, `CommandResults` and `Command`.
  - The file is only rewritten when it changes.
  - `npm run build` regenerates it first.
  - The test `generated_typescript_is_current` fails if the checked-in copy is stale.

### Interface
- **`platform.call` is typed by command:** `call<C extends Command>(command, ...args)` returns `Promise<CommandResults[C]>`. Arguments are required when the command has a required one, and optional otherwise.
- **All hand-written result annotations are gone from the call sites**, and so are the 11 hand-written copies of engine types, replaced by imports from `./platform`. That covers AiSettings, ChatMessage, LibraryEntry, ReadingSettings, SplitterOptions, VocabEntry, Sense, Piece, LookupResult and DocumentText.
- **The Reader keeps its own, more detailed types for the pass-through data** (`ReaderDocument` and `PageImage`). It now casts to them explicitly, with a comment saying where the shapes come from.
- **Every generated type matched its hand-written copy.** No call site needed changing beyond dropping its annotation.
- **A scratch file checked that the types catch mistakes.** They reject a snake_case argument (`page_number`), a missing required argument, a misspelled command and a wrong result type. They accept a no-argument call and left-out optional arguments.

### Checks and docs
- **`scripts/check-platform-imports.mjs`** no longer compares a command list against `lib.rs`. That agreement is now guaranteed by generation. The Tauri-import and shell-free-engine checks remain.
- **`package.json`:** new `gen:types` script, run at the start of `build`.
- **README:** the "add a command" steps are rewritten.
- **`docs/desktop-and-web.md`:** status now says phases 1 to 3 are done.

### Tests
- **`dispatch_routes_json_requests` and `command_names_are_unique`.** The camelCase test relies on the vocab table's foreign key: `sourceDocId: 999` must be refused, because document 999 doesn't exist. That proves the argument arrived. The snake_case spelling is ignored.
- **`generated_commands_answer_the_interface`** (src-tauri) drives the generated Tauri commands through Tauri's IPC with its mock runtime. It covers vocab add, list and remove, the same camelCase foreign-key check, a settings object round trip, and engine errors coming back as errors.
- **`camel_case_matches_tauri` and `generated_typescript_is_current`.**
- **Results:**
  - `cargo test --workspace`: 37 passed, 36 in the engine and 1 in the desktop shell.
  - `cargo check` in release mode: no warnings.
  - `npm run build`, including generation and the type check, passes.
- **Not yet clicked through.** The running development app rebuilt itself with these changes and started its sidecar.
