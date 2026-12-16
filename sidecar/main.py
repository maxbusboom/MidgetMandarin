"""Midget Mandarin NLP sidecar.

Local-only HTTP service the Tauri app talks to for PDF extraction,
segmentation/POS tagging, dictionary lookups, and Anki export. Runs as a
Tauri sidecar process in production, but can also run standalone (see
PLAN.md §5.4/5.6) while iterating on sidecar code without restarting the
whole app.
"""

import os

import pymupdf
import uvicorn
from fastapi import FastAPI, HTTPException
from pydantic import BaseModel

from anki_export import export_apkg
from pdf_extract import NoTextLayerError, extract_content, render_page
from paper_glossary import extract_glossary
from segmentation import warm_up as warm_up_segmenter
from segmentation import words as segment_words

app = FastAPI(title="Midget Mandarin sidecar")


@app.get("/health")
def health() -> dict:
    return {"status": "ok"}


class ExtractRequest(BaseModel):
    path: str


class PageRequest(BaseModel):
    path: str
    page_number: int
    dpi: int = 150


class GlossaryRequest(BaseModel):
    text: str


class ExportAnkiRequest(BaseModel):
    words: list[dict]
    deck_name: str
    output_path: str


@app.post("/extract")
def extract(req: ExtractRequest) -> dict:
    try:
        return extract_content(req.path)
    except pymupdf.FileNotFoundError:
        raise HTTPException(status_code=404, detail="file not found")
    except NoTextLayerError:
        raise HTTPException(
            status_code=422,
            detail="This PDF has no extractable text layer — OCR isn't supported yet.",
        )
    except pymupdf.FileDataError as e:
        raise HTTPException(status_code=400, detail=f"could not read PDF: {e}")


@app.post("/page")
def page(req: PageRequest) -> dict:
    try:
        return render_page(req.path, req.page_number, req.dpi)
    except pymupdf.FileNotFoundError:
        raise HTTPException(status_code=404, detail="file not found")
    except IndexError as e:
        raise HTTPException(status_code=400, detail=str(e))
    except pymupdf.FileDataError as e:
        raise HTTPException(status_code=400, detail=f"could not read PDF: {e}")


@app.post("/glossary")
def glossary(req: GlossaryRequest) -> dict:
    return {"pairs": extract_glossary(req.text, segment=segment_words)}


@app.post("/export_anki")
def export_anki(req: ExportAnkiRequest) -> dict:
    try:
        export_apkg(req.words, req.deck_name, req.output_path)
    except Exception as e:
        raise HTTPException(status_code=400, detail=f"failed to export Anki deck: {e}")
    return {"status": "ok", "path": req.output_path}


def _exit_when_parent_dies() -> None:
    """Shut down if the Tauri app that spawned us goes away.

    The app kills the sidecar when its main window closes, but a crash or
    force-quit skips that — without this watchdog the orphaned sidecar would
    keep holding the port across launches.
    """
    import threading
    import time

    parent = os.getppid()

    def watch() -> None:
        while True:
            if os.getppid() != parent:
                os._exit(0)
            time.sleep(2)

    threading.Thread(target=watch, daemon=True).start()


def main() -> None:
    if os.environ.get("MIDGET_MANDARIN_EXIT_WITH_PARENT") == "1":
        _exit_when_parent_dies()
    warm_up_segmenter()
    port = int(os.environ.get("MIDGET_MANDARIN_SIDECAR_PORT", "7420"))
    uvicorn.run(app, host="127.0.0.1", port=port, log_level="info")


if __name__ == "__main__":
    main()
