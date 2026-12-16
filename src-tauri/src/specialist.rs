//! Read-only access to the specialist dictionary layer built by
//! data/specialist/build_specialist.py: Wiktionary words/idioms/characters,
//! a narrow Wikidata science term list, Unihan character readings, and
//! punctuation-free forms of punctuated phrases.
//!
//! It sits behind CC-CEDICT (see lookup.rs) and is optional: if the file is
//! missing, lookups simply skip this layer.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{Connection, OpenFlags, OptionalExtension};

pub struct SpecialistDb(pub Mutex<Option<Connection>>);

fn specialist_path(_resource_dir: &Path) -> PathBuf {
    if cfg!(debug_assertions) {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/specialist/specialist.sqlite")
    } else {
        _resource_dir.join("specialist.sqlite")
    }
}

pub fn open(resource_dir: &Path) -> Option<Connection> {
    let path = specialist_path(resource_dir);
    if !path.exists() {
        return None;
    }
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()
}

#[derive(Debug, Clone)]
pub struct SpecEntry {
    pub simplified: String,
    pub traditional: String,
    pub pinyin: String,
    pub definitions: Vec<String>,
    /// "wiktionary" | "wikidata"
    pub source: String,
    /// "word" | "idiom" | "proverb" | "phrase" | "char" | "name" | "term"
    pub kind: String,
    pub literal: String,
    pub origin: String,
}

fn row_to_entry(r: &rusqlite::Row) -> rusqlite::Result<SpecEntry> {
    let defs: String = r.get(3)?;
    Ok(SpecEntry {
        simplified: r.get(0)?,
        traditional: r.get(1)?,
        pinyin: r.get(2)?,
        definitions: serde_json::from_str(&defs).unwrap_or_else(|_| vec![defs]),
        source: r.get(4)?,
        kind: r.get(5)?,
        literal: r.get(6)?,
        origin: r.get(7)?,
    })
}

const COLUMNS: &str = "simplified, traditional, pinyin, definitions, source, kind, literal, origin";

/// Entries for `word` in either script, Wiktionary before Wikidata.
pub fn lookup(conn: &Connection, word: &str) -> rusqlite::Result<Vec<SpecEntry>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM entries WHERE simplified = ?1 OR traditional = ?1 ORDER BY id"
    ))?;
    let rows = stmt.query_map([word], row_to_entry)?;
    rows.collect()
}

pub fn exists(conn: &Connection, word: &str) -> rusqlite::Result<bool> {
    conn.prepare_cached("SELECT 1 FROM entries WHERE simplified = ?1 OR traditional = ?1 LIMIT 1")?
        .exists([word])
}

/// Wiktionary's entry for a single character, by its exact (usually
/// traditional) form — 髮 "hair" rather than 發 "send" for simplified 发.
pub fn char_entry(conn: &Connection, ch: &str) -> rusqlite::Result<Option<SpecEntry>> {
    conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM entries WHERE traditional = ?1 AND kind = 'char' ORDER BY id LIMIT 1"
    ))?
    .query_row([ch], row_to_entry)
    .optional()
}

/// Headwords whose punctuation-free form is `norm` (玉不琢不成器 →
/// 玉不琢，不成器), as (simplified, traditional) pairs.
pub fn phrases(conn: &Connection, norm: &str) -> rusqlite::Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare_cached("SELECT DISTINCT simplified, traditional FROM phrases WHERE norm = ?1")?;
    let rows = stmt.query_map([norm], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect()
}

/// Unihan's (pinyin, definition) for one character.
pub fn unihan(conn: &Connection, ch: &str) -> rusqlite::Result<Option<(String, String)>> {
    conn.prepare_cached("SELECT pinyin, definition FROM chars WHERE char = ?1")?
        .query_row([ch], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
}
