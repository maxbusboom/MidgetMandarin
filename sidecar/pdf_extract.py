"""PDF content extraction via PyMuPDF.

Text-layer PDFs only, per PLAN.md's v1 scope — scanned/image-only PDFs raise
NoTextLayerError rather than being silently mishandled. OCR is a separate,
larger scope decision for a later phase.

Extracts text and embedded images interleaved in reading order per page
(rather than one flattened string) so the reflow view can inline figures at
roughly their original position instead of dropping them. Text runs carry
part-of-speech tags (segmentation.py) for noun/verb/adjective highlighting.
"""

import base64

import pymupdf

from segmentation import resolve_backend, tag_tokens


class NoTextLayerError(Exception):
    """The PDF has no extractable text (scanned/image-only)."""


def extract_content(path: str, segmenter: str | None = None) -> dict:
    doc = pymupdf.open(path)
    try:
        pages = []
        flat_text_parts = []
        for page in doc:
            items = []
            for block in page.get_text("dict")["blocks"]:
                if block["type"] == 0:
                    text = "".join(
                        span["text"] for line in block["lines"] for span in line["spans"]
                    )
                    if not text.strip():
                        continue
                    items.append({"type": "text", "tokens": tag_tokens(text, segmenter)})
                    flat_text_parts.append(text)
                elif block["type"] == 1 and block.get("image"):
                    items.append(
                        {
                            "type": "image",
                            "data": base64.b64encode(block["image"]).decode("ascii"),
                            "ext": block.get("ext", "png"),
                            "width": block.get("width"),
                            "height": block.get("height"),
                        }
                    )
            pages.append(items)
        page_count = doc.page_count
    finally:
        doc.close()

    flat_text = "\n\n".join(flat_text_parts)
    if not flat_text.strip():
        raise NoTextLayerError(path)

    # The splitter that ran, so the app knows when a document needs
    # re-splitting after the user picks another one.
    return {"page_count": page_count, "text": flat_text, "blocks": pages, "segmenter": resolve_backend(segmenter)}


def _word_boxes(page, segmenter: str | None = None, overrides: dict | None = None) -> list[dict]:
    """Word-level boxes for click-to-dictionary hit-testing.

    page.get_text("words") only splits on whitespace, which Chinese doesn't
    use — an entire line comes back as "one word". Instead, pull
    per-character boxes from rawdict, segment each text block's exact text
    in one go (the same paragraph-level segmentation Reflow uses, so a
    word's context isn't cut at every line break), and union the
    constituent characters' boxes per token. A token that wraps onto the
    next line becomes one box per line. `overrides` maps a block's text to
    tokens the app already has for it (the user's AI splitter, see
    segmentation.finalize). tag_tokens guarantees a strict
    partition of the input string, so walking it in lockstep with the char
    list always stays aligned.
    """
    boxes = []
    for block in page.get_text("rawdict")["blocks"]:
        if block["type"] != 0:
            continue
        chars = []  # (char, bbox, line number)
        for line_no, line in enumerate(block["lines"]):
            for span in line["spans"]:
                chars.extend((c["c"], c["bbox"], line_no) for c in span["chars"])
        text = "".join(c for c, _, _ in chars)
        if not text.strip():
            continue
        tokens = (overrides or {}).get(text) or tag_tokens(text, segmenter)
        if "".join(t for t, _ in tokens) != text:
            tokens = tag_tokens(text, segmenter)
        idx = 0
        for word, bucket in tokens:
            word_chars = chars[idx : idx + len(word)]
            idx += len(word)
            if not word.strip():
                continue
            # one box per line the word touches
            pieces: list[list] = []
            for ch in word_chars:
                if pieces and pieces[-1][-1][2] == ch[2]:
                    pieces[-1].append(ch)
                else:
                    pieces.append([ch])
            for piece in pieces:
                piece_text = "".join(c for c, _, _ in piece)
                if not piece_text.strip():
                    continue
                boxes.append(
                    {
                        "text": piece_text,
                        "pos": bucket,
                        "x0": min(b[0] for _, b, _ in piece),
                        "y0": min(b[1] for _, b, _ in piece),
                        "x1": max(b[2] for _, b, _ in piece),
                        "y1": max(b[3] for _, b, _ in piece),
                    }
                )
    return boxes


def render_page(
    path: str,
    page_number: int,
    dpi: int = 150,
    segmenter: str | None = None,
    overrides: dict | None = None,
) -> dict:
    """Rasterizes one page plus its word bounding boxes, for the
    original-layout fallback view (figures/equations/columns render exactly
    as in the source PDF since this is just a picture of the real page)."""
    doc = pymupdf.open(path)
    try:
        if page_number < 0 or page_number >= doc.page_count:
            raise IndexError(f"page {page_number} out of range (0..{doc.page_count - 1})")
        page = doc[page_number]
        pix = page.get_pixmap(dpi=dpi)
        scale = dpi / 72.0
        return {
            "image_data": base64.b64encode(pix.tobytes("png")).decode("ascii"),
            "width": pix.width,
            "height": pix.height,
            # boxes are in PDF points (72 dpi); scale to match the rendered
            # pixmap so the frontend can overlay them directly.
            "words": [
                {
                    "text": w["text"],
                    "pos": w["pos"],
                    "x0": w["x0"] * scale,
                    "y0": w["y0"] * scale,
                    "x1": w["x1"] * scale,
                    "y1": w["y1"] * scale,
                }
                for w in _word_boxes(page, segmenter, overrides)
            ],
        }
    finally:
        doc.close()
