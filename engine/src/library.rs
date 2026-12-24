//! Library grid + PDF import: copy a PDF into the app-data library folder,
//! extract its content via the sidecar, and persist metadata + the extracted
//! content in the `library` table. Choosing the file (a dialog, a drop, an
//! upload) is the shell's job.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rusqlite::Connection;
use serde::Serialize;
use ts_rs::TS;

use crate::ai;
use crate::cedict;
use crate::glossary;
use crate::sidecar;
use crate::specialist;
use crate::splitter;
use crate::Engine;

#[derive(Serialize, TS)]
pub struct LibraryEntry {
    id: i64,
    filename: String,
    title: String,
    added_at: String,
    page_count: Option<i64>,
    #[ts(type = "\"simplified\" | \"traditional\"")]
    character_set: String,
}

#[derive(Serialize, TS)]
pub struct DocumentText {
    title: String,
    #[ts(type = "\"simplified\" | \"traditional\"")]
    character_set: String,
    page_count: Option<i64>,
    extracted_text: String,
    /// Per-page interleaved text/image blocks for the reflow view — opaque
    /// JSON parsed straight from what's stored (see sidecar::ExtractResult).
    /// The interface knows its shape (Reader.tsx), so it's `unknown` here.
    #[ts(type = "unknown")]
    content_blocks: serde_json::Value,
    /// Paragraphs the AI splitter is still working on (Settings → Word
    /// splitter → your AI model); 0 otherwise. Progress arrives as
    /// `ai-split-progress` events.
    ai_split_pending: usize,
}

impl Engine {
    fn library_dir(&self) -> PathBuf {
        self.data_dir.join("library")
    }

    fn thumbnail_path(&self, filename: &str) -> PathBuf {
        self.library_dir().join("thumbnails").join(format!("{filename}.b64"))
    }
}

fn row_to_entry(row: &rusqlite::Row) -> rusqlite::Result<LibraryEntry> {
    Ok(LibraryEntry {
        id: row.get(0)?,
        filename: row.get(1)?,
        title: row.get(2)?,
        added_at: row.get(3)?,
        page_count: row.get(4)?,
        character_set: row.get(5)?,
    })
}

const ENTRY_COLUMNS: &str = "id, filename, title, added_at, page_count, character_set";

#[derive(Serialize, TS)]
pub struct ImportOutcome {
    imported: Vec<LibraryEntry>,
    errors: Vec<String>,
}

impl Engine {
    /// Imports PDFs by path (dropped onto the window). Each file is imported
    /// on its own, so one bad file doesn't stop the rest; non-PDFs are
    /// reported, not read.
    pub async fn import_pdf_paths(&self, paths: Vec<String>) -> Result<ImportOutcome, String> {
        let mut outcome = ImportOutcome { imported: Vec::new(), errors: Vec::new() };
        for raw in paths {
            let path = PathBuf::from(&raw);
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(raw.clone());
            let is_pdf = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
            if !is_pdf {
                outcome.errors.push(format!("{name}: not a PDF"));
                continue;
            }
            match self.import_pdf(&path).await {
                Ok(entry) => outcome.imported.push(entry),
                Err(e) => outcome.errors.push(format!("{name}: {e}")),
            }
        }
        Ok(outcome)
    }

    /// Imports one PDF, titled after its file name.
    pub async fn import_pdf(&self, source_path: &Path) -> Result<LibraryEntry, String> {
        let title = source_path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".to_string());

        let dir = self.library_dir();
        // The sidecar HTTP call below is awaited with no DB connection/guard
        // alive across it — rusqlite::Connection isn't Send, and the shells'
        // async commands require their whole future to be Send, so nothing
        // that touches `conn` can straddle an `.await`.
        let segmenter = {
            let conn = self.db.lock().unwrap();
            splitter::local_request(splitter::read_choice(&conn).as_deref())
        };
        let (stored_filename, result) = copy_and_extract(&dir, source_path, segmenter.as_deref()).await?;

        let conn = self.db.lock().unwrap();
        insert_entry(&conn, &stored_filename, &title, &result)
    }
}

/// Copies `source_path` into `library_dir` and extracts its content via the
/// sidecar — the part of `import_pdf` that doesn't need an Engine, so it's
/// testable on its own.
async fn copy_and_extract(
    library_dir: &Path,
    source_path: &Path,
    segmenter: Option<&str>,
) -> Result<(String, sidecar::ExtractResult), String> {
    std::fs::create_dir_all(library_dir).map_err(|e| e.to_string())?;
    let stored_filename = format!("{}.pdf", uuid::Uuid::new_v4());
    let stored_path = library_dir.join(&stored_filename);
    std::fs::copy(source_path, &stored_path).map_err(|e| e.to_string())?;

    match sidecar::extract_content(&stored_path, segmenter).await {
        Ok(result) => Ok((stored_filename, result)),
        Err(err) => {
            let _ = std::fs::remove_file(&stored_path);
            Err(err)
        }
    }
}

fn insert_entry(
    conn: &Connection,
    filename: &str,
    title: &str,
    result: &sidecar::ExtractResult,
) -> Result<LibraryEntry, String> {
    conn.execute(
        "INSERT INTO library (filename, title, page_count, extracted_text, content_blocks, segmenter) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![
            filename,
            title,
            result.page_count,
            result.text,
            result.blocks.to_string(),
            result.segmenter
        ],
    )
    .map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();

    conn.query_row(
        &format!("SELECT {ENTRY_COLUMNS} FROM library WHERE id = ?1"),
        [id],
        row_to_entry,
    )
    .map_err(|e| e.to_string())
}

impl Engine {
    pub fn list_library(&self) -> Result<Vec<LibraryEntry>, String> {
        let conn = self.db.lock().unwrap();
        let mut stmt = conn
            .prepare(&format!("SELECT {ENTRY_COLUMNS} FROM library ORDER BY added_at DESC"))
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], row_to_entry).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }
}

type DocumentRow = (String, String, Option<i64>, String, Option<String>, String, Option<String>);

fn fetch_document_row(conn: &Connection, id: i64) -> Result<DocumentRow, String> {
    conn.query_row(
        "SELECT title, character_set, page_count, extracted_text, content_blocks, filename, segmenter \
         FROM library WHERE id = ?1",
        [id],
        |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
            ))
        },
    )
    .map_err(|e| e.to_string())
}

fn persist_backfill(conn: &Connection, id: i64, result: &sidecar::ExtractResult) -> Result<(), String> {
    conn.execute(
        "UPDATE library SET extracted_text = ?1, content_blocks = ?2, page_count = ?3, segmenter = ?4 WHERE id = ?5",
        rusqlite::params![result.text, result.blocks.to_string(), result.page_count, result.segmenter, id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

impl Engine {
    pub async fn get_document(self: &Arc<Self>, id: i64) -> Result<DocumentText, String> {
        let (title, character_set, page_count, extracted_text, blocks_text, filename, stored_segmenter, choice) = {
            let conn = self.db.lock().unwrap();
            let row = fetch_document_row(&conn, id)?;
            let choice = splitter::read_choice(&conn);
            (row.0, row.1, row.2, row.3, row.4, row.5, row.6, choice)
        };

        // Re-split when the user has picked another local splitter since this
        // was stored (or it predates the choice). Skipped if the sidecar can't
        // say what's installed — the stored split is still usable.
        let wanted = match sidecar::segmenters().await {
            Ok((installed, default)) => Some(splitter::resolve_local(choice.as_deref(), &installed, &default)),
            Err(_) => None,
        };
        let stale = blocks_text.is_none() || wanted.as_ref().is_some_and(|w| stored_segmenter.as_ref() != Some(w));

        let mut doc = if !stale {
            let content_blocks = serde_json::from_str(blocks_text.as_deref().unwrap_or("null")).unwrap_or(serde_json::Value::Null);
            DocumentText { title, character_set, page_count, extracted_text, content_blocks, ai_split_pending: 0 }
        } else {
            // Imported before content_blocks existed (Phase 1), or split with
            // another splitter — re-extract from the still-stored PDF, then
            // persist so this doesn't repeat on every open.
            let path = self.library_dir().join(&filename);
            let result = sidecar::extract_content(&path, wanted.as_deref()).await?;
            {
                let conn = self.db.lock().unwrap();
                persist_backfill(&conn, id, &result)?;
            }
            DocumentText {
                title,
                character_set,
                page_count: Some(result.page_count),
                extracted_text: result.text,
                content_blocks: result.blocks,
                ai_split_pending: 0,
            }
        };

        // The AI splitter: use what's been split already, and start a background
        // job for the rest (needs AI turned on and a key; otherwise the local
        // split stands).
        if choice.as_deref() == Some("llm") {
            let missing = {
                let conn = self.db.lock().unwrap();
                let model_key = ai::current_model_key(&conn);
                splitter::apply_cached(&conn, &mut doc.content_blocks, &model_key)
            };
            if !missing.is_empty() {
                // Reading the key can wait on a keychain prompt: not under the lock.
                if let Ok(cfg) = self.ai_config().await {
                    doc.ai_split_pending = missing.len();
                    splitter::spawn_ai_split(Arc::clone(self), id, missing, cfg);
                }
            }
        }

        // First open (also covers documents imported before glossaries existed):
        // pull out the English the author gave for terms. Best-effort — a failure
        // here shouldn't stop the document opening, and it's retried next time.
        let needs_glossary: bool = {
            let conn = self.db.lock().unwrap();
            conn.query_row("SELECT glossary_extracted = 0 FROM library WHERE id = ?1", [id], |r| r.get(0))
                .unwrap_or(false)
        };
        if needs_glossary {
            if let Ok(pairs) = sidecar::extract_glossary(&doc.extracted_text).await {
                let chosen: Vec<(String, String, String)> = {
                    let cedict_conn = self.cedict.lock().unwrap();
                    let spec_conn = self.specialist.lock().unwrap();
                    let known = |w: &str| {
                        cedict_conn.as_ref().is_some_and(|c| cedict::exists(c, w).unwrap_or(false))
                            || spec_conn.as_ref().is_some_and(|c| specialist::exists(c, w).unwrap_or(false))
                    };
                    pairs.iter().map(|p| (glossary::pick_term(p, &known), p.english.clone(), p.context.clone())).collect()
                };
                let mut conn = self.db.lock().unwrap();
                glossary::save_paper_glossary(&mut conn, id, &chosen).map_err(|e| e.to_string())?;
            }
        }

        Ok(doc)
    }
}

fn delete_row_and_get_filename(conn: &Connection, id: i64) -> Result<String, String> {
    let filename: String = conn
        .query_row("SELECT filename FROM library WHERE id = ?1", [id], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM library WHERE id = ?1", [id])
        .map_err(|e| e.to_string())?;
    Ok(filename)
}

impl Engine {
    pub fn delete_document(&self, id: i64) -> Result<(), String> {
        let filename = {
            let conn = self.db.lock().unwrap();
            delete_row_and_get_filename(&conn, id)?
        };
        let _ = std::fs::remove_file(self.thumbnail_path(&filename));
        let _ = std::fs::remove_file(self.library_dir().join(filename));
        Ok(())
    }


    /// A small render of a document's first page for its library cover, as
    /// base64 PNG. Rendered once by the sidecar, then cached next to the PDF.
    pub async fn get_thumbnail(&self, id: i64) -> Result<String, String> {
        let filename = {
            let conn = self.db.lock().unwrap();
            conn.query_row("SELECT filename FROM library WHERE id = ?1", [id], |row| {
                row.get::<_, String>(0)
            })
            .map_err(|e| e.to_string())?
        };
        let cache = self.thumbnail_path(&filename);
        if let Ok(cached) = std::fs::read_to_string(&cache) {
            return Ok(cached);
        }
        let page = sidecar::render_page(&self.library_dir().join(&filename), 0, 60, None, None).await?;
        let image = page
            .get("image_data")
            .and_then(|v| v.as_str())
            .ok_or("page render returned no image")?
            .to_string();
        if let Some(dir) = cache.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&cache, &image);
        Ok(image)
    }

    pub async fn get_page_image(&self, id: i64, page_number: i64) -> Result<serde_json::Value, String> {
        let (filename, segmenter, overrides) = {
            let conn = self.db.lock().unwrap();
            let (filename, blocks): (String, Option<String>) = conn
                .query_row("SELECT filename, content_blocks FROM library WHERE id = ?1", [id], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })
                .map_err(|e| e.to_string())?;
            let choice = splitter::read_choice(&conn);
            // AI splits for this page's paragraphs, keyed by their text, so the
            // clickable words match the Reflow view.
            let overrides = (choice.as_deref() == Some("llm")).then(|| {
                let blocks = blocks.and_then(|b| serde_json::from_str(&b).ok()).unwrap_or(serde_json::Value::Null);
                splitter::page_overrides(&conn, &blocks, page_number.max(0) as usize, &ai::current_model_key(&conn))
            });
            (filename, splitter::local_request(choice.as_deref()), overrides)
        };
        let path = self.library_dir().join(filename);
        sidecar::render_page(&path, page_number, 150, segmenter.as_deref(), overrides).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the real sidecar over HTTP, same as production — requires
    // `sidecar/main.py` already running on 127.0.0.1:7420 (see PLAN.md §5.6).
    #[tokio::test]
    async fn import_extracts_text_and_round_trips_through_sqlite() {
        let tmp = std::env::temp_dir().join(format!("mm-test-{}", uuid::Uuid::new_v4()));
        let pdf_path = tmp.join("source.pdf");
        std::fs::create_dir_all(&tmp).unwrap();

        let doc = pymupdf_test_pdf("你好，世界！中文測試");
        std::fs::write(&pdf_path, doc).unwrap();

        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("../migrations/schema.sql")).unwrap();

        let (filename, result) = copy_and_extract(&tmp.join("library"), &pdf_path, Some("pkuseg"))
            .await
            .expect("import should succeed against a text-layer PDF");
        let entry = insert_entry(&conn, &filename, "Test Doc", &result).unwrap();

        assert_eq!(entry.title, "Test Doc");
        assert_eq!(entry.page_count, Some(1));
        assert!(result.blocks.is_array());
        assert_eq!(result.segmenter, "pkuseg");

        let fetched = conn
            .query_row(
                "SELECT extracted_text FROM library WHERE id = ?1",
                [entry.id],
                |row| row.get::<_, String>(0),
            )
            .unwrap();
        assert!(fetched.contains("你好"));

        std::fs::remove_dir_all(&tmp).ok();
    }

    #[tokio::test]
    async fn get_document_backfills_content_blocks_for_legacy_rows() {
        let tmp = std::env::temp_dir().join(format!("mm-test-{}", uuid::Uuid::new_v4()));
        let pdf_path = tmp.join("source.pdf");
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(&pdf_path, pymupdf_test_pdf("你好，世界！")).unwrap();

        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("../migrations/schema.sql")).unwrap();

        let library_dir = tmp.join("library");
        let (filename, result) = copy_and_extract(&library_dir, &pdf_path, None).await.unwrap();
        let entry = insert_entry(&conn, &filename, "Legacy Doc", &result).unwrap();
        // Simulate a Phase-1-era row: text present, content_blocks never populated.
        conn.execute("UPDATE library SET content_blocks = NULL, segmenter = NULL WHERE id = ?1", [entry.id])
            .unwrap();

        let (title, character_set, _page_count, extracted_text, blocks_text, filename, segmenter) =
            fetch_document_row(&conn, entry.id).unwrap();
        assert!(blocks_text.is_none(), "row should start with no content_blocks");
        assert!(segmenter.is_none());

        let path = library_dir.join(&filename);
        let result = sidecar::extract_content(&path, None).await.unwrap();
        persist_backfill(&conn, entry.id, &result).unwrap();

        let (_, _, _, _, blocks_after, _, segmenter_after) = fetch_document_row(&conn, entry.id).unwrap();
        assert_eq!(segmenter_after, Some(result.segmenter.clone()));
        assert!(blocks_after.is_some(), "backfill should have populated content_blocks");
        assert!(serde_json::from_str::<serde_json::Value>(&blocks_after.unwrap()).unwrap().is_array());
        assert_eq!(title, "Legacy Doc");
        assert_eq!(character_set, "simplified");
        assert!(extracted_text.contains("你好"));

        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn delete_document_removes_row_and_file() {
        let tmp = std::env::temp_dir().join(format!("mm-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let pdf_path = tmp.join("stored.pdf");
        std::fs::write(&pdf_path, b"fake pdf bytes").unwrap();

        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("../migrations/schema.sql")).unwrap();
        let result = sidecar::ExtractResult {
            page_count: 1,
            text: "text".into(),
            blocks: serde_json::json!([]),
            segmenter: "pkuseg".into(),
        };
        let entry = insert_entry(&conn, "stored.pdf", "To Delete", &result).unwrap();

        let filename = delete_row_and_get_filename(&conn, entry.id).unwrap();
        std::fs::remove_file(tmp.join(&filename)).unwrap();

        let remaining: i64 = conn.query_row("SELECT COUNT(*) FROM library", [], |r| r.get(0)).unwrap();
        assert_eq!(remaining, 0);
        assert!(!pdf_path.exists());

        std::fs::remove_dir_all(&tmp).ok();
    }

    /// Builds a minimal single-page PDF with real CJK text via the sidecar's
    /// own pymupdf-equivalent — shells out to Python since the Rust side has
    /// no PDF-writing capability of its own (it only ever reads PDFs via the
    /// sidecar).
    fn pymupdf_test_pdf(text: &str) -> Vec<u8> {
        let out = std::env::temp_dir().join(format!("mm-test-src-{}.pdf", uuid::Uuid::new_v4()));
        let script = format!(
            "import pymupdf; d = pymupdf.open(); p = d.new_page(); \
             p.insert_font(fontname='china-s'); p.insert_text((72, 72), '{text}', fontname='china-s'); \
             d.save('{out}')",
            out = out.display()
        );
        let status = std::process::Command::new(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../sidecar/.venv/bin/python"),
        )
        .arg("-c")
        .arg(&script)
        .status()
        .expect("failed to run python to build test fixture PDF");
        assert!(status.success());
        let bytes = std::fs::read(&out).unwrap();
        std::fs::remove_file(&out).ok();
        bytes
    }
}
