"""Contextual word segmentation + POS tagging with a small transformer, run
through ONNX Runtime (no PyTorch in the app).

The model is LTP (HIT-SCIR's Language Technology Platform) with its encoder
and its word-segmentation and POS heads exported to ONNX by
scripts/export_neural_model.py; the other LTP heads (NER, parsing) are
dropped. Per character the graph outputs word-boundary logits (B-W / I-W)
and POS logits; a word's tag is the POS prediction at its first character,
exactly as LTP's own pipeline does.

The model was trained on simplified Chinese, so traditional characters are
mapped to simplified (one character to one character, from CC-CEDICT) for
the model's input only; the words returned are always slices of the
original text.

Input longer than the model's 512-token window is cut into sentences
(and, if a sentence is still too long, at clause punctuation, and only as a
last resort at a fixed length) and each piece is run separately.
"""

from __future__ import annotations

import json
import logging
import sqlite3
from collections import Counter
from pathlib import Path

import numpy as np

log = logging.getLogger("neural_segmenter")

MAX_TOKENS = 510  # 512 minus [CLS] and [SEP]
_SENTENCE_ENDS = set("。！？!?；;…\n")
_CLAUSE_BREAKS = set("，,、：:）)」』”")


class NeuralSegmenter:
    """Loads model.onnx + tokenizer.json + labels.json from model_dir."""

    def __init__(
        self,
        model_dir: str | Path,
        t2s: dict[str, str] | None = None,
        never_tags: set[str] | frozenset[str] = frozenset(),
    ):
        from tokenizers import Tokenizer

        model_dir = Path(model_dir)
        self.tokenizer = Tokenizer.from_file(str(model_dir / "tokenizer.json"))
        self.tokenizer.no_padding()
        self.tokenizer.no_truncation()
        labels = json.loads((model_dir / "labels.json").read_text(encoding="utf-8"))
        self.cws_labels: list[str] = labels["cws"]
        self.pos_labels: list[str] = labels["pos"]
        self.word_start = self.cws_labels.index("B-W")
        # POS labels never chosen: the word takes its most likely other tag.
        self._pos_mask = np.array([0.0 if t not in never_tags else -np.inf for t in self.pos_labels])
        self.t2s = t2s or {}
        self._session = None
        self._model_path = model_dir / "model.onnx"
        self._load_session()

    # The inference call is the one thing the PyTorch reference used to
    # validate the export overrides (it must return the same arrays).
    def _load_session(self) -> None:
        import onnxruntime as ort

        opts = ort.SessionOptions()
        opts.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL
        self._session = ort.InferenceSession(str(self._model_path), opts, providers=["CPUExecutionProvider"])

    def _infer(self, input_ids: np.ndarray, attention_mask: np.ndarray, token_type_ids: np.ndarray):
        cws, pos = self._session.run(
            ["cws_logits", "pos_logits"],
            {"input_ids": input_ids, "attention_mask": attention_mask, "token_type_ids": token_type_ids},
        )
        return cws, pos

    # ------------------------------------------------------------------

    def cut(self, text: str) -> list[tuple[str, str]]:
        """(word, LTP POS tag) pairs that partition `text` exactly; runs of
        whitespace come back as their own tokens tagged "w"."""
        out: list[tuple[str, str]] = []
        for start, end in self._pieces(text):
            out.extend(self._cut_piece(text, start, end))
        return out

    def _model_text(self, text: str) -> str:
        if not self.t2s:
            return text
        return "".join(self.t2s.get(ch, ch) for ch in text)

    def _token_count(self, text: str) -> int:
        return len(self.tokenizer.encode(text, add_special_tokens=False).ids)

    def _pieces(self, text: str) -> list[tuple[int, int]]:
        """Splits text into spans that fit the model window, preferring
        sentence ends, then clause breaks."""
        sentences = _split_after(text, 0, len(text), _SENTENCE_ENDS)
        pieces: list[tuple[int, int]] = []
        for s, e in sentences:
            if self._token_count(text[s:e]) <= MAX_TOKENS:
                pieces.append((s, e))
                continue
            clauses = _split_after(text, s, e, _CLAUSE_BREAKS)
            for cs, ce in _pack(text, clauses, self._token_count):
                pieces.extend(self._hard_split(text, cs, ce))
        return pieces

    def _hard_split(self, text: str, start: int, end: int) -> list[tuple[int, int]]:
        # Last resort for a clause with no punctuation longer than the
        # window: fixed-size cuts (a word straddling a cut is split there).
        if self._token_count(text[start:end]) <= MAX_TOKENS:
            return [(start, end)]
        out = []
        step = MAX_TOKENS // 2  # characters; ≤ 1 token each for CJK
        for s in range(start, end, step):
            out.append((s, min(end, s + step)))
        return out

    def _cut_piece(self, text: str, start: int, end: int) -> list[tuple[str, str]]:
        piece = text[start:end]
        if not piece.strip():
            return [(piece, "w")] if piece else []
        enc = self.tokenizer.encode(self._model_text(piece))
        ids = np.array([enc.ids], dtype=np.int64)
        mask = np.array([enc.attention_mask], dtype=np.int64)
        types = np.array([enc.type_ids], dtype=np.int64)
        cws_logits, pos_logits = self._infer(ids, mask, types)
        # Outputs cover the tokens between [CLS] and [SEP].
        cws = cws_logits[0].argmax(-1)
        pos = (pos_logits[0] + self._pos_mask).argmax(-1)

        # One unit per distinct token offset (a token can cover several
        # characters, e.g. a run of digits or an unknown symbol).
        units: list[tuple[int, int, int]] = []  # (char start, char end, output index)
        last = None
        for i, (s, e) in enumerate(enc.offsets[1:-1]):
            if s == e or (s, e) == last:
                continue
            units.append((s, e, i))
            last = (s, e)

        # Words: a unit tagged B-W starts a new word (the first always does).
        words: list[tuple[int, int, str]] = []  # (char start, char end, tag)
        for n, (s, e, i) in enumerate(units):
            if n == 0 or cws[i] == self.word_start:
                words.append((s, e, self.pos_labels[pos[i]]))
            else:
                ws, _, tag = words[-1]
                words[-1] = (ws, e, tag)

        # Rebuild an exact partition of the piece: whitespace (and anything
        # the tokenizer skipped) becomes "w" tokens; a word never contains
        # whitespace — if the model joined across a space, split it there.
        out: list[tuple[str, str]] = []
        cursor = 0
        for ws, we, tag in words:
            if ws > cursor:
                out.extend(_gap(piece[cursor:ws]))
            out.extend(_split_whitespace(piece[ws:we], tag))
            cursor = we
        if cursor < len(piece):
            out.extend(_gap(piece[cursor:]))
        return out


def _split_after(text: str, start: int, end: int, breaks: set[str]) -> list[tuple[int, int]]:
    spans = []
    s = start
    for i in range(start, end):
        if text[i] in breaks:
            spans.append((s, i + 1))
            s = i + 1
    if s < end:
        spans.append((s, end))
    return spans


def _pack(text: str, spans: list[tuple[int, int]], count) -> list[tuple[int, int]]:
    """Greedily merges consecutive spans while they still fit the window."""
    out: list[tuple[int, int]] = []
    for s, e in spans:
        if out and count(text[out[-1][0] : e]) <= MAX_TOKENS:
            out[-1] = (out[-1][0], e)
        else:
            out.append((s, e))
    return out


def _gap(chunk: str) -> list[tuple[str, str]]:
    # Characters the tokenizer produced no token for: whitespace, or
    # (rarely) control characters. Keep them, uncoloured.
    return [(chunk, "w")] if chunk else []


def _split_whitespace(word: str, tag: str) -> list[tuple[str, str]]:
    if not any(ch.isspace() for ch in word):
        return [(word, tag)]
    out: list[tuple[str, str]] = []
    buf = ""
    in_space = word[0].isspace()
    for ch in word:
        if ch.isspace() != in_space:
            out.append((buf, "w" if in_space else tag))
            buf, in_space = "", ch.isspace()
        buf += ch
    out.append((buf, "w" if in_space else tag))
    return out


def traditional_to_simplified(cedict_path: str) -> dict[str, str]:
    """Character map traditional → simplified from CC-CEDICT entries whose
    two forms have the same length; a character takes its most frequent
    simplified form across the dictionary, and is left out if that is
    itself."""
    counts: dict[str, Counter] = {}
    try:
        con = sqlite3.connect(f"file:{cedict_path}?mode=ro", uri=True)
        try:
            for simp, trad in con.execute("SELECT simplified, traditional FROM dictionary"):
                if len(simp) != len(trad):
                    continue
                for s, t in zip(simp, trad):
                    # Identity pairs count too: 著 is the traditional form
                    # of 着 but also its own simplified form (著名), and
                    # must stay 著 in simplified text.
                    counts.setdefault(t, Counter())[s] += 1
        finally:
            con.close()
    except sqlite3.Error:
        log.warning("CC-CEDICT not found at %s; traditional text goes to the model unconverted", cedict_path)
        return {}
    mapping = {}
    for t, c in counts.items():
        s = c.most_common(1)[0][0]
        if s != t:
            mapping[t] = s
    return mapping
