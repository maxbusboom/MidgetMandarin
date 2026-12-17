"""Runs the hard segmentation cases (hard_cases.py) against a splitter.

    sidecar/.venv/bin/python sidecar/tests/run_hard_cases.py                 # every splitter installed
    sidecar/.venv/bin/python sidecar/tests/run_hard_cases.py pkuseg          # one splitter
    sidecar/.venv/bin/python sidecar/tests/run_hard_cases.py ltp-base -v     # list every failure

Splitters are segmentation.py's (pkuseg, ltp-base, ltp-small). The checks are
plain functions (check_case) so a splitter outside the app can be scored the
same way.
"""

import sys
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent))

from hard_cases import CASES, Case  # noqa: E402


def _parse_word(spec):
    """→ (span, [alternative token lists], occurrence)."""
    if isinstance(spec, str):
        return spec, [[spec]], 0
    span, *alts = spec
    occurrence = 0
    if alts and isinstance(alts[0], int):
        occurrence, *alts = alts
    alternatives = [[span]] + [a.split("|") for a in alts if a != span]
    return span, alternatives, occurrence


def _find(text: str, span: str, occurrence: int = 0) -> int:
    start = -1
    for _ in range(occurrence + 1):
        start = text.find(span, start + 1)
        if start < 0:
            raise ValueError(f"{span!r} not in {text!r}")
    return start


def check_case(case: Case, tokens: list[list[str]]) -> list[str]:
    """Returns the failed checks (empty = case passed)."""
    failures = []
    joined = "".join(t for t, _ in tokens)
    if joined != case.text:
        return [f"tokens don't rebuild the text: {joined!r}"]

    # token start offset -> (index, token, bucket)
    starts = {}
    pos = 0
    for i, (tok, bucket) in enumerate(tokens):
        starts[pos] = (i, tok, bucket)
        pos += len(tok)

    def tokens_covering(start: int, end: int):
        """Tokens exactly covering [start, end), or None if a token crosses an edge."""
        if start not in starts:
            return None
        out = []
        p = start
        while p < end:
            if p not in starts:
                return None
            _, tok, bucket = starts[p]
            out.append((tok, bucket))
            p += len(tok)
        return out if p == end else None

    for spec in case.words:
        span, alternatives, occurrence = _parse_word(spec)
        start = _find(case.text, span, occurrence)
        got = tokens_covering(start, start + len(span))
        if got is None or [t for t, _ in got] not in alternatives:
            # show what actually covers the span
            shown = []
            p = 0
            for tok, _ in tokens:
                if p < start + len(span) and p + len(tok) > start:
                    shown.append(tok)
                p += len(tok)
            failures.append(f"word {span}: got {'|'.join(shown)}")

    token_set = {t for t, _ in tokens}
    for bad in case.not_words:
        if bad in token_set:
            failures.append(f"not-word {bad} came out as a token")

    for span, allowed in case.pos.items():
        allowed = (allowed,) if isinstance(allowed, str) else tuple(allowed)
        start = _find(case.text, span)
        got = tokens_covering(start, start + len(span))
        if got is None:
            failures.append(f"pos {span}: span isn't on token boundaries")
            continue
        wrong = [f"{t}/{b}" for t, b in got if b not in allowed]
        if wrong:
            failures.append(f"pos {span}: want {'/'.join(allowed)}, got {' '.join(wrong)}")
    return failures


def run(segment, label: str, verbose: bool = False) -> tuple[int, int]:
    by_group = defaultdict(lambda: [0, 0])
    failed_cases = []
    for case in CASES:
        try:
            tokens = segment(case.text)
            failures = check_case(case, tokens)
        except Exception as e:  # a crash is a failure, not the end of the run
            tokens, failures = [], [f"raised {type(e).__name__}: {e}"]
        by_group[case.group][1] += 1
        if failures:
            failed_cases.append((case, tokens, failures))
        else:
            by_group[case.group][0] += 1

    passed = sum(p for p, _ in by_group.values())
    print(f"\n=== {label}: {passed}/{len(CASES)} cases pass")
    for group, (p, n) in by_group.items():
        print(f"  {group:12s} {p:3d}/{n}")
    if verbose:
        for case, tokens, failures in failed_cases:
            shown = " ".join(f"{t}/{b}" for t, b in tokens if t.strip())
            if len(shown) > 160:
                shown = shown[:160] + " …"
            print(f"\n  ✗ {case.id}: {shown}")
            for f in failures:
                print(f"      - {f}")
    return passed, len(CASES)


def _segmentation_backend(name: str):
    import segmentation

    if name not in segmentation.available_backends():
        return None
    return lambda text: segmentation.tag_tokens(text, name)


def main(argv: list[str]) -> int:
    verbose = "-v" in argv
    import segmentation

    names = [a for a in argv if not a.startswith("-")] or list(reversed(segmentation.available_backends()))
    for name in names:
        segment = _segmentation_backend(name)
        if segment is None:
            print(f"\n=== {name}: not available (model not installed)")
            continue
        run(segment, name, verbose)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
