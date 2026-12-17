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

# pkuseg models (segmenter + POS tagger) are downloaded on first use by
# default; fetch them now so they ship inside the app and it works offline.
MODELS="$SIDECAR/pkuseg_models"
if [ ! -d "$MODELS/spacy_ontonotes" ] || [ ! -d "$MODELS/postag" ]; then
  echo "Downloading pkuseg models…"
  PKUSEG_HOME="$MODELS" "$PY" -c "
import spacy_pkuseg
from spacy_pkuseg.config import config
for name in ('spacy_ontonotes', 'postag'):
    spacy_pkuseg.download_model(config.model_urls[name], config.pkuseg_home, config.model_hash[name])
"
fi
rm -f "$MODELS"/*.zip

# The neural splitters (ONNX exports of LTP) are bundled only if they have
# been exported into sidecar/neural_models/<name> by
# scripts/export_neural_model.py; without them the app uses pkuseg. LTP's licence is free for research by
# universities and individuals only — other use needs a licence from
# HIT-SCIR — so it is never downloaded here automatically.
NEURAL="$SIDECAR/neural_models"
NEURAL_ARGS=()
if ls "$NEURAL"/*/model.onnx >/dev/null 2>&1; then
  echo "Bundling neural splitters: $(cd "$NEURAL" && ls -d */ | tr -d / | tr '\n' ' ')(LTP: check its licence before distributing this build)"
  NEURAL_ARGS=(--add-data "$NEURAL:neural_models")
fi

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
  --collect-all spacy_pkuseg \
  --collect-all srsly \
  --hidden-import numpy \
  --add-data "$MODELS:pkuseg_models" \
  --collect-all genanki \
  --collect-submodules uvicorn \
  --hidden-import pymupdf \
  --hidden-import neural_segmenter \
  --hidden-import onnxruntime \
  --hidden-import tokenizers \
  ${NEURAL_ARGS[@]+"${NEURAL_ARGS[@]}"} \
  main.py

# onnxruntime's Python binding is self-contained; the separate C-API
# library (~35 MB) it ships alongside is never loaded.
rm -f "$SIDECAR"/dist/midget-mandarin-sidecar/_internal/onnxruntime/capi/libonnxruntime.*.dylib

echo "Sidecar built at $SIDECAR/dist/midget-mandarin-sidecar"
