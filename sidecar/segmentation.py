"""Word segmentation + coarse POS bucketing for highlighting and click targets.

pkuseg (spacy-pkuseg, `spacy_ontonotes` model + its POS tagger) is the
primary segmenter: it is noticeably more accurate than jieba on ordinary
prose (e.g. jieba glues 今天天气 / 后在 into single "words"). jieba stays as a
fallback, used when the pkuseg models aren't present and for any text pkuseg's
output can't be realigned to.

Both taggers use PKU/ICTCLAS-style tags whose first letter is the broad
category (n=noun family, v=verb family, a=adjective family); bucketing on
that letter is the "faintly highlight nouns/verbs/adjectives" requirement.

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

import jieba
import jieba.posseg as pseg

log = logging.getLogger("segmentation")

_HIGHLIGHT_PREFIXES = {"n", "v", "a"}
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
    return flag[:1] if flag[:1] in _HIGHLIGHT_PREFIXES else "o"


def _realign(text: str, pairs) -> list[list[str]] | None:
    """pkuseg drops whitespace from its output; put it back so the tokens
    partition `text` exactly. Returns None if the output doesn't line up."""
    tokens = []
    idx = 0
    for word, flag in pairs:
        start = idx
        while idx < len(text) and text[idx].isspace():
            idx += 1
        if idx > start:
            tokens.append([text[start:idx], "o"])
        if text[idx : idx + len(word)] != word:
            return None
        tokens.append([word, _bucket(word, flag)])
        idx += len(word)
    if idx < len(text):
        if not text[idx:].isspace():
            return None
        tokens.append([text[idx:], "o"])
    return tokens


def _jieba_tokens(text: str) -> list[list[str]]:
    return [[word, _bucket(word, flag)] for word, flag in pseg.cut(text)]


# Latin words/numbers and ASCII punctuation. pkuseg mis-segments Chinese
# next to ASCII brackets (线粒体自噬(mitophagy) → 线粒 / 体自 / 噬( …), and
# technical text is full of them, so these runs are split off and only the
# Chinese stretches between them go to the segmenter.
_LATIN_RE = re.compile(r"[A-Za-z0-9]+(?:[.'’\-][A-Za-z0-9]+)*|[!-/:-@\[-`{-~]")


def _segment_chinese(text: str) -> list[list[str]]:
    seg = _pkuseg()
    if seg is not None and text:
        tokens = _realign(text, seg.cut(text))
        if tokens is not None:
            return tokens
        log.warning("pkuseg output didn't align with input; using jieba for this span")
    return _jieba_tokens(text)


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
