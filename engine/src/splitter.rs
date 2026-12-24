//! Settings → Word splitter: which splitter divides a document's text into
//! words (and so decides the colours and what a click looks up).
//!
//! - "pkuseg", "ltp-base", "ltp-small": run locally in the sidecar
//!   (segmentation.py). A model that isn't installed falls back to the best
//!   one that is. A document's stored tokens remember which one made them
//!   (library.segmenter) and are re-split on open after the user switches.
//! - "llm": the user's own AI model (ai.rs). The document is first split
//!   locally with the best installed splitter, then refined in the
//!   background, paragraph by paragraph; results are checked by the sidecar
//!   (they must rebuild the text exactly) and cached in `ai_splits`, so each
//!   paragraph is only ever sent once per model.

use std::collections::HashSet;
use std::sync::{Arc, LazyLock, Mutex};

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use ts_rs::TS;

use crate::ai::{self, AiConfig};
use crate::{sidecar, Engine};

const SETTINGS_KEY: &str = "splitter";
pub const CHOICES: [&str; 4] = ["ltp-base", "ltp-small", "pkuseg", "llm"];

/// Pieces sent to the AI model: whole sentences, cut further only past this.
const MAX_PIECE_CHARS: usize = 300;
/// Characters per request, and requests in flight at once.
const MAX_BATCH_CHARS: usize = 1200;
const CONCURRENT_REQUESTS: usize = 3;

pub fn read_choice(conn: &Connection) -> Option<String> {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", [SETTINGS_KEY], |row| row.get(0))
        .optional()
        .ok()
        .flatten()
}

fn write_choice(conn: &Connection, choice: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![SETTINGS_KEY, choice],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// The local splitter to ask the sidecar for: the choice itself, or None
/// (best installed) for the AI option, which builds on a local split.
pub fn local_request(choice: Option<&str>) -> Option<String> {
    choice.filter(|c| *c != "llm").map(str::to_string)
}

/// The local splitter that will actually run, as the sidecar resolves it.
pub fn resolve_local(choice: Option<&str>, installed: &[String], default: &str) -> String {
    match local_request(choice) {
        Some(c) if installed.contains(&c) => c,
        _ => default.to_string(),
    }
}

#[derive(Serialize, TS)]
pub struct SplitterOptions {
    #[ts(type = "\"ltp-base\" | \"ltp-small\" | \"pkuseg\" | \"llm\"")]
    choice: String,
    /// Local splitters installed, best first.
    installed: Vec<String>,
    ai_enabled: bool,
    ai_has_key: bool,
    ai_provider: String,
    ai_model: String,
}

impl Engine {
    pub async fn get_splitter_options(&self) -> Result<SplitterOptions, String> {
        let (installed, default) = sidecar::segmenters()
            .await
            .unwrap_or_else(|_| (vec!["pkuseg".to_string()], "pkuseg".to_string()));
        // Reading the key can wait on a keychain prompt: not under the lock.
        let (ai_enabled, ai_has_key, ai_provider, ai_model) = self.ai_status().await;
        let conn = self.db.lock().unwrap();
        Ok(SplitterOptions {
            choice: read_choice(&conn).unwrap_or(default),
            installed,
            ai_enabled,
            ai_has_key,
            ai_provider,
            ai_model,
        })
    }

    pub fn set_splitter(&self, choice: String) -> Result<(), String> {
        if !CHOICES.contains(&choice.as_str()) {
            return Err(format!("unknown splitter: {choice}"));
        }
        {
            let conn = self.db.lock().unwrap();
            write_choice(&conn, &choice)?;
        }
        // Open readers re-fetch their document, which re-splits it.
        self.emit("splitter-changed", &choice);
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// AI splits: cache

fn cached_tokens(conn: &Connection, text: &str, model_key: &str) -> Option<serde_json::Value> {
    conn.query_row(
        "SELECT tokens FROM ai_splits WHERE text = ?1 AND model_key = ?2",
        rusqlite::params![text, model_key],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .and_then(|s| serde_json::from_str(&s).ok())
}

fn store_tokens(conn: &Connection, text: &str, model_key: &str, tokens: &serde_json::Value) -> Result<(), String> {
    conn.execute(
        "INSERT OR REPLACE INTO ai_splits (text, model_key, tokens) VALUES (?1, ?2, ?3)",
        rusqlite::params![text, model_key, tokens.to_string()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn item_text(item: &serde_json::Value) -> Option<String> {
    if item["type"] != "text" {
        return None;
    }
    let tokens = item["tokens"].as_array()?;
    Some(tokens.iter().filter_map(|t| t[0].as_str()).collect())
}

/// Replaces each text block's tokens with the cached AI split where there is
/// one; returns the texts still without one (each once, in reading order).
pub fn apply_cached(conn: &Connection, blocks: &mut serde_json::Value, model_key: &str) -> Vec<String> {
    let mut missing = Vec::new();
    let mut seen = HashSet::new();
    let Some(pages) = blocks.as_array_mut() else {
        return missing;
    };
    for page in pages {
        let Some(items) = page.as_array_mut() else { continue };
        for item in items {
            let Some(text) = item_text(item) else { continue };
            if text.trim().is_empty() {
                continue;
            }
            match cached_tokens(conn, &text, model_key) {
                Some(tokens) => item["tokens"] = tokens,
                None => {
                    if seen.insert(text.clone()) {
                        missing.push(text);
                    }
                }
            }
        }
    }
    missing
}

/// Block text → cached AI tokens for one page, for the sidecar's word boxes.
pub fn page_overrides(conn: &Connection, blocks: &serde_json::Value, page: usize, model_key: &str) -> serde_json::Value {
    let mut out = serde_json::Map::new();
    if let Some(items) = blocks.get(page).and_then(|p| p.as_array()) {
        for item in items {
            if let Some(text) = item_text(item) {
                if let Some(tokens) = cached_tokens(conn, &text, model_key) {
                    out.insert(text, tokens);
                }
            }
        }
    }
    serde_json::Value::Object(out)
}

// ---------------------------------------------------------------------------
// AI splits: background job

static RUNNING: LazyLock<Mutex<HashSet<i64>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

#[derive(Serialize, Clone)]
struct Progress {
    doc_id: i64,
    done: usize,
    total: usize,
}

#[derive(Serialize, Clone)]
struct Finished {
    doc_id: i64,
    failed: usize,
    error: Option<String>,
}

/// Starts splitting `texts` with the AI model unless a job for this
/// document is already running. Emits `ai-split-progress` per paragraph and
/// `ai-split-finished` at the end. Must be called from within a Tokio
/// runtime (both shells' async commands are).
pub fn spawn_ai_split(engine: Arc<Engine>, doc_id: i64, texts: Vec<String>, cfg: AiConfig) {
    if texts.is_empty() || !RUNNING.lock().unwrap().insert(doc_id) {
        return;
    }
    tokio::spawn(async move {
        let result = run_ai_split(&engine, doc_id, texts, Arc::new(cfg)).await;
        RUNNING.lock().unwrap().remove(&doc_id);
        let (failed, error) = match result {
            Ok(failed) => (failed, None),
            Err(e) => (0, Some(e)),
        };
        engine.emit("ai-split-finished", Finished { doc_id, failed, error });
    });
}

/// Sentence-sized pieces of `text`, never longer than MAX_PIECE_CHARS.
fn pieces_of(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut len = 0;
    for ch in text.chars() {
        cur.push(ch);
        len += 1;
        if "。！？；!?;\n".contains(ch) || len >= MAX_PIECE_CHARS {
            out.push(std::mem::take(&mut cur));
            len = 0;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    // Whitespace-only pieces carry no words.
    out.into_iter().filter(|p| !p.trim().is_empty()).collect()
}

async fn split_batch(cfg: &AiConfig, pieces: &[String]) -> Result<Vec<Option<Vec<(String, String)>>>, String> {
    let mut results = ai::split_pieces(cfg, pieces).await?;
    // One retry each, alone, for pieces whose words didn't check out.
    for (i, result) in results.iter_mut().enumerate() {
        if result.is_none() {
            *result = ai::split_pieces(cfg, std::slice::from_ref(&pieces[i])).await?.pop().flatten();
        }
    }
    Ok(results)
}

/// Returns how many paragraphs couldn't be split (they keep the local split).
async fn run_ai_split(engine: &Engine, doc_id: i64, texts: Vec<String>, cfg: Arc<AiConfig>) -> Result<usize, String> {
    let model_key = cfg.model_key();
    // piece list: (paragraph index, piece)
    let mut pieces: Vec<(usize, String)> = Vec::new();
    for (p, text) in texts.iter().enumerate() {
        pieces.extend(pieces_of(text).into_iter().map(|piece| (p, piece)));
    }
    let mut remaining: Vec<usize> = vec![0; texts.len()];
    for (p, _) in &pieces {
        remaining[*p] += 1;
    }
    let mut results: Vec<Option<Vec<(String, String)>>> = vec![None; pieces.len()];

    // Batches of consecutive piece indices.
    let mut batches: Vec<Vec<usize>> = Vec::new();
    let mut size = 0;
    for (i, (_, piece)) in pieces.iter().enumerate() {
        let n = piece.chars().count();
        match batches.last_mut() {
            Some(batch) if size + n <= MAX_BATCH_CHARS => {
                batch.push(i);
                size += n;
            }
            _ => {
                batches.push(vec![i]);
                size = n;
            }
        }
    }

    let total = texts.len();
    let mut done = texts.iter().enumerate().filter(|(p, _)| remaining[*p] == 0).count();
    let mut failed = 0;
    let mut finished_paragraphs: Vec<usize> = Vec::new();
    engine.emit("ai-split-progress", Progress { doc_id, done, total });

    let mut queue = batches.into_iter();
    let mut running = tokio::task::JoinSet::new();
    loop {
        while running.len() < CONCURRENT_REQUESTS {
            let Some(batch) = queue.next() else { break };
            let cfg = Arc::clone(&cfg);
            let batch_pieces: Vec<String> = batch.iter().map(|&i| pieces[i].1.clone()).collect();
            running.spawn(async move { (batch.clone(), split_batch(&cfg, &batch_pieces).await) });
        }
        let Some(joined) = running.join_next().await else { break };
        let (batch, outcome) = joined.map_err(|e| e.to_string())?;
        let outcome = match outcome {
            Ok(o) => o,
            Err(e) => {
                running.abort_all();
                return Err(e);
            }
        };
        for (&i, result) in batch.iter().zip(outcome) {
            results[i] = result;
            let p = pieces[i].0;
            remaining[p] -= 1;
            if remaining[p] == 0 {
                finished_paragraphs.push(p);
            }
        }

        // Check and cache every paragraph whose pieces are all back.
        for p in finished_paragraphs.drain(..) {
            let parts: Option<Vec<(String, String)>> = pieces
                .iter()
                .enumerate()
                .filter(|(_, (q, _))| *q == p)
                .map(|(i, _)| results[i].clone())
                .collect::<Option<Vec<_>>>()
                .map(|lists| lists.into_iter().flatten().collect());
            let tokens = match parts {
                Some(pairs) => sidecar::finalize(&texts[p], &pairs).await.ok(),
                None => None,
            };
            match tokens {
                Some(tokens) => {
                    let conn = engine.db.lock().unwrap();
                    store_tokens(&conn, &texts[p], &model_key, &tokens)?;
                }
                None => failed += 1,
            }
            done += 1;
            engine.emit("ai-split-progress", Progress { doc_id, done, total });
        }
    }
    Ok(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("../migrations/schema.sql")).unwrap();
        conn
    }

    #[test]
    fn choice_round_trips_and_resolves() {
        let conn = test_db();
        assert_eq!(read_choice(&conn), None);
        write_choice(&conn, "llm").unwrap();
        assert_eq!(read_choice(&conn).as_deref(), Some("llm"));
        let installed = vec!["ltp-small".to_string(), "pkuseg".to_string()];
        assert_eq!(resolve_local(Some("llm"), &installed, "ltp-small"), "ltp-small");
        assert_eq!(resolve_local(Some("ltp-base"), &installed, "ltp-small"), "ltp-small");
        assert_eq!(resolve_local(Some("pkuseg"), &installed, "ltp-small"), "pkuseg");
    }

    #[test]
    fn cached_splits_replace_tokens_and_missing_texts_are_listed_once() {
        let conn = test_db();
        let mut blocks = serde_json::json!([
            [{"type": "text", "tokens": [["他从", "n"], ["小学", "n"]]}, {"type": "image"}],
            [{"type": "text", "tokens": [["门把手", "n"]]}, {"type": "text", "tokens": [["门把手", "n"]]}]
        ]);
        let better = serde_json::json!([["他", "r"], ["从小", "d"], ["学", "v"]]);
        store_tokens(&conn, "他从小学", "anthropic:m", &better).unwrap();
        let missing = apply_cached(&conn, &mut blocks, "anthropic:m");
        assert_eq!(blocks[0][0]["tokens"], better);
        assert_eq!(missing, vec!["门把手".to_string()]);
        // another model's cache doesn't apply
        let mut again = serde_json::json!([[{"type": "text", "tokens": [["他从", "n"], ["小学", "n"]]}]]);
        assert_eq!(apply_cached(&conn, &mut again, "openai:x").len(), 1);
        assert_eq!(page_overrides(&conn, &blocks, 0, "anthropic:m")["他从小学"], better);
    }

    #[test]
    fn pieces_are_sentences_and_capped() {
        let p = pieces_of("第一句。第二句！  \n");
        assert_eq!(p, vec!["第一句。", "第二句！", "  \n"].into_iter().filter(|s| !s.trim().is_empty()).collect::<Vec<_>>());
        let long: String = "字".repeat(MAX_PIECE_CHARS + 5);
        let p = pieces_of(&long);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].chars().count(), MAX_PIECE_CHARS);
    }
}
