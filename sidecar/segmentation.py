"""Word segmentation + coarse POS bucketing for highlighting and click targets.

pkuseg (spacy-pkuseg, `spacy_ontonotes` model + its POS tagger) is the
primary segmenter: it is noticeably more accurate than jieba on ordinary
prose (e.g. jieba glues 今天天气 / 后在 into single "words"). jieba stays as a
fallback, used when the pkuseg models aren't present and for any text pkuseg's
output can't be realigned to.

Both taggers use PKU/ICTCLAS-style tags whose first letter is the broad
category (n=noun family, v=verb family, a=adjective family, b=non-predicate
adjective such as 恶性/随机); bucketing on that letter is the "faintly
highlight nouns/verbs/adjectives" requirement, extended to the other parts
of speech (_CATEGORY) so each can be coloured and switched on or off.

A fragment the segmenter split off a word (恶性 / 肿瘤, 后 / 验概率) is then
glued back onto its neighbour when the two together are a CC-CEDICT word;
see _merge_fragments for the rule and the cases it must not touch.

Contract callers rely on (pdf_extract._word_boxes walks tokens in lockstep
with per-character boxes): the returned tokens always concatenate back to
exactly the input string, whitespace included.
"""

import logging
import os
import re
import sys
import threading
from pathlib import Path

import sqlite3

import jieba
import jieba.posseg as pseg

log = logging.getLogger("segmentation")

# Nouns, verbs, adjectives: the "content" words fragment re-joining is about.
_HIGHLIGHT_PREFIXES = {"n", "v", "a"}

# Part-of-speech categories the reader colours, by first letter of the PKU /
# ICTCLAS tag. Everything else (interjections, onomatopoeia, morphemes,
# punctuation, the taggers' idiom tags) is "o", uncoloured; "i" is reserved
# for idioms found by mark_idioms.
_CATEGORY = {
    "n": "n",  # nouns, names (nr ns nt nz)
    "s": "n",  # place words (家里, 山上)
    "t": "n",  # time words (今天, 从前)
    "f": "n",  # localizers (上, 中, 之间), "nouns of locality"
    "j": "n",  # abbreviations
    "v": "v",
    "a": "a",
    "b": "a",  # 区别词, non-predicate adjectives (恶性, 随机, 主要)
    "z": "a",  # 状态词, descriptive adjectives (雪白)
    "d": "d",  # adverbs
    "r": "r",  # pronouns
    "m": "m",  # numerals
    "q": "m",  # measure words, grouped with numbers (三 个, 一 种)
    "p": "p",  # prepositions
    "c": "c",  # conjunctions
    "u": "u",  # particles (的 了 着 过)
    "y": "u",  # sentence-final particles (吗 呢 吧)
}
_PKUSEG_MODEL = "spacy_ontonotes"


def _models_dir() -> Path:
    # Frozen (PyInstaller) builds unpack bundled data under sys._MEIPASS;
    # in dev the models sit next to this file (scripts/build-sidecar.sh
    # downloads them).
    base = Path(getattr(sys, "_MEIPASS", Path(__file__).resolve().parent))
    return base / "pkuseg_models"


# pkuseg reads PKUSEG_HOME when it is imported, and downloads any model it
# can't find there — so point it at our bundled copy before importing, and
# only construct it once we've confirmed the models exist (no stray network
# calls from the app).
os.environ.setdefault("PKUSEG_HOME", str(_models_dir()))

_seg = None
_seg_lock = threading.Lock()
_seg_failed = False


def _pkuseg():
    global _seg, _seg_failed
    if _seg is not None or _seg_failed:
        return _seg
    with _seg_lock:
        if _seg is not None or _seg_failed:
            return _seg
        home = Path(os.environ["PKUSEG_HOME"])
        if not (home / _PKUSEG_MODEL).is_dir() or not (home / "postag").is_dir():
            log.warning("pkuseg models not found in %s — falling back to jieba", home)
            _seg_failed = True
            return None
        try:
            import spacy_pkuseg

            # pkuseg re-downloads a model whenever its .zip isn't cached next
            # to it; the bundle ships only the unzipped models, which we've
            # just confirmed exist, so never let it reach the network.
            spacy_pkuseg.download_model = lambda *args, **kwargs: None
            _seg = spacy_pkuseg.pkuseg(model_name=_PKUSEG_MODEL, postag=True)
        except Exception:
            log.exception("failed to load pkuseg — falling back to jieba")
            _seg_failed = True
        return _seg


def warm_up() -> None:
    """Load pkuseg (a few seconds) in the background so the first PDF import
    doesn't pay for it."""
    threading.Thread(target=_pkuseg, daemon=True).start()


def _has_cjk(word: str) -> bool:
    return any("㐀" <= ch <= "鿿" or "豈" <= ch <= "﫿" for ch in word)


def _bucket(word: str, flag: str) -> str:
    # Taggers label Latin words/numbers with arbitrary tags (pkuseg tags
    # "Hello" as v) — only highlight actual Chinese words.
    if not _has_cjk(word):
        return "o"
    return _CATEGORY.get(flag[:1], "o")


def _realign(text: str, pairs) -> list[list[str]] | None:
    """pkuseg drops whitespace from its output; put it back so the tokens
    partition `text` exactly. Returns [word, tag] pairs (whitespace tagged
    "w"), or None if the output doesn't line up."""
    tokens = []
    idx = 0
    for word, flag in pairs:
        start = idx
        while idx < len(text) and text[idx].isspace():
            idx += 1
        if idx > start:
            tokens.append([text[start:idx], "w"])
        if text[idx : idx + len(word)] != word:
            return None
        tokens.append([word, flag])
        idx += len(word)
    if idx < len(text):
        if not text[idx:].isspace():
            return None
        tokens.append([text[idx:], "w"])
    return tokens


def _jieba_pairs(text: str) -> list[list[str]]:
    return [[word, flag] for word, flag in pseg.cut(text)]


# ---------------------------------------------------------------------------
# Re-joining fragments
#
# The segmenter sometimes leaves part of a word as its own uncoloured token:
# 恶性/b 肿瘤/n, 后/f 验概率/n, 置信区/n 间/f, 双/m 侧/f. Such a fragment
# (any token that isn't a noun, verb or adjective) is joined to its left or
# right neighbour when the pair is a CC-CEDICT word.
#
# Tested on the library's papers and on sentences built to break it. Without
# the guards below it went wrong often, nearly always through grammar words:
#   细胞中的作用 → 中的 (in + 的), 对本研究 → 对本, 门把手 → 门把,
#   来了一个人 → 一个人 ("alone"). So these never take part in a join:
#   - particles 的 地 得 了 着 过 之 所 and sentence-final 吗 呢 吧 啊 么
#   - prepositions (p), conjunctions (c), modal particles (y), punctuation
#   - a number + measure that's already a unit (一个, 三种), tag m, 2+ chars
#
# Two coloured tokens (线/n 粒体/n, 后验/v 概率/n, 中性粒/n 细胞/n) are joined
# only when one of them isn't a dictionary word on its own, i.e. it really is
# a fragment. Joining two real words that happen to form an entry went wrong
# in testing (每一研究报告多个效应量 → 研究报告 "research report", where it
# means "each study reports"), and "Part of" in the lookup already offers
# such compounds, so those stay as they are.

_JOIN_BLOCKED_TAGS = {"p", "c", "y", "w", "e", "o", "x"}
_JOIN_BLOCKED_WORDS = set("的地得了着过之所吗呢吧啊么")

_cedict_words: set[str] | None = None


def _dictionary_words() -> set[str]:
    global _cedict_words
    if _cedict_words is None:
        path = os.environ.get("MIDGET_MANDARIN_CEDICT") or str(
            Path(__file__).resolve().parent.parent / "data" / "cedict" / "cedict.sqlite"
        )
        words: set[str] = set()
        try:
            con = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
            try:
                for simp, trad in con.execute("SELECT simplified, traditional FROM dictionary"):
                    words.add(simp)
                    words.add(trad)
            finally:
                con.close()
        except sqlite3.Error:
            log.warning("CC-CEDICT not found at %s; split words won't be re-joined", path)
        _cedict_words = words
    return _cedict_words


def _content(flag: str) -> bool:
    return flag[:1] in _HIGHLIGHT_PREFIXES


def _joinable(word: str, flag: str) -> bool:
    return (
        _has_cjk(word)
        and flag[:1] not in _JOIN_BLOCKED_TAGS
        and word not in _JOIN_BLOCKED_WORDS
        and not (flag[:1] == "m" and len(word) > 1)
    )


def _merge_fragments(pairs: list[list[str]]) -> list[list[str]]:
    words = _dictionary_words()
    if not words:
        return pairs
    out: list[list[str]] = []
    joined_last = False  # a token made by a join doesn't join again
    i = 0
    while i < len(pairs):
        word, flag = pairs[i]
        if _content(flag) and _has_cjk(word) and i + 1 < len(pairs):
            nxt, nflag = pairs[i + 1]
            if (
                _content(nflag)
                and _has_cjk(nxt)
                and word + nxt in words
                and (word not in words or nxt not in words)
            ):
                # Nouns win (线粒体 is a noun even if 粒体 was tagged
                # otherwise); else the last part, the head of a compound.
                tag = flag if flag[:1] == "n" else nflag
                out.append([word + nxt, tag])
                joined_last = True
                i += 2
                continue
        if _content(flag) or not _joinable(word, flag):
            out.append([word, flag])
            joined_last = False
            i += 1
            continue
        options = []  # (length, prefers-content, side)
        if out and not joined_last and _joinable(*out[-1]) and out[-1][0] + word in words:
            options.append((len(out[-1][0]) + len(word), _content(out[-1][1]), "left"))
        if i + 1 < len(pairs) and _joinable(*pairs[i + 1]) and word + pairs[i + 1][0] in words:
            options.append((len(word) + len(pairs[i + 1][0]), _content(pairs[i + 1][1]), "right"))
        if not options:
            out.append([word, flag])
            joined_last = False
            i += 1
            continue
        # Longest word wins; on a tie, the side that is a noun/verb/adjective.
        side = max(options)[2]
        if side == "left":
            other = out.pop()
            parts = [other, [word, flag]]
            i += 1
        else:
            parts = [[word, flag], pairs[i + 1]]
            i += 2
        # The joined word takes the tag of its content part (恶性+肿瘤 → n),
        # so it is coloured like the word the fragment belonged to.
        tag = next((f for _, f in parts if _content(f)), parts[0][1])
        out.append([parts[0][0] + parts[1][0], tag])
        joined_last = True
    return out


def _to_tokens(pairs: list[list[str]]) -> list[list[str]]:
    return [[word, _bucket(word, flag)] for word, flag in _merge_fragments(pairs)]


# Latin words/numbers and ASCII punctuation. pkuseg mis-segments Chinese
# next to ASCII brackets (线粒体自噬(mitophagy) → 线粒 / 体自 / 噬( …), and
# technical text is full of them, so these runs are split off and only the
# Chinese stretches between them go to the segmenter.
_LATIN_RE = re.compile(r"[A-Za-z0-9]+(?:[.'’\-][A-Za-z0-9]+)*|[!-/:-@\[-`{-~]")


def _segment_chinese(text: str) -> list[list[str]]:
    seg = _pkuseg()
    if seg is not None and text:
        pairs = _realign(text, seg.cut(text))
        if pairs is not None:
            return _to_tokens(pairs)
        log.warning("pkuseg output didn't align with input; using jieba for this span")
    return _to_tokens(_jieba_pairs(text))


def _segment(text: str) -> list[list[str]]:
    tokens: list[list[str]] = []
    pos = 0
    for m in _LATIN_RE.finditer(text):
        if m.start() > pos:
            tokens.extend(_segment_chinese(text[pos : m.start()]))
        tokens.append([m.group(), "o"])
        pos = m.end()
    if pos < len(text):
        tokens.extend(_segment_chinese(text[pos:]))
    return tokens


def words(text: str) -> list[str]:
    """Plain segmented words, without idiom merging."""
    return [w for w, _ in _segment(text)]


# ---------------------------------------------------------------------------
# Idiom underlining
# ---------------------------------------------------------------------------
# Idioms/proverbs (from CC-CEDICT and Wiktionary, built by
# data/specialist/build_specialist.py) are merged into a single "i" token, so
# the reader underlines them and a click looks up the whole phrase — the
# segmenter would otherwise split 玉不琢不成器 into five unrelated words.

_idioms: dict[str, list[str]] | None = None  # first character → idioms, longest first


def _idiom_index() -> dict[str, list[str]]:
    global _idioms
    if _idioms is None:
        path = os.environ.get("MIDGET_MANDARIN_IDIOMS") or str(
            Path(__file__).resolve().parent.parent / "data" / "specialist" / "idioms.txt"
        )
        index: dict[str, list[str]] = {}
        try:
            with open(path, encoding="utf-8") as f:
                for line in f:
                    idiom = line.strip()
                    if idiom:
                        index.setdefault(idiom[0], []).append(idiom)
        except OSError:
            log.warning("idiom list not found at %s; idioms won't be underlined", path)
        for group in index.values():
            group.sort(key=len, reverse=True)
        _idioms = index
    return _idioms


def mark_idioms(tokens: list[list[str]]) -> list[list[str]]:
    index = _idiom_index()
    if not index:
        return tokens
    text = "".join(t for t, _ in tokens)
    spans: list[tuple[int, int]] = []
    i = 0
    while i < len(text):
        for idiom in index.get(text[i], ()):
            if text.startswith(idiom, i):
                spans.append((i, i + len(idiom)))
                i += len(idiom)
                break
        else:
            i += 1
    if not spans:
        return tokens

    # Rebuild: tokens outside spans keep their tags (split at a span edge if
    # needed); everything inside a span becomes one idiom token.
    out: list[list[str]] = []
    pos = 0
    span_iter = iter(spans)
    span = next(span_iter, None)
    for tok, tag in tokens:
        tok_start, tok_end = pos, pos + len(tok)
        cursor = tok_start
        while cursor < tok_end:
            if span and span[0] <= cursor < span[1]:
                # inside a span: emit the idiom once, at its start
                if cursor == span[0]:
                    out.append([text[span[0]:span[1]], "i"])
                cursor = min(span[1], tok_end)
                if cursor == span[1]:
                    span = next(span_iter, None)
            else:
                stop = min(tok_end, span[0]) if span and span[0] > cursor else tok_end
                out.append([text[cursor:stop], tag])
                cursor = stop
        pos = tok_end
    return out


def tag_tokens(text: str) -> list[list[str]]:
    return mark_idioms(_segment(text))


jieba.setLogLevel(logging.WARNING)
