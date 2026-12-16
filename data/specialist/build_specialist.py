#!/usr/bin/env python3
"""Build the specialist dictionary layer that sits behind CC-CEDICT.

CC-CEDICT (data/cedict/cedict.sqlite) stays the first dictionary the app
consults. This builds a second, separate file the app falls back to (and
offers as "more meanings"):

  specialist.sqlite
    entries   Wiktionary words/idioms/characters + a narrow Wikidata science
              term list, with idiom origins and literal meanings
    chars     Unihan readings/definitions: the last-resort character gloss
    phrases   punctuation-free forms of punctuated headwords (玉不琢，不成器 →
              玉不琢不成器) from both CC-CEDICT and Wiktionary, so a phrase is
              found however the text punctuates it
  idioms.txt  idioms/proverbs (4+ characters) the sidecar underlines in the
              reader at import time

Sources (download into data/specialist/sources/ — scripts/build-dictionaries.sh
does this):
  kaikki-chinese.jsonl.gz  https://kaikki.org/dictionary/Chinese/  (Wiktionary, CC BY-SA 4.0)
  wikidata.tsv             fetch_wikidata.py                       (Wikidata, CC0)
  Unihan.zip               https://www.unicode.org/Public/UCD/latest/ucd/Unihan.zip  (Unicode License)

Optional: `pip install pypinyin` to give the Wikidata terms pinyin (they have
none of their own).
"""

from __future__ import annotations

import argparse
import csv
import gzip
import json
import re
import sqlite3
import sys
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent

HAN = r"㐀-䶿一-鿿豈-﫿\U00020000-\U0003134f"
HAN_RE = re.compile(f"[{HAN}]")
# Headwords: Han characters, optionally with middle dots or phrase punctuation.
HEADWORD_RE = re.compile(f"^[{HAN}·・，,；;：:！!？?、]+$")
PUNCT_RE = re.compile(r"[·・，,；;：:！!？?、\s]")

# Mandarin pronunciation rows to skip: regional/dialect readings.
DIALECT_TAGS = {
    "Chengdu", "Sichuanese", "Xi'an", "Nanjing", "Dungan", "Cyrillic", "Wiktionary-specific",
    "Beijing", "Taiwan", "Northeastern", "Jilu", "Jianghuai", "Lanyin", "Southwestern",
    "Central-Plains", "Jiaoliao", "Wuhan", "Guilin", "Yangzhou", "Hefei", "Xining", "Ürümqi",
}

MAX_SENSES = 8


def normalize(s: str) -> str:
    return PUNCT_RE.sub("", s)


# ---------------------------------------------------------------------------
# CC-CEDICT (read from the app's already-built core dictionary)
# ---------------------------------------------------------------------------


def read_cedict(path: Path):
    """Yields (traditional, simplified, definition) rows."""
    db = sqlite3.connect(path)
    try:
        yield from db.execute("SELECT traditional, simplified, definition FROM dictionary")
    finally:
        db.close()


def trad_to_simp_char_map(cedict: Path) -> dict[str, str]:
    """Traditional → simplified for characters with exactly one simplified form."""
    seen: dict[str, set[str]] = {}
    for trad, simp, _ in read_cedict(cedict):
        if len(trad) == 1 and len(simp) == 1:
            seen.setdefault(trad, set()).add(simp)
    return {t: next(iter(s)) for t, s in seen.items() if len(s) == 1}


# ---------------------------------------------------------------------------
# Wiktionary (kaikki.org extract of English Wiktionary)
# ---------------------------------------------------------------------------


def _category_names(entry: dict) -> list[str]:
    cats = list(entry.get("categories", []))
    for s in entry.get("senses", []):
        cats.extend(s.get("categories", []))
    return [c if isinstance(c, str) else c.get("name", "") for c in cats]


def _mandarin_pinyin(entry: dict) -> str:
    readings: list[str] = []
    for s in entry.get("sounds", []):
        tags = set(s.get("tags", []))
        val = s.get("zh_pron") or s.get("zh-pron")
        if not val or "Mandarin" not in tags or "Pinyin" not in tags or tags & DIALECT_TAGS:
            continue
        val = val.split(" (", 1)[0].strip()  # "guān (guan¹)" → "guān"
        if val not in readings:
            readings.append(val)
    if not readings:
        return ""
    # Proverbs list one reading per clause; characters list one per reading.
    sep = ", " if PUNCT_RE.search(entry["word"]) else " / "
    return sep.join(readings) if (len(entry["word"]) == 1 or PUNCT_RE.search(entry["word"])) else readings[0]


def _simplified_form(entry: dict) -> str | None:
    for form in entry.get("forms", []):
        tags = form.get("tags", [])
        if "Simplified-Chinese" in tags and "alternative" not in tags:
            return form.get("form")
    return None


def _kind(entry: dict, cats: list[str]) -> str:
    pos = entry.get("pos")
    if pos == "proverb":
        return "proverb"
    if any("chengyu" in c for c in cats):
        return "idiom"
    if pos == "character":
        return "char"
    if pos == "name":
        return "name"
    if pos == "phrase":
        return "phrase"
    return "word"


def _origin(entry: dict) -> str:
    text = (entry.get("etymology_text") or "").strip()
    if not text:
        return ""
    first = text.split("\n", 1)[0]
    return first if len(first) <= 240 else first[:237] + "…"


def read_wiktionary(path: Path):
    """Yields dicts for real (non-redirect) Chinese entries, plus collects the
    simplified → traditional redirects so entries without an explicit
    simplified form can still be found by their simplified spelling."""
    redirects: dict[str, str] = {}  # traditional → simplified
    entries = []
    opener = gzip.open if path.suffix == ".gz" else open
    with opener(path, "rt", encoding="utf-8") as f:
        for line in f:
            try:
                e = json.loads(line)
            except json.JSONDecodeError:
                continue
            if e.get("lang_code") != "zh":
                continue
            word = e.get("word", "")
            if not HEADWORD_RE.match(word):
                continue
            if e.get("pos") == "soft-redirect":
                # 发 → [發, 髮]: each traditional target's simplified form is 发.
                for target in e.get("redirects") or []:
                    if target != word:
                        redirects.setdefault(target, word)
                continue

            definitions: list[str] = []
            for sense in e.get("senses", []):
                if sense.get("form_of") or sense.get("alt_of") or "no-gloss" in sense.get("tags", []):
                    continue
                glosses = sense.get("raw_glosses") or sense.get("glosses") or []
                if glosses and glosses[-1] not in definitions:
                    definitions.append(glosses[-1])
            if not definitions:
                continue

            cats = _category_names(e)
            kind = _kind(e, cats)
            entries.append(
                {
                    "traditional": word,
                    "simplified": _simplified_form(e),
                    "pinyin": _mandarin_pinyin(e),
                    "definitions": definitions[:MAX_SENSES],
                    "kind": kind,
                    "pos": e.get("pos", ""),
                    "literal": e.get("literal_meaning", "") or "",
                    "origin": _origin(e) if kind in ("idiom", "proverb", "phrase") else "",
                }
            )
    for entry in entries:
        if not entry["simplified"]:
            entry["simplified"] = redirects.get(entry["traditional"], entry["traditional"])
    return entries


# ---------------------------------------------------------------------------
# Wikidata (narrow TSV from fetch_wikidata.py)
# ---------------------------------------------------------------------------


def read_wikidata(path: Path, t2s: dict[str, str]):
    try:
        from pypinyin import Style, pinyin  # type: ignore

        def to_pinyin(text: str) -> str:
            return " ".join(p[0] for p in pinyin(text, style=Style.TONE3, neutral_tone_with_five=True))
    except ImportError:
        print("  (pypinyin not installed: Wikidata terms will have no pinyin)", file=sys.stderr)

        def to_pinyin(text: str) -> str:
            return ""

    with open(path, encoding="utf-8") as f:
        reader = csv.DictReader(f, delimiter="\t", quoting=csv.QUOTE_NONE, escapechar="\\")
        for row in reader:
            zh = row.get("zh", "")
            simp = row.get("zh_hans") or "".join(t2s.get(c, c) for c in zh)
            trad = row.get("zh_hant") or zh or simp
            if not simp or not HEADWORD_RE.match(simp) or not 2 <= len(simp) <= 16:
                continue
            if trad and not HEADWORD_RE.match(trad):
                trad = simp
            en = row.get("en", "").strip()
            if not en:
                continue
            definitions = [en]
            desc = row.get("en_description", "").strip()
            if desc and desc.lower() != en.lower():
                definitions.append(desc)
            yield {
                "traditional": trad,
                "simplified": simp,
                "pinyin": to_pinyin(simp),
                "definitions": definitions,
                "kind": "term",
                "pos": "",
                "literal": "",
                "origin": "",
            }


# ---------------------------------------------------------------------------
# Unihan
# ---------------------------------------------------------------------------


def read_unihan(path: Path) -> list[tuple[str, str, str]]:
    with zipfile.ZipFile(path) as z:
        text = z.read("Unihan_Readings.txt").decode("utf-8")
    chars: dict[str, dict[str, str]] = {}
    for line in text.splitlines():
        if not line.startswith("U+"):
            continue
        code, field, value = line.split("\t", 2)
        ch = chr(int(code[2:], 16))
        if field == "kDefinition":
            chars.setdefault(ch, {})["definition"] = value
        elif field == "kMandarin":
            chars.setdefault(ch, {})["pinyin"] = value.split()[0]
    # Keep characters with only a reading too: pinyin alone still helps.
    return [(c, v.get("pinyin", ""), v.get("definition", "")) for c, v in chars.items()]


# ---------------------------------------------------------------------------
# Build
# ---------------------------------------------------------------------------

SCHEMA = """
CREATE TABLE entries (
    id          INTEGER PRIMARY KEY,
    simplified  TEXT NOT NULL,
    traditional TEXT NOT NULL,
    pinyin      TEXT NOT NULL,
    definitions TEXT NOT NULL,          -- JSON array of strings
    source      TEXT NOT NULL,          -- wiktionary | wikidata
    kind        TEXT NOT NULL,          -- word | idiom | proverb | phrase | char | name | term
    pos         TEXT NOT NULL,
    literal     TEXT NOT NULL,
    origin      TEXT NOT NULL
);
CREATE TABLE chars (char TEXT PRIMARY KEY, pinyin TEXT NOT NULL, definition TEXT NOT NULL);
CREATE TABLE phrases (norm TEXT NOT NULL, simplified TEXT NOT NULL, traditional TEXT NOT NULL, source TEXT NOT NULL);
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
"""

INDEXES = """
CREATE INDEX idx_entries_simplified  ON entries(simplified);
CREATE INDEX idx_entries_traditional ON entries(traditional);
CREATE INDEX idx_phrases_norm        ON phrases(norm);
"""

SOURCE_ORDER = {"wiktionary": 0, "wikidata": 1}


def build(args: argparse.Namespace) -> None:
    out = Path(args.out)
    out.unlink(missing_ok=True)
    db = sqlite3.connect(out)
    db.executescript(SCHEMA)
    counts: dict[str, int] = {}
    idioms: set[str] = set()
    phrases: set[tuple[str, str, str, str]] = set()

    def add_phrase_forms(simp: str, trad: str, source: str) -> None:
        if PUNCT_RE.search(simp) or PUNCT_RE.search(trad):
            for form in {simp, trad}:
                phrases.add((normalize(form), simp, trad, source))

    def add_idiom(*forms: str) -> None:
        for form in forms:
            if len(normalize(form)) >= 4:
                idioms.add(form)
                idioms.add(normalize(form))

    # CC-CEDICT contributes idiom flags and punctuated phrases only — its
    # entries themselves stay in cedict.sqlite.
    if args.cedict.exists():
        n = 0
        for trad, simp, definition in read_cedict(args.cedict):
            add_phrase_forms(simp, trad, "cedict")
            if "(idiom)" in definition:
                add_idiom(simp, trad)
                n += 1
        counts["cedict_idioms"] = n
        print(f"cedict: {n:,} idioms flagged", file=sys.stderr)
        t2s = trad_to_simp_char_map(args.cedict)
    else:
        print(f"  warning: {args.cedict} missing; build it first with data/cedict/build_db.py", file=sys.stderr)
        t2s = {}

    rows = []
    if args.wiktionary and args.wiktionary.exists():
        wikt = read_wiktionary(args.wiktionary)
        for e in wikt:
            e["source"] = "wiktionary"
            rows.append(e)
            add_phrase_forms(e["simplified"], e["traditional"], "wiktionary")
            if e["kind"] in ("idiom", "proverb"):
                add_idiom(e["simplified"], e["traditional"])
        counts["wiktionary"] = len(wikt)
        print(f"wiktionary: {len(wikt):,} entries", file=sys.stderr)

    if args.wikidata and args.wikidata.exists():
        n = 0
        for e in read_wikidata(args.wikidata, t2s):
            e["source"] = "wikidata"
            rows.append(e)
            n += 1
        counts["wikidata"] = n
        print(f"wikidata: {n:,} terms", file=sys.stderr)

    rows.sort(key=lambda e: SOURCE_ORDER[e["source"]])
    db.executemany(
        "INSERT INTO entries (simplified, traditional, pinyin, definitions, source, kind, pos, literal, origin)"
        " VALUES (?,?,?,?,?,?,?,?,?)",
        (
            (e["simplified"], e["traditional"], e["pinyin"], json.dumps(e["definitions"], ensure_ascii=False),
             e["source"], e["kind"], e["pos"], e["literal"], e["origin"])
            for e in rows
        ),
    )

    if args.unihan and args.unihan.exists():
        chars = read_unihan(args.unihan)
        db.executemany("INSERT INTO chars VALUES (?,?,?)", chars)
        counts["unihan_chars"] = len(chars)
        print(f"unihan: {len(chars):,} characters", file=sys.stderr)

    db.executemany("INSERT INTO phrases VALUES (?,?,?,?)", sorted(phrases))
    counts["phrases"] = len(phrases)
    db.executemany("INSERT INTO meta VALUES (?,?)", [(k, str(v)) for k, v in counts.items()])
    db.executescript(INDEXES)
    db.commit()
    db.execute("VACUUM")
    db.close()

    args.idioms_out.write_text("\n".join(sorted(idioms)) + "\n", encoding="utf-8")
    print(f"wrote {out} and {args.idioms_out} ({len(idioms):,} idiom forms)", file=sys.stderr)


def main() -> None:
    src = HERE / "sources"
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--cedict", type=Path, default=ROOT / "data" / "cedict" / "cedict.sqlite")
    p.add_argument("--wiktionary", type=Path, default=src / "kaikki-chinese.jsonl.gz")
    p.add_argument("--wikidata", type=Path, default=src / "wikidata.tsv")
    p.add_argument("--unihan", type=Path, default=src / "Unihan.zip")
    p.add_argument("--out", type=Path, default=HERE / "specialist.sqlite")
    p.add_argument("--idioms-out", type=Path, default=HERE / "idioms.txt")
    build(p.parse_args())


if __name__ == "__main__":
    main()
