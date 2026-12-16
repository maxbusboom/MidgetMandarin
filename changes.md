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

## 7. Added dates to this log — 2026-12-15

- **`changes.md`**: every entry heading now carries its date, taken from the commit's git date.

## 8. Interface redesign: themes, dark mode, new fonts, sidebar, Settings screen — 2026-12-16 (uncommitted)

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
