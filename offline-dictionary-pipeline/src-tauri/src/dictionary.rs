//! Offline word lookup with fallbacks.
//!
//! Order (first match shown first in the popup; later sources are still returned so the
//! popup can show "also: ..."):
//!   1. paper glossary   - English the paper's author gave, e.g. 线粒体自噬(mitophagy)
//!   2. user glossary    - corrections the user saved with "fix this"
//!   3. dictionary.sqlite entries, by source priority (CC-CEDICT, Wiktionary, Wikidata)
//!   4. character breakdown from Unihan - always available, for anything still missing
//!
//! `dict` is the bundled read-only dictionary.sqlite; `user` is the app's own database.
//! Call `ensure_user_tables` once at startup.

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sense {
    pub simplified: String,
    pub traditional: String,
    pub pinyin: String,
    pub definitions: Vec<String>,
    /// "paper" | "user" | "cedict" | "wiktionary" | "wikidata"
    pub source: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CharGloss {
    pub character: String,
    pub pinyin: String,
    pub definition: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LookupResult {
    pub word: String,
    pub senses: Vec<Sense>,
    /// Always filled for multi-character words, so the popup can show the breakdown
    /// even when there is a full match. Empty only for unknown characters.
    pub characters: Vec<CharGloss>,
    /// True when no source had the whole word and the popup should lead with `characters`.
    pub characters_only: bool,
}

pub fn open_dictionary(path: &std::path::Path) -> rusqlite::Result<Connection> {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
}

pub fn ensure_user_tables(user: &Connection) -> rusqlite::Result<()> {
    user.execute_batch(
        "CREATE TABLE IF NOT EXISTS paper_glossary (
             document_id TEXT NOT NULL,
             term        TEXT NOT NULL,
             english     TEXT NOT NULL,
             context     TEXT NOT NULL DEFAULT '',
             PRIMARY KEY (document_id, term)
         );
         CREATE TABLE IF NOT EXISTS user_glossary (
             term        TEXT PRIMARY KEY,
             pinyin      TEXT NOT NULL DEFAULT '',
             english     TEXT NOT NULL,
             updated_at  INTEGER NOT NULL DEFAULT (strftime('%s','now'))
         );",
    )
}

/// Save pairs the sidecar extracted from a paper (replaces any earlier extraction).
pub fn save_paper_glossary(
    user: &mut Connection,
    document_id: &str,
    pairs: &[(String, String, String)], // (term, english, context)
) -> rusqlite::Result<()> {
    let tx = user.transaction()?;
    tx.execute("DELETE FROM paper_glossary WHERE document_id = ?1", params![document_id])?;
    {
        let mut stmt = tx.prepare(
            "INSERT OR IGNORE INTO paper_glossary (document_id, term, english, context) VALUES (?1, ?2, ?3, ?4)",
        )?;
        for (term, english, context) in pairs {
            stmt.execute(params![document_id, term, english, context])?;
        }
    }
    tx.commit()
}

/// "Fix this translation" from the popup.
pub fn save_user_correction(user: &Connection, term: &str, pinyin: &str, english: &str) -> rusqlite::Result<()> {
    user.execute(
        "INSERT INTO user_glossary (term, pinyin, english) VALUES (?1, ?2, ?3)
         ON CONFLICT(term) DO UPDATE SET pinyin = excluded.pinyin, english = excluded.english,
                                         updated_at = strftime('%s','now')",
        params![term, pinyin, english],
    )?;
    Ok(())
}

pub fn lookup(
    dict: &Connection,
    user: &Connection,
    word: &str,
    document_id: Option<&str>,
) -> rusqlite::Result<LookupResult> {
    let mut senses = Vec::new();

    // Pinyin from the dictionary is reused for glossary hits, which don't carry their own.
    let dict_senses = dictionary_senses(dict, word)?;
    let fallback_pinyin = dict_senses.first().map(|s| s.pinyin.clone()).unwrap_or_default();

    if let Some(doc) = document_id {
        let paper: Option<String> = user
            .query_row(
                "SELECT english FROM paper_glossary WHERE document_id = ?1 AND term = ?2",
                params![doc, word],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(english) = paper {
            senses.push(Sense {
                simplified: word.to_string(),
                traditional: word.to_string(),
                pinyin: fallback_pinyin.clone(),
                definitions: vec![english],
                source: "paper".into(),
            });
        }
    }

    let corrected: Option<(String, String)> = user
        .query_row(
            "SELECT pinyin, english FROM user_glossary WHERE term = ?1",
            params![word],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((pinyin, english)) = corrected {
        senses.push(Sense {
            simplified: word.to_string(),
            traditional: word.to_string(),
            pinyin: if pinyin.is_empty() { fallback_pinyin.clone() } else { pinyin },
            definitions: vec![english],
            source: "user".into(),
        });
    }

    senses.extend(dict_senses);

    let characters = if word.chars().count() > 1 || senses.is_empty() {
        char_breakdown(dict, word)?
    } else {
        Vec::new()
    };

    Ok(LookupResult {
        word: word.to_string(),
        characters_only: senses.is_empty(),
        senses,
        characters,
    })
}

fn dictionary_senses(dict: &Connection, word: &str) -> rusqlite::Result<Vec<Sense>> {
    let mut stmt = dict.prepare_cached(
        "SELECT simplified, traditional, pinyin, definitions, source FROM entries
         WHERE simplified = ?1 OR traditional = ?1
         ORDER BY priority, id",
    )?;
    let rows = stmt.query_map(params![word], |r| {
        let defs: String = r.get(3)?;
        Ok(Sense {
            simplified: r.get(0)?,
            traditional: r.get(1)?,
            pinyin: r.get(2)?,
            definitions: serde_json::from_str(&defs).unwrap_or_else(|_| vec![defs]),
            source: r.get(4)?,
        })
    })?;
    rows.collect()
}

fn char_breakdown(dict: &Connection, word: &str) -> rusqlite::Result<Vec<CharGloss>> {
    let mut stmt = dict.prepare_cached("SELECT pinyin, definition FROM chars WHERE char = ?1")?;
    let mut out = Vec::new();
    for ch in word.chars() {
        let s = ch.to_string();
        let row: Option<(String, String)> = stmt
            .query_row(params![s], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let (pinyin, definition) = row.unwrap_or_default();
        out.push(CharGloss { character: s, pinyin, definition });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (Connection, Connection) {
        let dict = Connection::open_in_memory().unwrap();
        dict.execute_batch(
            "CREATE TABLE entries (id INTEGER PRIMARY KEY, simplified TEXT, traditional TEXT, pinyin TEXT,
                                   definitions TEXT, source TEXT, priority INTEGER);
             CREATE TABLE chars (char TEXT PRIMARY KEY, pinyin TEXT, definition TEXT);
             INSERT INTO entries (simplified, traditional, pinyin, definitions, source, priority) VALUES
               ('线粒体','線粒體','xiàn lì tǐ','[\"mitochondrion\"]','cedict',10),
               ('线粒体','線粒體','xiàn lì tǐ','[\"mitochondria\"]','wikidata',30);
             INSERT INTO chars VALUES ('自','zì','self'),('噬','shì','bite, gnaw');",
        )
        .unwrap();
        let user = Connection::open_in_memory().unwrap();
        ensure_user_tables(&user).unwrap();
        (dict, user)
    }

    #[test]
    fn dictionary_hit_ordered_by_priority() {
        let (dict, user) = setup();
        let r = lookup(&dict, &user, "線粒體", None).unwrap();
        assert_eq!(r.senses[0].source, "cedict");
        assert_eq!(r.senses[1].source, "wikidata");
        assert!(!r.characters_only);
    }

    #[test]
    fn paper_and_user_glossary_come_first() {
        let (dict, mut user) = setup();
        save_paper_glossary(&mut user, "doc1", &[("线粒体".into(), "mitochondria (paper)".into(), "".into())]).unwrap();
        save_user_correction(&user, "线粒体", "", "my note").unwrap();
        let r = lookup(&dict, &user, "线粒体", Some("doc1")).unwrap();
        let sources: Vec<_> = r.senses.iter().map(|s| s.source.as_str()).collect();
        assert_eq!(sources, ["paper", "user", "cedict", "wikidata"]);
        assert_eq!(r.senses[0].pinyin, "xiàn lì tǐ");
    }

    #[test]
    fn unknown_word_falls_back_to_characters() {
        let (dict, user) = setup();
        let r = lookup(&dict, &user, "自噬", None).unwrap();
        assert!(r.characters_only);
        assert_eq!(r.characters[1].definition, "bite, gnaw");
    }
}
