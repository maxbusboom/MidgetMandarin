#!/usr/bin/env python3
"""
Build a merged offline Chinese-English dictionary for the app.

Run this on your dev machine (not inside the app). It reads the raw source files,
merges them into one SQLite file the Rust side can query, and writes a word list
for pkuseg/jieba so the segmenter splits text into words the dictionary actually has.

Sources (download these yourself; all are free):
  --cedict    cedict_ts.u8                  https://www.mdbg.net/chinese/dictionary?page=cc-cedict  (CC BY-SA 4.0)
  --wiktionary kaikki.org-dictionary-Chinese.jsonl(.gz)   https://kaikki.org/dictionary/Chinese/  (CC BY-SA)
  --wikidata  either a TSV you extracted (zh<TAB>en[<TAB>zh_hant]) or the official
              Wikidata JSON dump latest-all.json.gz / .bz2                         (CC0)
  --unihan    Unihan.zip, or the folder you unzipped it to                         (Unicode License)

Every source is optional, so you can start with CC-CEDICT + Unihan and add the rest later.

Outputs:
  dictionary.sqlite   entries + chars tables (bundle as a Tauri resource)
  segmenter_words.txt one multi-character headword per line (pkuseg user_dict / jieba userdict)

Optional extras: `pip install pypinyin` to generate pinyin for Wikidata terms (which have none).
"""

from __future__ import annotations

import argparse
import bz2
import gzip
import io
import json
import re
import sqlite3
import sys
import zipfile
from pathlib import Path
from typing import Iterator

# Lower number = shown first in the popup.
PRIORITY = {"cedict": 10, "wiktionary": 20, "wikidata": 30}

CJK_RE = re.compile(r"^[㐀-䶿一-鿿豈-﫿\U00020000-\U0002ebef·・]+$")

# Wikidata "instance of" (P31) values to skip: they add millions of names that would
# swamp the segmenter and aren't vocabulary. Taxa, chemicals, diseases, genes etc. are kept.
WIKIDATA_SKIP_P31 = {
    "Q5",          # human
    "Q13442814",   # scholarly article (tens of millions of items)
    "Q4167836",    # Wikimedia category
    "Q4167410",    # Wikimedia disambiguation page
    "Q11266439",   # Wikimedia template
    "Q17633526",   # Wikinews article
    "Q486972",     # human settlement
    "Q532",        # village
    "Q515",        # city
    "Q3957",       # town
    "Q79007",      # street
    "Q482994",     # album
    "Q7366",       # song
    "Q11424",      # film
    "Q5398426",    # television series
    "Q7725634",    # literary work
    "Q571",        # book
    "Q4830453",    # business
    "Q43229",      # organization
    "Q3918",       # university
    "Q16970",      # church building
    "Q2668072",    # collection
    "Q13406463",   # Wikimedia list article
    "Q101352",     # family name
    "Q202444",     # given name
}


def open_text(path: Path) -> io.TextIOBase:
    if path.suffix == ".gz":
        return gzip.open(path, "rt", encoding="utf-8")
    if path.suffix == ".bz2":
        return bz2.open(path, "rt", encoding="utf-8")
    return open(path, "r", encoding="utf-8")


# ---------------------------------------------------------------------------
# Pinyin helpers
# ---------------------------------------------------------------------------

_TONE_MARKS = {
    "a": "āáǎà", "e": "ēéěè", "i": "īíǐì", "o": "ōóǒò", "u": "ūúǔù", "ü": "ǖǘǚǜ",
}


def numbered_to_marked(syllable: str) -> str:
    """'lu:4' / 'lv4' / 'zhong1' -> 'lǜ' / 'zhōng'. Leaves anything odd unchanged."""
    m = re.fullmatch(r"([A-Za-zü:]+)([1-5])", syllable)
    if not m:
        return syllable
    body, tone = m.group(1).replace("u:", "ü").replace("v", "ü").replace("U:", "Ü"), int(m.group(2))
    if tone == 5:
        return body
    lower = body.lower()
    # Standard placement rules: a/e take the mark; in "ou" the o does; otherwise the last vowel.
    if "a" in lower:
        idx = lower.index("a")
    elif "e" in lower:
        idx = lower.index("e")
    elif "ou" in lower:
        idx = lower.index("o")
    else:
        idx = max((i for i, ch in enumerate(lower) if ch in "iouü"), default=-1)
    if idx < 0:
        return body
    ch = lower[idx]
    marked = _TONE_MARKS[ch][tone - 1]
    if body[idx].isupper():
        marked = marked.upper()
    return body[:idx] + marked + body[idx + 1:]


def cedict_pinyin(raw: str) -> str:
    return " ".join(numbered_to_marked(s) for s in raw.split())


try:
    from pypinyin import Style, pinyin as _pypinyin  # type: ignore

    def guess_pinyin(text: str) -> str:
        return " ".join(p[0] for p in _pypinyin(text, style=Style.TONE))
except ImportError:  # optional dependency
    def guess_pinyin(text: str) -> str:
        return ""


# ---------------------------------------------------------------------------
# Readers. Each yields (simplified, traditional, pinyin, [definitions])
# ---------------------------------------------------------------------------

CEDICT_LINE = re.compile(r"^(\S+) (\S+) \[([^\]]*)\] /(.*)/\s*$")


def read_cedict(path: Path) -> Iterator[tuple[str, str, str, list[str]]]:
    with open_text(path) as f:
        for line in f:
            if line.startswith("#"):
                continue
            m = CEDICT_LINE.match(line.rstrip("\n"))
            if not m:
                continue
            trad, simp, py, defs = m.groups()
            yield simp, trad, cedict_pinyin(py), [d for d in defs.split("/") if d]


def _kaikki_pinyin(entry: dict) -> str:
    for s in entry.get("sounds", []):
        tags = s.get("tags", [])
        val = s.get("zh_pron") or s.get("zh-pron")
        if val and "Mandarin" in tags and ("Pinyin" in tags or "standard" in tags or len(tags) <= 2):
            return val
    return ""


def _kaikki_variants(entry: dict) -> tuple[str, str]:
    word = entry["word"]
    simp = trad = word
    for form in entry.get("forms", []):
        tags = form.get("tags", [])
        if "Simplified-Chinese" in tags or "Simplified" in tags:
            simp = form.get("form", simp)
        elif "Traditional-Chinese" in tags or "Traditional" in tags:
            trad = form.get("form", trad)
    return simp, trad


def read_wiktionary(path: Path) -> Iterator[tuple[str, str, str, list[str]]]:
    with open_text(path) as f:
        for line in f:
            try:
                entry = json.loads(line)
            except json.JSONDecodeError:
                continue
            if entry.get("lang_code") not in ("zh", "cmn"):
                continue
            word = entry.get("word", "")
            if not CJK_RE.match(word):
                continue
            glosses: list[str] = []
            for sense in entry.get("senses", []):
                # Skip "simplified form of X" style redirects: the real entry has the meaning.
                if sense.get("form_of") or sense.get("alt_of"):
                    continue
                for g in sense.get("glosses", [])[-1:]:  # last gloss is the most specific
                    if g and g not in glosses:
                        glosses.append(g)
            if not glosses:
                continue
            simp, trad = _kaikki_variants(entry)
            pos = entry.get("pos")
            if pos and pos not in ("name", "character", "soft-redirect"):
                glosses = [f"({pos}) {glosses[0]}"] + glosses[1:]
            yield simp, trad, _kaikki_pinyin(entry), glosses


def _wikidata_rows_from_dump(path: Path) -> Iterator[tuple[str, str, str]]:
    with open_text(path) as f:
        for line in f:
            line = line.strip().rstrip(",")
            if not line.startswith("{"):
                continue
            try:
                item = json.loads(line)
            except json.JSONDecodeError:
                continue
            labels = item.get("labels", {})
            en = labels.get("en", {}).get("value")
            zh = (labels.get("zh-hans") or labels.get("zh-cn") or labels.get("zh") or {}).get("value")
            if not en or not zh:
                continue
            p31 = {
                c.get("mainsnak", {}).get("datavalue", {}).get("value", {}).get("id")
                for c in item.get("claims", {}).get("P31", [])
            }
            if p31 & WIKIDATA_SKIP_P31:
                continue
            zh_hant = (labels.get("zh-hant") or labels.get("zh-tw") or {}).get("value", "")
            yield zh, en, zh_hant


def _wikidata_rows_from_tsv(path: Path) -> Iterator[tuple[str, str, str]]:
    with open_text(path) as f:
        for line in f:
            parts = line.rstrip("\n").split("\t")
            if len(parts) >= 2 and not line.startswith("#"):
                yield parts[0], parts[1], parts[2] if len(parts) > 2 else ""


def read_wikidata(path: Path) -> Iterator[tuple[str, str, str, list[str]]]:
    is_dump = ".json" in path.name
    rows = _wikidata_rows_from_dump(path) if is_dump else _wikidata_rows_from_tsv(path)
    for zh, en, zh_hant in rows:
        if not CJK_RE.match(zh) or len(zh) < 2:
            continue
        yield zh, zh_hant or zh, guess_pinyin(zh), [en]


def read_unihan(path: Path) -> dict[str, dict[str, str]]:
    """Returns {char: {'pinyin': ..., 'definition': ...}} from Unihan_Readings.txt."""
    if path.is_dir():
        text = (path / "Unihan_Readings.txt").read_text(encoding="utf-8")
    elif path.suffix == ".zip":
        with zipfile.ZipFile(path) as z:
            text = z.read("Unihan_Readings.txt").decode("utf-8")
    else:
        text = path.read_text(encoding="utf-8")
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
    return chars


# ---------------------------------------------------------------------------
# Build
# ---------------------------------------------------------------------------

SCHEMA = """
CREATE TABLE entries (
    id          INTEGER PRIMARY KEY,
    simplified  TEXT NOT NULL,
    traditional TEXT NOT NULL,
    pinyin      TEXT NOT NULL,
    definitions TEXT NOT NULL,   -- JSON array of strings
    source      TEXT NOT NULL,   -- cedict | wiktionary | wikidata
    priority    INTEGER NOT NULL
);
CREATE TABLE chars (
    char        TEXT PRIMARY KEY,
    pinyin      TEXT NOT NULL,
    definition  TEXT NOT NULL
);
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
"""

INDEXES = """
CREATE INDEX idx_entries_simplified  ON entries(simplified, priority);
CREATE INDEX idx_entries_traditional ON entries(traditional, priority);
"""


def build(args: argparse.Namespace) -> None:
    out = Path(args.out)
    if out.exists():
        out.unlink()
    db = sqlite3.connect(out)
    db.executescript(SCHEMA)

    seen: set[tuple[str, str]] = set()   # (simplified, lowercased first definition) to drop exact dupes
    headwords: set[str] = set()
    counts: dict[str, int] = {}

    sources = [("cedict", args.cedict, read_cedict),
               ("wiktionary", args.wiktionary, read_wiktionary),
               ("wikidata", args.wikidata, read_wikidata)]

    for name, path, reader in sources:
        if not path:
            continue
        n = 0
        batch = []
        for simp, trad, py, defs in reader(Path(path)):
            key = (simp, defs[0].lower())
            if key in seen:
                continue
            seen.add(key)
            batch.append((simp, trad, py, json.dumps(defs, ensure_ascii=False), name, PRIORITY[name]))
            if 2 <= len(simp) <= args.max_word_len:
                headwords.add(simp)
                if trad != simp:
                    headwords.add(trad)
            n += 1
            if len(batch) >= 10_000:
                db.executemany("INSERT INTO entries (simplified, traditional, pinyin, definitions, source, priority)"
                               " VALUES (?,?,?,?,?,?)", batch)
                batch.clear()
        if batch:
            db.executemany("INSERT INTO entries (simplified, traditional, pinyin, definitions, source, priority)"
                           " VALUES (?,?,?,?,?,?)", batch)
        counts[name] = n
        print(f"{name}: {n:,} entries", file=sys.stderr)

    if args.unihan:
        chars = read_unihan(Path(args.unihan))
        rows = [(c, v.get("pinyin", ""), v["definition"]) for c, v in chars.items() if "definition" in v]
        db.executemany("INSERT INTO chars VALUES (?,?,?)", rows)
        counts["unihan_chars"] = len(rows)
        print(f"unihan: {len(rows):,} characters", file=sys.stderr)

    db.executemany("INSERT INTO meta VALUES (?,?)", [(k, str(v)) for k, v in counts.items()])
    db.executescript(INDEXES)
    db.commit()
    db.execute("VACUUM")
    db.close()

    words_path = Path(args.words_out)
    words_path.write_text("\n".join(sorted(headwords)) + "\n", encoding="utf-8")
    print(f"wrote {out} and {words_path} ({len(headwords):,} segmenter words)", file=sys.stderr)


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--cedict")
    p.add_argument("--wiktionary")
    p.add_argument("--wikidata")
    p.add_argument("--unihan")
    p.add_argument("--out", default="dictionary.sqlite")
    p.add_argument("--words-out", default="segmenter_words.txt")
    p.add_argument("--max-word-len", type=int, default=12,
                   help="longest headword to give the segmenter (long Wikidata labels are usually phrases)")
    args = p.parse_args()
    if not any([args.cedict, args.wiktionary, args.wikidata, args.unihan]):
        p.error("give at least one source")
    build(args)


if __name__ == "__main__":
    main()
