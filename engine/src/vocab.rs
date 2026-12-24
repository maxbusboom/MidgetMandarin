//! The personal vocab list built from dictionary lookups — the scrollable
//! vocab panel per PLAN.md phase 3. The lookup itself lives in lookup.rs.

use rusqlite::Connection;
use serde::Serialize;
use ts_rs::TS;
use crate::Engine;

#[derive(Serialize, TS)]
pub struct VocabEntry {
    pub id: i64,
    pub simplified: String,
    pub traditional: String,
    pub pinyin: String,
    pub definition: String,
    pub added_at: String,
}

fn row_to_vocab_entry(row: &rusqlite::Row) -> rusqlite::Result<VocabEntry> {
    Ok(VocabEntry {
        id: row.get(0)?,
        simplified: row.get(1)?,
        traditional: row.get(2)?,
        pinyin: row.get(3)?,
        definition: row.get(4)?,
        added_at: row.get(5)?,
    })
}

const VOCAB_COLUMNS: &str = "id, simplified, traditional, pinyin, definition, added_at";

fn add_vocab_row(
    conn: &Connection,
    simplified: &str,
    traditional: &str,
    pinyin: &str,
    definition: &str,
    source_doc_id: Option<i64>,
) -> Result<VocabEntry, String> {
    conn.execute(
        "INSERT OR IGNORE INTO vocab (simplified, traditional, pinyin, definition, source_doc_id) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![simplified, traditional, pinyin, definition, source_doc_id],
    )
    .map_err(|e| e.to_string())?;

    conn.query_row(
        &format!("SELECT {VOCAB_COLUMNS} FROM vocab WHERE simplified = ?1 AND traditional = ?2"),
        rusqlite::params![simplified, traditional],
        row_to_vocab_entry,
    )
    .map_err(|e| e.to_string())
}

fn remove_vocab_row(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute("DELETE FROM vocab WHERE id = ?1", [id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub(crate) fn list_vocab_rows(conn: &Connection) -> Result<Vec<VocabEntry>, String> {
    let mut stmt = conn
        .prepare(&format!("SELECT {VOCAB_COLUMNS} FROM vocab ORDER BY added_at DESC"))
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], row_to_vocab_entry).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

impl Engine {
    pub fn add_vocab(
        &self,
        simplified: String,
        traditional: String,
        pinyin: String,
        definition: String,
        source_doc_id: Option<i64>,
    ) -> Result<VocabEntry, String> {
        let conn = self.db.lock().unwrap();
        add_vocab_row(&conn, &simplified, &traditional, &pinyin, &definition, source_doc_id)
    }

    pub fn remove_vocab(&self, id: i64) -> Result<(), String> {
        let conn = self.db.lock().unwrap();
        remove_vocab_row(&conn, id)
    }

    pub fn list_vocab(&self) -> Result<Vec<VocabEntry>, String> {
        let conn = self.db.lock().unwrap();
        list_vocab_rows(&conn)
    }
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
    fn add_vocab_is_idempotent_and_remove_works() {
        let conn = test_db();

        let first = add_vocab_row(&conn, "你好", "你好", "ni3 hao3", "hello", None).unwrap();
        let second = add_vocab_row(&conn, "你好", "你好", "ni3 hao3", "hello", None).unwrap();
        assert_eq!(first.id, second.id, "adding the same word twice should not create a duplicate row");

        assert_eq!(list_vocab_rows(&conn).unwrap().len(), 1);

        remove_vocab_row(&conn, first.id).unwrap();
        assert!(list_vocab_rows(&conn).unwrap().is_empty());
    }
}
