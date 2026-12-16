-- Midget Mandarin app-data schema.
--
-- Scope: library metadata, personal vocab, settings and the paper/user
-- glossaries — owned and written by the Rust core. The dictionaries live in
-- their own read-only SQLite files (data/cedict/build_db.py,
-- data/specialist/build_specialist.py), kept separate so they never have
-- competing writers.

CREATE TABLE IF NOT EXISTS library (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    filename       TEXT NOT NULL,
    title          TEXT NOT NULL,
    added_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    page_count     INTEGER,
    character_set  TEXT NOT NULL DEFAULT 'simplified' CHECK (character_set IN ('simplified', 'traditional')),
    extracted_text TEXT,
    content_blocks TEXT,
    glossary_extracted INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS vocab (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    simplified    TEXT NOT NULL,
    traditional   TEXT,
    pinyin        TEXT,
    definition    TEXT,
    source_doc_id INTEGER REFERENCES library(id) ON DELETE SET NULL,
    added_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (simplified, traditional)
);

CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- English the document's author gave for a term, e.g. 线粒体自噬(mitophagy):
-- extracted by the sidecar on first open, consulted before any dictionary.
CREATE TABLE IF NOT EXISTS paper_glossary (
    document_id INTEGER NOT NULL REFERENCES library(id) ON DELETE CASCADE,
    term        TEXT NOT NULL,
    english     TEXT NOT NULL,
    context     TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (document_id, term)
);

-- The user's own "Fix translation" corrections, consulted next.
CREATE TABLE IF NOT EXISTS user_glossary (
    term       TEXT PRIMARY KEY,
    pinyin     TEXT NOT NULL DEFAULT '',
    english    TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
