"""Pull author-supplied translations out of a paper.

Chinese technical writing usually gives the English for a term the first time
it appears: 线粒体自噬(mitophagy), 活性氧（reactive oxygen species, ROS）.
Those pairs beat any dictionary for that paper, so the app consults them
first (see src-tauri/src/lookup.rs).

The hard part is where the term starts: in 本研究发现线粒体自噬(mitophagy) the
bracket follows a run of characters, and only its tail is the term. This
returns every plausible boundary (suffixes of the run made of whole segmenter
tokens, stopping at function words) as `candidates`, plus a default `term`;
the Rust side, which holds the dictionaries, picks the longest candidate a
dictionary knows (glossary::pick_term).
"""

from __future__ import annotations

import re
from typing import Callable, Iterable

# A run of Chinese characters immediately followed by a bracketed span (ASCII or full-width).
PAIR_RE = re.compile(r"([㐀-䶿一-鿿]{1,30})\s*[(（]\s*([^()（）\n]{1,120}?)\s*[)）]")

# What's inside the brackets must look like an English term…
ENGLISH_RE = re.compile(r"^[A-Za-z][A-Za-z0-9 \-–'’/,.+αβγδκ]*$")
# …and not a figure/table/citation/statistic.
NOT_A_TERM_RE = re.compile(
    r"^(fig|figure|table|tab|eq|equation|see|ref|refs|et al|p\s*[<>=]|n\s*=|vs)\b|\b(19|20)\d{2}\b",
    re.IGNORECASE,
)

# A term can't start with one of these: function words and reporting verbs
# common in scientific prose end the phrase before the term.
BOUNDARY_WORDS = {
    "的", "了", "是", "在", "和", "与", "及", "以及", "对", "将", "把", "被", "为", "由", "从", "以",
    "即", "称", "称为", "或", "其", "该", "这", "这些", "那", "并", "而", "于", "中", "通过", "利用",
    "使用", "采用", "基于", "研究", "发现", "表明", "显示", "提出", "认为", "所谓", "一种", "一个",
    "本文", "本研究", "我们", "此外", "其中", "包括", "例如", "如", "等", "也", "又", "可", "可以",
    "能够", "导致", "引起", "影响", "调控", "抑制", "促进", "激活", "检测", "测定", "分析",
}

MAX_TERM_TOKENS = 4
MAX_TERM_CHARS = 12


def _candidates(run: str, segment: Callable[[str], Iterable[str]]) -> list[str]:
    tokens = [t for t in segment(run) if t.strip()]
    out: list[str] = []
    for k in range(1, min(MAX_TERM_TOKENS, len(tokens)) + 1):
        if tokens[-k] in BOUNDARY_WORDS:
            break
        cand = "".join(tokens[-k:])
        if len(cand) > MAX_TERM_CHARS:
            break
        out.append(cand)
    return out


def extract_glossary(
    text: str,
    segment: Callable[[str], Iterable[str]],
    context_chars: int = 30,
) -> list[dict]:
    """`segment` must return plain word strings (not (word, tag) pairs)."""
    results: list[dict] = []
    seen: set[str] = set()
    for m in PAIR_RE.finditer(text):
        run, inside = m.group(1), m.group(2).strip()
        if not ENGLISH_RE.match(inside) or NOT_A_TERM_RE.search(inside):
            continue
        if sum(c.isalpha() for c in inside) < 2:
            continue
        candidates = _candidates(run, segment)
        # Default when no dictionary knows any candidate: the longest one that
        # didn't cross a function word. Single characters are rarely what the
        # author glossed.
        candidates = [c for c in candidates if len(c) >= 2] or []
        if not candidates:
            continue
        term = candidates[-1]
        if run in seen or term in seen:  # first mention wins, as in the paper
            continue
        seen.update((run, term))
        start = max(0, m.start() - context_chars)
        end = min(len(text), m.end() + context_chars)
        results.append(
            {
                "term": term,
                "candidates": candidates,
                "english": inside.rstrip(",. "),
                "context": text[start:end].replace("\n", " "),
            }
        )
    return results
