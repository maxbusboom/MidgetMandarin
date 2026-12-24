# Midget Mandarin

A desktop reader for Chinese PDFs, built for learners reading real material such as research papers, articles and books.

Open a PDF and Midget Mandarin splits its text into words and colours each word by part of speech. Click any word for its dictionary entry, and save the ones you're learning to a vocabulary list you can export to Anki. There are no accounts and nothing leaves your computer. AI features are optional and use your own API key.

## Features

- **Two ways to read**
  - **Original:** the PDF's own pages, with every word clickable.
  - **Reflow:** the text re-set in one clean font, at the size, spacing and width you choose.
- **Part-of-speech colours**
  - Nouns, verbs, adjectives, adverbs, pronouns, numbers and measure words, prepositions, conjunctions and particles each get a faint, theme-matched tint.
  - Idioms (成语) are underlined.
  - Colours can be switched on and off, all at once or one category at a time, from the in-reader colour key. Their intensity is adjustable.
- **Context-aware word splitting.** Chinese has no spaces, so the app must decide where words begin and end. You choose the splitter in Settings:
  - **LTP base / LTP small:** neural models that read each sentence as a whole. They run offline (see [Word splitter models](#word-splitter-models)).
  - **pkuseg:** a fast statistical splitter, always available.
  - **Your AI model:** Anthropic or OpenAI, with your own key. Results are cached, so each paragraph is only sent once.
- **Dictionary lookup**
  - **Sources:** CC-CEDICT, plus a specialist layer built from Wiktionary, Wikidata science terms and Unihan, and any English glosses the document's author gave in brackets, e.g. 线粒体自噬 (mitophagy).
  - **Corrections:** you can correct a translation, and your correction is used from then on.
- **Vocabulary list** with export to an Anki deck (`.apkg`).
- **Library** of imported PDFs with page thumbnails. Import with the button, ⌘O, or drag and drop.
- **Themes:** five colour themes, each with light and dark versions. Optionally dims or inverts PDF pages in dark mode.
- **Optional AI:** chat about the document, example sentences for a word, explanations of hard passages. Off by default; the API key is kept in the macOS Keychain.

## How it works

| Part | Technology | Location |
|---|---|---|
| Engine | Rust: local database, library, dictionary lookup, vocab, AI requests, word-splitter jobs. No UI and no Tauri. | `engine/` |
| Desktop shell | [Tauri 2](https://tauri.app) (Rust): windows, file dialogs, the macOS keychain, starting the sidecar | `src-tauri/` |
| Interface | React 19, TypeScript, Tailwind CSS 4, Vite | `src/` |
| Language processing | Python sidecar on `127.0.0.1:7420` (FastAPI): PDF text and page rendering (PyMuPDF), word splitting (pkuseg, LTP via ONNX Runtime), Anki export (genanki) | `sidecar/` |
| Dictionaries | SQLite files built from open data | `data/` |

The app stores its data in `~/Library/Application Support/com.midgetmandarin.app/`: an SQLite database plus the imported PDFs.

## Building and running

### Requirements

- macOS on Apple Silicon. The packaging scripts target macOS; the code has Windows paths but isn't tested there.
- [Node.js](https://nodejs.org) 20 or newer.
- [Rust](https://rustup.rs) (stable) and the Xcode Command Line Tools (`xcode-select --install`).
- Python 3.12 (`brew install python@3.12`). The sidecar needs 3.10 or newer; macOS's built-in `python3` is 3.9.

### First-time setup

```bash
# 1. Interface dependencies
npm install

# 2. Python sidecar environment
python3.12 -m venv sidecar/.venv
sidecar/.venv/bin/pip install -r sidecar/requirements.txt

# 3. Dictionaries: downloads CC-CEDICT, Wiktionary (via kaikki.org), Unihan and a
#    Wikidata term list, then builds the SQLite files. Takes a few minutes; the
#    downloads are cached in data/specialist/sources/.
npm run build:dictionaries

# 4. Sidecar: downloads the pkuseg models and freezes the sidecar with PyInstaller.
#    The app bundles this folder, so it must exist even in development.
npm run build:sidecar
```

### Run in development

```bash
npm run tauri dev
```

- **Interface changes** reload live.
- **Rust changes** trigger a rebuild and restart.
- **Python changes:** in development the app runs `sidecar/main.py` from `sidecar/.venv` (not the frozen copy), so after editing Python files just restart `npm run tauri dev`.

### Build the Mac app

```bash
npm run dist:mac
```

This rebuilds the dictionaries and the sidecar, then produces `target/release/bundle/macos/Midget Mandarin.app` and a `.dmg` installer next to it in `bundle/dmg/`. The installed app is about 400 MB without the LTP models; most of that is the bundled Python sidecar and the dictionaries.

### Word splitter models

The LTP splitters are not downloaded automatically because of their licence (see [Licences](#licences)). To use them, export them once with a throwaway PyTorch environment. The app itself only needs ONNX Runtime.

```bash
python3.12 -m venv /tmp/ltp-export
/tmp/ltp-export/bin/pip install torch "transformers==4.44.2" "huggingface_hub<0.26" \
    ltp ltp-core ltp-extension onnx onnxruntime requests
/tmp/ltp-export/bin/python scripts/export_neural_model.py LTP/base  sidecar/neural_models/ltp-base  --int8
/tmp/ltp-export/bin/python scripts/export_neural_model.py LTP/small sidecar/neural_models/ltp-small --int8
```

The exported models are about 100 MB and 13 MB.
- **Development:** they're used as soon as the sidecar restarts.
- **Release builds:** `npm run build:sidecar` bundles them if they're present.
- **Without them:** the app uses pkuseg, and the LTP options show "Not installed".

## Tests

```bash
# Rust, from the repository root: unit tests, plus integration tests that talk
# to a running sidecar. Start one first, in another terminal, unless
# `npm run tauri dev` is running:
#   cd sidecar && .venv/bin/python main.py
cargo test --workspace

# Word splitting: 106 hard cases (ambiguous phrases, context-dependent parts of
# speech, technical terms, traditional characters, mixed scripts, …),
# run against every splitter installed
sidecar/.venv/bin/python sidecar/tests/run_hard_cases.py -v

# Word splitting on an independent published treebank (UD Chinese GSDSimp)
curl -LO https://raw.githubusercontent.com/UniversalDependencies/UD_Chinese-GSDSimp/master/zh_gsdsimp-ud-test.conllu
sidecar/.venv/bin/python sidecar/tests/ud_benchmark.py zh_gsdsimp-ud-test.conllu

# Platform boundary: Tauri is only used in src/platform/, and the interface's
# command list matches the Rust core's. `npm run build` runs this first.
npm run check:platform
```

Current word-splitting results:

| Splitter | Hard cases | Treebank: word F1 | Treebank: part of speech |
|---|---|---|---|
| pkuseg | 85 / 106 | 81.5 | 74.3 |
| LTP small | 98 / 106 | 83.4 | 75.6 |
| LTP base | 98 / 106 | 84.1 | 76.0 |

## Project layout

```
src/                 React interface (Reader, Library, Vocab, Settings, theme.ts)
src/platform/        The only code that talks to Tauri (see "The platform boundary")
engine/              Rust engine: library, lookup, vocab, AI, splitter; SQLite schema
src-tauri/           Desktop shell: Tauri setup, commands, keychain, sidecar process
Cargo.toml           Rust workspace (engine + src-tauri)
sidecar/             Python NLP service: main.py (HTTP API), segmentation.py,
                     neural_segmenter.py, pdf_extract.py, anki_export.py, tests/
data/                Dictionary build scripts (outputs are git-ignored)
scripts/             build-dictionaries.sh, build-sidecar.sh, export_neural_model.py
changes.md           Dated log of every change, with the reasoning behind it
PLAN.md              Original project plan and architecture notes
```

## The platform boundary

A web version is planned alongside the desktop app, sharing every screen (see [docs/desktop-and-web.md](docs/desktop-and-web.md)). To keep that possible, interface code never calls Tauri directly. It imports `platform` from `src/platform/` and uses:

- `platform.call` to run an engine command;
- `platform.on` and `platform.broadcast` for app-wide events;
- `platform.confirm`, `platform.onFileDrop`, the window functions, `platform.setWindowTheme` and `platform.appVersion` for everything else.

The Rust side follows the same rule. The engine in `engine/` does the work and never depends on Tauri. Where it needs the platform, the shell supplies it through two traits: `Events` to notify every window, and `Secrets` to store API keys. The desktop shell in `src-tauri/` provides these, plus the file dialogs and the sidecar process. A web server will provide its own.

Every command is listed once, in `engine/src/commands.rs`. Three things are generated from that list, so they can't disagree:

- the desktop's Tauri commands;
- `Engine::dispatch`, the routing table a web server will use;
- `src/platform/generated.ts`: each command's argument and result types, and the engine's structs. A wrong command name, argument or result type in the interface fails the type check.

To add a command:

1. Write it as a public method on `Engine`, in the engine module it belongs to. If the interface needs a new struct, derive `TS` on it and add it to the list in `engine/src/typescript.rs`.
2. Add one line for it to the list in `engine/src/commands.rs`.
3. Run `npm run gen:types`. `npm run build` does this too, and `cargo test` fails if the generated file is out of date.

A command that needs the platform, such as showing a file dialog, goes in the list's `shell` section instead. Each shell then writes it by hand, and a shell that doesn't won't compile. The build also fails if the engine picks up a Tauri or keychain dependency.

## Licences

The project itself doesn't have a licence file yet. Its components carry these terms; check them before distributing a build.

| Component | Licence |
|---|---|
| CC-CEDICT | CC BY-SA 4.0 (attribution shown in the app) |
| Wiktionary data via kaikki.org | CC BY-SA 4.0 |
| Wikidata | CC0 |
| Unihan | Unicode License |
| PyMuPDF | **AGPL-3.0** (or a commercial licence from Artifex). Distributing the app under AGPL terms means making its source available. |
| LTP word-splitting models (HIT-SCIR) | **Free for research by universities and individuals; other use, including by organisations, needs a licence from HIT-SCIR.** Not included in the repository or downloaded automatically. |
| pkuseg, jieba, genanki, FastAPI, Tauri, React | MIT / Apache-2.0 / BSD-style |
| Inter, Source Serif 4, Noto CJK fonts | SIL Open Font License |
