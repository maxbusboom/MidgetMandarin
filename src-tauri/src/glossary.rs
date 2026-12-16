//! The two glossaries that outrank every dictionary in a lookup:
//!
//! - paper glossary: English the document's author gave for a term, e.g.
//!   线粒体自噬(mitophagy), extracted by the sidecar the first time a
//!   document is opened (library::get_document);
//! - user glossary: corrections saved with "Fix translation" in the popup.
//!
//! Both live in the app's own database (migrations/schema.sql).

use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use tauri::State;

use crate::AppDb;

pub fn paper_term(conn: &Connection, doc_id: i64, term: &str) -> rusqlite::Result<Option<String>> {
    conn.prepare_cached("SELECT english FROM paper_glossary WHERE document_id = ?1 AND term = ?2")?
        .query_row(params![doc_id, term], |r| r.get(0))
        .optional()
}

/// (pinyin, english) the user saved for `term`.
pub fn user_correction(conn: &Connection, term: &str) -> rusqlite::Result<Option<(String, String)>> {
    conn.prepare_cached("SELECT pinyin, english FROM user_glossary WHERE term = ?1")?
        .query_row([term], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
}

/// One pair from the sidecar's /glossary endpoint. `candidates` are possible
/// term boundaries, shortest first; the caller picks one (see pick_term).
#[derive(Debug, Deserialize)]
pub struct ExtractedPair {
    pub term: String,
    pub candidates: Vec<String>,
    pub english: String,
    #[serde(default)]
    pub context: String,
}

/// The author glossed "...本研究发现线粒体自噬(mitophagy)": which suffix of
/// the preceding run is the term? Prefer the longest candidate a dictionary
/// knows; otherwise the sidecar's default (longest that didn't cross a
/// function word).
pub fn pick_term(pair: &ExtractedPair, known: impl Fn(&str) -> bool) -> String {
    pair.candidates
        .iter()
        .rev()
        .find(|c| c.chars().count() >= 2 && known(c))
        .cloned()
        .unwrap_or_else(|| pair.term.clone())
}

pub fn save_paper_glossary(conn: &mut Connection, doc_id: i64, pairs: &[(String, String, String)]) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM paper_glossary WHERE document_id = ?1", [doc_id])?;
    {
        let mut stmt = tx.prepare(
            "INSERT OR IGNORE INTO paper_glossary (document_id, term, english, context) VALUES (?1, ?2, ?3, ?4)",
        )?;
        for (term, english, context) in pairs {
            stmt.execute(params![doc_id, term, english, context])?;
        }
    }
    tx.execute("UPDATE library SET glossary_extracted = 1 WHERE id = ?1", [doc_id])?;
    tx.commit()
}

fn save_correction_row(conn: &Connection, term: &str, pinyin: &str, english: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO user_glossary (term, pinyin, english) VALUES (?1, ?2, ?3)
         ON CONFLICT(term) DO UPDATE SET pinyin = excluded.pinyin, english = excluded.english,
                                         updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
        params![term, pinyin, english],
    )?;
    Ok(())
}

#[tauri::command]
pub fn save_correction(term: String, pinyin: String, english: String, db: State<'_, AppDb>) -> Result<(), String> {
    let term = term.trim();
    let english = english.trim();
    if term.is_empty() || english.is_empty() {
        return Err("A correction needs both the word and its English.".into());
    }
    let conn = db.0.lock().unwrap();
    save_correction_row(&conn, term, pinyin.trim(), english).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_correction(term: String, db: State<'_, AppDb>) -> Result<(), String> {
    let conn = db.0.lock().unwrap();
    conn.execute("DELETE FROM user_glossary WHERE term = ?1", [term.trim()])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("../migrations/schema.sql")).unwrap();
        conn.execute("INSERT INTO library (id, filename, title) VALUES (1, 'a.pdf', 'A')", []).unwrap();
        conn
    }

    #[test]
    fn paper_glossary_round_trip_and_flag() {
        let mut conn = test_db();
        save_paper_glossary(&mut conn, 1, &[("线粒体自噬".into(), "mitophagy".into(), "ctx".into())]).unwrap();
        assert_eq!(paper_term(&conn, 1, "线粒体自噬").unwrap().as_deref(), Some("mitophagy"));
        assert_eq!(paper_term(&conn, 2, "线粒体自噬").unwrap(), None);
        let flag: i64 = conn.query_row("SELECT glossary_extracted FROM library WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(flag, 1);
    }

    #[test]
    fn deleting_document_drops_its_glossary() {
        let mut conn = test_db();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        save_paper_glossary(&mut conn, 1, &[("活性氧".into(), "reactive oxygen species".into(), "".into())]).unwrap();
        conn.execute("DELETE FROM library WHERE id = 1", []).unwrap();
        assert_eq!(paper_term(&conn, 1, "活性氧").unwrap(), None);
    }

    #[test]
    fn corrections_upsert() {
        let conn = test_db();
        save_correction_row(&conn, "紧", "jǐn", "compact (topology)").unwrap();
        save_correction_row(&conn, "紧", "", "compact").unwrap();
        assert_eq!(user_correction(&conn, "紧").unwrap(), Some(("".into(), "compact".into())));
    }

    #[test]
    fn pick_term_prefers_longest_known_candidate() {
        let pair = ExtractedPair {
            term: "粒体自噬".into(),
            candidates: vec!["自噬".into(), "粒体自噬".into(), "线粒体自噬".into()],
            english: "mitophagy".into(),
            context: String::new(),
        };
        assert_eq!(pick_term(&pair, |c| c == "自噬" || c == "线粒体自噬"), "线粒体自噬");
        assert_eq!(pick_term(&pair, |_| false), "粒体自噬");
    }
}
