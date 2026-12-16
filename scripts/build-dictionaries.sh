#!/usr/bin/env bash
# Builds both dictionary files the app bundles:
#   data/cedict/cedict.sqlite          core dictionary (CC-CEDICT)
#   data/specialist/specialist.sqlite  specialist layer (Wiktionary, a narrow
#                                      Wikidata science list, Unihan)
#   data/specialist/idioms.txt         idioms the reader underlines
# Downloads go to data/specialist/sources/ and are reused on later runs;
# delete a file there to refresh it.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PY="$ROOT/sidecar/.venv/bin/python"
SRC="$ROOT/data/specialist/sources"
mkdir -p "$SRC"

"$PY" -m pip install -q pypinyin   # pinyin for Wikidata terms (build-time only)

if [ ! -f "$ROOT/data/cedict/cedict.sqlite" ]; then
  "$PY" -I "$ROOT/data/cedict/build_db.py"
fi

[ -f "$SRC/Unihan.zip" ] || curl -fL -o "$SRC/Unihan.zip" https://www.unicode.org/Public/UCD/latest/ucd/Unihan.zip
[ -f "$SRC/kaikki-chinese.jsonl.gz" ] || curl -fL -o "$SRC/kaikki-chinese.jsonl.gz" \
  https://kaikki.org/dictionary/Chinese/kaikki.org-dictionary-Chinese.jsonl.gz
[ -f "$SRC/wikidata.tsv" ] || "$PY" -I "$ROOT/data/specialist/fetch_wikidata.py"

"$PY" -I "$ROOT/data/specialist/build_specialist.py"
