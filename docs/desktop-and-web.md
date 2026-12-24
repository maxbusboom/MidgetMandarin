# Desktop and web: one app, two shells

**Status:** phases 1 to 3 done (2026-12-23). Phases 4 to 6 are not started.
**Date:** 2026-12-17

The goal is a desktop app and a web app that never drift apart in features, looks or quality. The plan is one interface and one engine, wrapped by two thin shells. Parity should come from how the code is laid out, not from remembering to change both versions.

## Where the code stands today

- **The interface is already almost shared.** React talks to the Rust core through 26 commands and 3 events. Only six Tauri-only calls stand in the way:
  - the file dialog;
  - the confirm dialog;
  - file drag-and-drop;
  - the second dictionary window;
  - the window theme;
  - the app version.
- **The engine is tied to Tauri.** All the Rust logic lives inside the Tauri app in `src-tauri/src`. It uses the Tauri handle to send events and find its data folder, and it keeps API keys in the macOS keychain.
- **The Python sidecar already works for the web.** It is a plain HTTP service, so a web server can run the same code unchanged.

## The architecture

1. **One interface, one bridge file.**
   - Every Tauri import moves into a single platform folder in `src/`.
   - That folder defines a small backend interface:
     - call a command and listen for an event;
     - pick files and confirm an action;
     - open the dictionary window;
     - read the app version.
   - The desktop implementation uses Tauri. The web implementation uses HTTP for commands and a server event stream for progress.
   - A lint rule blocks Tauri imports anywhere else, so no screen can quietly become desktop-only.
2. **One engine crate.**
   - The library, dictionary, AI, splitter and vocab code moves into a Rust library with no Tauri dependency.
   - Its contacts with the platform become small interfaces, and each shell supplies its own version:
     - sending events;
     - where data is stored;
     - where secrets are kept.
3. **One command list, two shells.**
   - A single list of commands generates both the Tauri handlers and the web server's routes.
   - The same list generates the TypeScript types the interface uses.
   - A command added for one version therefore exists in the other, or the build fails.
4. **Same sidecar everywhere.** The desktop app bundles it as it does now. The web server runs it next to the engine in the same container.
5. **Fonts are bundled, not borrowed.** The highlight preview and page overlays use Songti, which only Macs have. Bundling one Chinese web font for both versions keeps them identical on Windows and in browsers.

### Real differences

Where a difference can't be avoided, the interface asks a capability flag. For example, desktop opens a file by its path while the web uploads it.

**Rule:** a capability flag may change *how* something happens, never *what* the user can do.

### Rejected: a browser-only build

A version that runs everything in the browser through WebAssembly was considered and rejected. pkuseg and PyMuPDF don't port cleanly, so the web version would split text differently from the desktop app. That is exactly the drift this plan exists to prevent.

## Keeping the versions in step

- **Engine tests.** The Rust tests run against the engine itself, so both versions share them.
- **Browser tests.** Automated browser tests click through the web build. Tauri can't be driven this way on macOS, so the desktop shell is kept thin enough that the generated command list is its guarantee.
- **Both builds on every commit.** Continuous integration builds both versions each time.
- **Change log.** Each `changes.md` entry says which versions it affects, normally both.

## Order of work

Each step leaves the desktop app working.

1. Add the bridge file and the lint rule. Desktop behaviour is unchanged.
2. Move the Rust logic into the engine crate. The 30 existing Rust tests move with it.
3. Generate the handlers, routes and types from the command list.
4. Add the web server, a container with the sidecar, and a web dev command.
5. Add what only the web needs: accounts, uploads, per-user storage, and API keys encrypted on the server.
6. Turn on the parity checks.

## Decisions needed before step 5

- **Who the web version is for.** A version with many user accounts needs sign-in and per-user data. A version people host for themselves can skip both.
- **LTP licensing.** A hosted service is not research use, so the web version needs HIT-SCIR's permission to run LTP. Without it, both versions should offer the same splitters, so desktop would drop LTP too.
- **PyMuPDF licensing.** PyMuPDF is AGPL-3.0, which covers network use. Running it on a server means offering the source to web users. That is easy if the repository is public under a compatible licence. The project still has no licence of its own.
