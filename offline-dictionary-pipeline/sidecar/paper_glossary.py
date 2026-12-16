"""
Pull author-supplied translations out of a paper: 线粒体自噬(mitophagy), 活性氧（reactive oxygen species, ROS）.

Chinese papers usually give the English for a technical term the first time it appears.
These pairs beat any dictionary for that paper, so the app checks them first.

Usage in the sidecar, after PDF text extraction:

    from paper_glossary import extract_glossary
    pairs = extract_glossary(text, segment=lambda s: seg.cut(s), known_words=dictionary_words)
    # -> [{"term": "线粒体自噬", "english": "mitophagy", "context": "...本研究发现线粒体自噬(mitophagy)在..."}]

`segment` is your existing pkuseg/jieba cut function. `known_words` is optional (a set of
dictionary headwords, e.g. loaded from segmenter_words.txt) and helps pick the term boundary.
"""

from __future__ import annotations

import re
from typing import Callable, Iterable

# A run of Chinese characters immediately followed by a bracketed span (ASCII or full-width).
PAIR_RE = re.compile(
    r"([㐀-䶿一-鿿]{1,30})\s*[(（]\s*([^()（）\n]{1,120}?)\s*[)）]"
)

# What's inside the brackets must look like an English term.
ENGLISH_RE = re.compile(r"^[A-Za-z][A-Za-z0-9 \-–'’/,.+αβγδκ]*$")
NOT_A_TERM_RE = re.compile(
    r"^(fig|figure|table|tab|eq|equation|see|ref|refs|et al|p\s*[<>=]|n\s*=|vs)\b|\b(19|20)\d{2}\b",
    re.IGNORECASE,
)

# Words that end a phrase and start the term: the term can't begin with one of these.
# Keep this list to function words and reporting verbs common in scientific prose.
BOUNDARY_WORDS = {
    "的", "了", "是", "在", "和", "与", "及", "以及", "对", "将", "把", "被", "为", "由", "从", "以",
    "即", "称", "称为", "或", "其", "该", "这", "这些", "那", "并", "而", "于", "中", "通过", "利用",
    "使用", "采用", "基于", "研究", "发现", "表明", "显示", "提出", "认为", "所谓", "一种", "一个",
    "本文", "本研究", "我们", "此外", "其中", "包括", "例如", "如", "等", "也", "又", "可", "可以",
    "能够", "导致", "引起", "影响", "调控", "抑制", "促进", "激活", "检测", "测定", "分析",
}

MAX_TERM_TOKENS = 4
MAX_TERM_CHARS = 12


def _pick_term(run: str, segment: Callable[[str], Iterable[str]], known: set[str] | None) -> str | None:
    tokens = [t for t in segment(run) if t.strip()]
    if not tokens:
        return None

    # Candidate terms are suffixes of the run: last token, last two tokens, ...
    candidates: list[str] = []
    for k in range(1, min(MAX_TERM_TOKENS, len(tokens)) + 1):
        if tokens[-k] in BOUNDARY_WORDS:
            break
        cand = "".join(tokens[-k:])
        if len(cand) > MAX_TERM_CHARS:
            break
        candidates.append(cand)
    if not candidates:
        return None

    # Prefer the longest candidate the dictionary already knows; else the longest that
    # didn't cross a boundary word. Single characters are rarely what the author glossed.
    if known:
        hits = [c for c in candidates if c in known and len(c) >= 2]
        if hits:
            return max(hits, key=len)
    best = candidates[-1]
    return best if len(best) >= 2 else None


def extract_glossary(
    text: str,
    segment: Callable[[str], Iterable[str]],
    known_words: set[str] | None = None,
    context_chars: int = 30,
) -> list[dict[str, str]]:
    results: list[dict[str, str]] = []
    seen: set[str] = set()
    for m in PAIR_RE.finditer(text):
        run, inside = m.group(1), m.group(2).strip()
        if not ENGLISH_RE.match(inside) or NOT_A_TERM_RE.search(inside):
            continue
        if sum(c.isalpha() for c in inside) < 2:
            continue
        term = _pick_term(run, segment, known_words)
        if not term or term in seen:   # first mention wins, as in the paper
            continue
        seen.add(term)
        start = max(0, m.start() - context_chars)
        end = min(len(text), m.end() + context_chars)
        results.append({
            "term": term,
            "english": inside.rstrip(",. "),
            "context": text[start:end].replace("\n", " "),
        })
    return results


def load_known_words(path: str) -> set[str]:
    with open(path, encoding="utf-8") as f:
        return {line.strip() for line in f if line.strip()}
