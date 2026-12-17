"""Scores a splitter on a Universal Dependencies Chinese treebank — text
nobody here wrote, used as the held-out check next to hard_cases.py.

    curl -LO https://raw.githubusercontent.com/UniversalDependencies/UD_Chinese-GSDSimp/master/zh_gsdsimp-ud-test.conllu
    sidecar/.venv/bin/python sidecar/tests/ud_benchmark.py zh_gsdsimp-ud-test.conllu [pkuseg|ltp-base|ltp-small]

Reports word F1 (a predicted word is right when both its edges match a gold
word) and, over the words it got right, how often the colour category
matches the treebank's part of speech. UD's word standard is not PKU's (it
splits 2004年 into 2004 / 年, for example), so absolute numbers understate
every splitter; use them to compare splitters with each other.
"""

import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

# UD universal POS → the reader's colour categories.
_UPOS = {
    "NOUN": "n", "PROPN": "n",
    "VERB": "v", "AUX": "v",
    "ADJ": "a",
    "ADV": "d",
    "PRON": "r", "DET": "r",
    "NUM": "m",
    "ADP": "p",
    "CCONJ": "c", "SCONJ": "c",
    "PART": "u",
}


def read_conllu(path: str):
    """→ [(text, [(word, category or None)])]"""
    sentences, text, words = [], None, []
    for line in open(path, encoding="utf-8"):
        line = line.rstrip("\n")
        if line.startswith("# text = "):
            text = line[len("# text = "):]
        elif not line:
            if text is not None and words:
                sentences.append((text, words))
            text, words = None, []
        elif not line.startswith("#"):
            cols = line.split("\t")
            if "-" in cols[0] or "." in cols[0]:
                continue
            upos, xpos = cols[3], cols[4]
            cat = "m" if xpos == "NNB" else _UPOS.get(upos)  # NNB: classifiers
            words.append((cols[1], cat))
    return sentences


def spans(words):
    out, pos = {}, 0
    for w, cat in words:
        if w.strip():
            out[(pos, pos + len(w))] = cat
        pos += len(w)
    return out


def score(segment, sentences):
    tp = n_pred = n_gold = 0
    pos_right = pos_total = 0
    skipped = 0
    for text, gold_words in sentences:
        gold_text = "".join(w for w, _ in gold_words)
        compact = "".join(text.split())
        if compact != gold_text:
            skipped += 1  # text line and tokens disagree; rare
            continue
        tokens = [(t, b) for t, b in segment(compact)]
        pred = spans(tokens)
        gold = spans(gold_words)
        n_pred += len(pred)
        n_gold += len(gold)
        for span, cat in pred.items():
            if span in gold:
                tp += 1
                if gold[span] is not None and cat != "o":
                    pos_total += 1
                    pos_right += cat == gold[span]
    p, r = tp / n_pred, tp / n_gold
    return {
        "sentences": len(sentences) - skipped,
        "word_f1": 2 * p * r / (p + r),
        "precision": p,
        "recall": r,
        "pos_accuracy": pos_right / pos_total if pos_total else 0.0,
    }


def report(label, result):
    print(
        f"{label:28s} word F1 {result['word_f1']:.4f} (P {result['precision']:.4f} R {result['recall']:.4f})"
        f"   POS {result['pos_accuracy']:.4f}   [{result['sentences']} sentences]"
    )


def main(argv):
    path, *names = argv
    import segmentation

    names = names or list(reversed(segmentation.available_backends()))
    sentences = read_conllu(path)
    for name in names:
        if name not in segmentation.available_backends():
            print(f"{name}: not installed")
            continue
        report(name, score(lambda text, n=name: segmentation.tag_tokens(text, n), sentences))


if __name__ == "__main__":
    main(sys.argv[1:])
