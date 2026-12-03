#!/usr/bin/env bash
# Freezes the Python NLP sidecar into a self-contained folder with PyInstaller,
# so the packaged app doesn't need Python installed on the user's machine.
#
# Output: sidecar/dist/midget-mandarin-sidecar/ (bundled into the .app as a
# resource by tauri.conf.json → bundle.resources).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SIDECAR="$ROOT/sidecar"
PY="$SIDECAR/.venv/bin/python"

if [ ! -x "$PY" ]; then
  echo "Creating sidecar venv…"
  python3 -m venv "$SIDECAR/.venv"
fi

"$PY" -m pip install -q -r "$SIDECAR/requirements.txt" pyinstaller

cd "$SIDECAR"
"$PY" -m PyInstaller \
  --noconfirm \
  --clean \
  --onedir \
  --name midget-mandarin-sidecar \
  --distpath "$SIDECAR/dist" \
  --workpath "$SIDECAR/build" \
  --specpath "$SIDECAR/build" \
  --collect-data jieba \
  --collect-all genanki \
  --collect-submodules uvicorn \
  --hidden-import pymupdf \
  main.py

echo "Sidecar built at $SIDECAR/dist/midget-mandarin-sidecar"
