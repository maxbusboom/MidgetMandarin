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


def tag_tokens(text: str) -> list[list[str]]:
    seg = _pkuseg()
    if seg is not None and text:
        tokens = _realign(text, seg.cut(text))
        if tokens is not None:
            return tokens
        log.warning("pkuseg output didn't align with input; using jieba for this span")
    return _jieba_tokens(text)


jieba.setLogLevel(logging.WARNING)
