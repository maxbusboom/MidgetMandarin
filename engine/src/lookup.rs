//! The multi-pass word lookup behind the dictionary popup.
//!
//! Passes, in the order the popup shows them:
//!   1. paper glossary   English the document's author gave for this term
//!   2. user glossary    the user's own "Fix translation" corrections
//!   3. CC-CEDICT        the core dictionary. "Weak" entries (only "variant
//!                       of X", "see X", "surname", "used in X") don't count
//!                       as an answer; references are followed one hop so
//!                       "variant of 綫" shows what 綫 means.
//!   4. specialist       Wiktionary, then the narrow Wikidata term list.
//!                       Promoted into the main senses when CC-CEDICT has no
//!                       real answer; otherwise only meanings CC-CEDICT
//!                       doesn't already cover are offered, collapsed, as
//!                       "more" (e.g. a technical sense of an everyday word).
//!   5. phrase check     longer dictionary entries the clicked word is part
//!                       of in its surrounding text: 自噬 → 线粒体自噬,
//!                       琢 → 玉不琢，不成器. Catches compounds and idioms the
//!                       segmenter split apart.
//!   6. breakdown        multi-character words are broken into words, then
//!                       characters. Each character's meaning is chosen by
//!                       the reading and traditional form the whole word
//!                       uses (怒发冲冠: 发 = fà / 髮 "hair", not fā / 發
//!                       "send"). For 3+ characters a "literally" line is
//!                       built from the pieces unless Wiktionary has one.
//!   7. Unihan           last-resort character gloss.

use std::collections::HashSet;

use rusqlite::Connection;
use serde::Serialize;
use ts_rs::TS;

use crate::cedict::{self, DictEntry};
use crate::glossary;
use crate::specialist::{self, SpecEntry};
use crate::Engine;

#[derive(Serialize, Clone, Debug, TS)]
pub struct Sense {
    pub simplified: String,
    pub traditional: String,
    pub pinyin: String,
    pub definitions: Vec<String>,
    #[ts(type = "\"paper\" | \"user\" | \"cedict\" | \"wiktionary\" | \"wikidata\" | \"unihan\"")]
    pub source: String,
    /// "word" | "idiom" | "proverb" | "phrase" | "char" | "name" | "term"
    pub kind: String,
    /// Set when this headword is already in the user's vocab list.
    pub vocab_id: Option<i64>,
}

#[derive(Serialize, Clone, Debug, TS)]
pub struct Piece {
    pub text: String,
    pub pinyin: String,
    pub gloss: String,
    /// "" when no dictionary gave the gloss.
    #[ts(type = "\"paper\" | \"user\" | \"cedict\" | \"wiktionary\" | \"wikidata\" | \"unihan\" | \"\"")]
    pub source: String,
}

#[derive(Serialize, Debug, TS)]
pub struct LookupResult {
    pub word: String,
    pub senses: Vec<Sense>,
    /// Specialist meanings CC-CEDICT doesn't cover, shown collapsed.
    pub more: Vec<Sense>,
    /// Longer dictionary entries the clicked word is part of.
    pub phrases: Vec<Piece>,
    /// Breakdown into words (only when that differs from the characters).
    pub words: Vec<Piece>,
    /// Breakdown into characters, with reading-aware meanings.
    pub chars: Vec<Piece>,
    pub literal: Option<String>,
    pub origin: Option<String>,
    pub is_idiom: bool,
}

pub struct Dicts<'a> {
    pub cedict: &'a Connection,
    pub specialist: Option<&'a Connection>,
    pub app: &'a Connection,
}

const MAX_PHRASE_CHARS: usize = 12;
const MAX_PHRASES: usize = 3;

// ---------------------------------------------------------------------------
// Small text helpers
// ---------------------------------------------------------------------------

fn is_han(c: char) -> bool {
    matches!(c as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3134F)
}

fn han_count(s: &str) -> usize {
    s.chars().filter(|&c| is_han(c)).count()
}

/// CC-CEDICT stores a headword's definitions joined with "; ".
fn split_defs(definition: &str) -> Vec<String> {
    definition.split("; ").map(str::trim).filter(|d| !d.is_empty()).map(String::from).collect()
}

fn is_classifier_note(d: &str) -> bool {
    d.starts_with("CL:") || d.starts_with("Taiwan pr.") || d.starts_with("also pr.")
}

/// Definitions that point elsewhere instead of saying what the word means.
fn is_weak_def(d: &str) -> bool {
    let l = d.to_lowercase();
    l.starts_with("surname ")
        || l.contains("variant of ")
        || l.starts_with("see ")
        || l.starts_with("used in ")
        || l.starts_with("also written ")
        || l.starts_with("abbr. for ")
        || l.starts_with("abbr. of ")
}

/// The first CC-CEDICT reference in a definition: "variant of 線|线[xian4]" →
/// (["線", "线"], "xian4"). Format is trad|simp[pinyin] or word[pinyin].
fn parse_reference(d: &str) -> Option<(Vec<String>, String)> {
    let open = d.find('[')?;
    let close = open + d[open..].find(']')?;
    let before = &d[..open];
    let start = before.rfind(|c: char| c.is_whitespace() || c == ',').map(|i| i + 1).unwrap_or(0);
    let forms: Vec<String> = before[start..].split('|').map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).collect();
    if forms.is_empty() || !forms.iter().all(|f| f.chars().any(is_han)) {
        return None;
    }
    Some((forms, d[open + 1..close].to_string()))
}

/// "zhuó," → "zhuo2"; "lǜ" → "lv4"; numbered syllables pass through.
fn to_numbered(syl: &str) -> String {
    const MARKS: [(&str, char); 6] =
        [("āáǎà", 'a'), ("ēéěè", 'e'), ("īíǐì", 'i'), ("ōóǒò", 'o'), ("ūúǔù", 'u'), ("ǖǘǚǜ", 'v')];
    let mut out = String::new();
    let mut tone = None;
    for c in syl.chars().filter(|c| c.is_alphanumeric()) {
        match MARKS.iter().find_map(|(set, base)| set.chars().position(|m| m == c).map(|i| (*base, i + 1))) {
            Some((base, t)) => {
                out.push(base);
                tone = Some(t);
            }
            None if c == 'ü' => out.push('v'),
            None => out.push(c),
        }
    }
    if out.ends_with(|c: char| c.is_ascii_digit()) {
        return out;
    }
    out.push_str(&tone.unwrap_or(5).to_string());
    out
}

fn norm_syllable(s: &str) -> String {
    s.to_lowercase().replace("u:", "v").replace('ü', "v")
}

fn same_reading(a: &str, b: &str) -> bool {
    let a: Vec<String> = a.split_whitespace().map(norm_syllable).collect();
    let b: Vec<String> = b.split_whitespace().map(norm_syllable).collect();
    !a.is_empty() && a == b
}

/// "to carve (jade); to polish" → "carve"
fn short_gloss(gloss: &str) -> String {
    let first = gloss.split(';').next().unwrap_or("").trim();
    let mut out = String::new();
    let mut depth = 0;
    for c in first.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = (depth - 1).max(0),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    out.strip_prefix("to ").map(String::from).unwrap_or(out)
}

fn content_words(s: &str) -> HashSet<String> {
    const STOP: &[&str] = &["the", "and", "for", "with", "from", "that", "this", "into", "one", "who", "which", "its"];
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3)
        .map(str::to_lowercase)
        .filter(|w| !STOP.contains(&w.as_str()))
        .collect()
}

// ---------------------------------------------------------------------------
// Pass 3: CC-CEDICT with weak-entry detection and one-hop references
// ---------------------------------------------------------------------------

/// A CC-CEDICT entry's definitions with references resolved, and whether it
/// actually says what the word means.
fn cedict_sense(cedict: &Connection, e: &DictEntry) -> rusqlite::Result<(Sense, bool)> {
    let mut defs = Vec::new();
    let mut strong = false;
    for d in split_defs(&e.definition) {
        if is_classifier_note(&d) {
            defs.push(d);
            continue;
        }
        if !is_weak_def(&d) {
            strong = true;
            defs.push(d);
            continue;
        }
        // Follow "variant of X" / "see X" / "used in X" one hop.
        // Look the target up by a form that differs from this entry's own
        // (綫's reference 線|线 shares its simplified form 线).
        let target = parse_reference(&d).and_then(|(forms, pinyin)| {
            forms.into_iter().find(|f| *f != e.traditional && *f != e.simplified).map(|f| (f, pinyin))
        });
        let resolved = match target {
            Some((target, pinyin)) => {
                let entries = cedict::lookup(cedict, &target)?;
                let pick = entries.iter().find(|t| same_reading(&t.pinyin, &pinyin)).or(entries.first());
                pick.map(|t| {
                    split_defs(&t.definition)
                        .into_iter()
                        .filter(|x| !is_weak_def(x) && !is_classifier_note(x))
                        .take(3)
                        .collect::<Vec<_>>()
                        .join("; ")
                })
                .filter(|g| !g.is_empty())
            }
            _ => None,
        };
        match resolved {
            Some(g) => {
                strong = true;
                defs.push(format!("{d} → {g}"));
            }
            None => defs.push(d),
        }
    }
    let kind = if e.definition.contains("(idiom)") { "idiom" } else { "word" };
    Ok((
        Sense {
            simplified: e.simplified.clone(),
            traditional: e.traditional.clone(),
            pinyin: e.pinyin.clone(),
            definitions: defs,
            source: "cedict".into(),
            kind: kind.into(),
            vocab_id: None,
        },
        strong,
    ))
}

fn spec_sense(e: &SpecEntry) -> Sense {
    Sense {
        simplified: e.simplified.clone(),
        traditional: e.traditional.clone(),
        pinyin: e.pinyin.clone(),
        definitions: e.definitions.clone(),
        source: e.source.clone(),
        kind: e.kind.clone(),
        vocab_id: None,
    }
}

/// Keep only the specialist definitions that say something CC-CEDICT's don't.
fn novel_senses(spec: &[SpecEntry], cedict_defs: &HashSet<String>) -> Vec<Sense> {
    spec.iter()
        .filter_map(|e| {
            let defs: Vec<String> = e
                .definitions
                .iter()
                .filter(|d| {
                    let words = content_words(d);
                    if words.is_empty() {
                        return false;
                    }
                    let new = words.iter().filter(|w| !cedict_defs.contains(*w)).count();
                    new * 2 >= words.len()
                })
                .cloned()
                .collect();
            (!defs.is_empty()).then(|| Sense { definitions: defs, ..spec_sense(e) })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Pass 5: is the clicked word part of a longer entry in its context?
// ---------------------------------------------------------------------------

fn gloss_for_headword(d: &Dicts, word: &str) -> rusqlite::Result<Option<(String, String, String)>> {
    for e in cedict::lookup(d.cedict, word)? {
        let (sense, strong) = cedict_sense(d.cedict, &e)?;
        if strong {
            let g = sense.definitions.iter().filter(|x| !is_classifier_note(x)).take(3).cloned().collect::<Vec<_>>();
            return Ok(Some((sense.pinyin, g.join("; "), "cedict".into())));
        }
    }
    if let Some(spec) = d.specialist {
        if let Some(e) = specialist::lookup(spec, word)?.into_iter().next() {
            let g = e.definitions.iter().take(2).cloned().collect::<Vec<_>>().join("; ");
            return Ok(Some((e.pinyin, g, e.source)));
        }
    }
    Ok(None)
}

fn phrase_matches(
    d: &Dicts,
    word: &str,
    context: &str,
    offset: Option<usize>,
    doc_id: Option<i64>,
) -> rusqlite::Result<Vec<Piece>> {
    let ctx: Vec<char> = context.chars().collect();
    let w: Vec<char> = word.chars().collect();
    if w.is_empty() || w.iter().any(|&c| !is_han(c)) {
        return Ok(vec![]);
    }
    let start = match offset {
        Some(o) if ctx.get(o..o + w.len()) == Some(&w[..]) => o,
        _ => match ctx.windows(w.len()).position(|win| win == &w[..]) {
            Some(p) => p,
            None => return Ok(vec![]),
        },
    };

    // Work on the context with punctuation/spaces removed, so 玉不琢，不成器
    // is found from 玉不琢不成器 and vice versa (via the phrases table).
    let mut norm: Vec<char> = Vec::new();
    let mut s = None;
    for (i, &c) in ctx.iter().enumerate() {
        if i == start {
            s = Some(norm.len());
        }
        if is_han(c) {
            norm.push(c);
        }
    }
    let Some(s) = s else { return Ok(vec![]) };
    let e = s + w.len();

    let mut out: Vec<Piece> = Vec::new();
    let mut seen = HashSet::new();
    for len in (w.len() + 1..=MAX_PHRASE_CHARS.min(norm.len())).rev() {
        let lo = e.saturating_sub(len);
        let hi = s.min(norm.len() - len);
        for from in lo..=hi {
            if out.len() >= MAX_PHRASES {
                return Ok(out);
            }
            let cand: String = norm[from..from + len].iter().collect();
            if !seen.insert(cand.clone()) {
                continue;
            }
            if let Some(doc) = doc_id {
                if let Some(english) = glossary::paper_term(d.app, doc, &cand)? {
                    out.push(Piece { text: cand, pinyin: String::new(), gloss: english, source: "paper".into() });
                    continue;
                }
            }
            let mut headword = cand.clone();
            let mut hit = gloss_for_headword(d, &cand)?;
            if hit.is_none() {
                if let Some(spec) = d.specialist {
                    if let Some((simp, _)) = specialist::phrases(spec, &cand)?.into_iter().next() {
                        hit = gloss_for_headword(d, &simp)?;
                        headword = simp;
                    }
                }
            }
            if let Some((pinyin, gloss, source)) = hit {
                out.push(Piece { text: headword, pinyin, gloss, source });
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Pass 6: reading-aware breakdown
// ---------------------------------------------------------------------------

/// Per character of `word`: the syllable (numbered) and traditional form the
/// whole word uses, from the first sense — CC-CEDICT first — whose Han
/// characters and syllables line up with the word's.
fn align_reading(word: &str, senses: &[Sense]) -> (Vec<Option<String>>, Vec<Option<char>>) {
    let chars: Vec<char> = word.chars().collect();
    let han = han_count(word);
    let ordered = senses.iter().filter(|s| s.source == "cedict").chain(senses.iter().filter(|s| s.source != "cedict"));
    for s in ordered {
        let trad: Vec<char> = s.traditional.chars().filter(|&c| is_han(c)).collect();
        let syl: Vec<String> = s
            .pinyin
            .split_whitespace()
            .filter(|t| t.chars().any(char::is_alphabetic))
            .map(to_numbered)
            .collect();
        if trad.len() != han || syl.len() != han {
            continue;
        }
        let (mut si, mut ti) = (syl.into_iter(), trad.into_iter());
        let mut readings = Vec::new();
        let mut trads = Vec::new();
        for &c in &chars {
            if is_han(c) {
                readings.push(si.next());
                trads.push(ti.next());
            } else {
                readings.push(None);
                trads.push(None);
            }
        }
        return (readings, trads);
    }
    (vec![None; chars.len()], vec![None; chars.len()])
}

fn char_piece(d: &Dicts, ch: char, trad: Option<char>, reading: Option<&str>) -> rusqlite::Result<Piece> {
    let text = ch.to_string();
    let trad_s = trad.map(|t| t.to_string());
    let mut entries = cedict::lookup(d.cedict, &text)?;
    if let Some(t) = &trad_s {
        if t != &text {
            for e in cedict::lookup(d.cedict, t)? {
                if !entries.iter().any(|x| x.traditional == e.traditional && x.pinyin == e.pinyin) {
                    entries.push(e);
                }
            }
        }
    }
    // Score: matching reading beats matching traditional form beats order.
    let mut best: Option<(i32, Sense)> = None;
    for e in &entries {
        let (sense, strong) = cedict_sense(d.cedict, e)?;
        if !strong {
            continue;
        }
        let mut score = 0;
        if reading.is_some_and(|r| same_reading(r, &e.pinyin)) {
            score += 4;
        }
        if trad_s.as_deref() == Some(e.traditional.as_str()) {
            score += 2;
        }
        // Lowercase pinyin = not a proper noun (成 cheng2 "to become", not
        // Cheng2 "short name for Chengdu").
        if e.pinyin.starts_with(|c: char| c.is_lowercase()) {
            score += 1;
        }
        if best.as_ref().is_none_or(|(b, _)| score > *b) {
            best = Some((score, sense));
        }
    }
    if let Some((_, sense)) = best {
        let gloss = sense.definitions.iter().filter(|x| !is_classifier_note(x) && !is_weak_def(x)).take(3).cloned().collect::<Vec<_>>();
        if !gloss.is_empty() {
            return Ok(Piece {
                text,
                pinyin: reading.map(String::from).unwrap_or(sense.pinyin),
                gloss: gloss.join("; "),
                source: "cedict".into(),
            });
        }
    }
    if let Some(spec) = d.specialist {
        if let Some(e) = specialist::char_entry(spec, trad_s.as_deref().unwrap_or(&text))? {
            return Ok(Piece {
                text,
                pinyin: reading.map(String::from).unwrap_or(e.pinyin),
                gloss: e.definitions.iter().take(2).cloned().collect::<Vec<_>>().join("; "),
                source: "wiktionary".into(),
            });
        }
        if let Some((pinyin, def)) = specialist::unihan(spec, &text)? {
            return Ok(Piece { text, pinyin: reading.map(String::from).unwrap_or(pinyin), gloss: def, source: "unihan".into() });
        }
    }
    Ok(Piece { text, pinyin: reading.map(String::from).unwrap_or_default(), gloss: String::new(), source: String::new() })
}

fn known_word(d: &Dicts, w: &str) -> rusqlite::Result<bool> {
    Ok(cedict::exists(d.cedict, w)? || d.specialist.map(|s| specialist::exists(s, w)).transpose()?.unwrap_or(false))
}

/// Forward and backward maximum matching against the dictionaries, excluding
/// the whole word itself; picks fewer pieces, then fewer single characters,
/// then backward (more accurate for Chinese: 玉/不/琢/不/成器, not …/不成/器).
fn segment(d: &Dicts, chars: &[char]) -> rusqlite::Result<Vec<(usize, usize)>> {
    let n = chars.len();
    let max = (n - 1).min(8);
    let s = |a: usize, b: usize| chars[a..b].iter().collect::<String>();

    let mut fwd = Vec::new();
    let mut i = 0;
    while i < n {
        let mut len = max.min(n - i);
        while len > 1 && !known_word(d, &s(i, i + len))? {
            len -= 1;
        }
        fwd.push((i, i + len));
        i += len;
    }
    let mut bwd = Vec::new();
    let mut j = n;
    while j > 0 {
        let mut len = max.min(j);
        while len > 1 && !known_word(d, &s(j - len, j))? {
            len -= 1;
        }
        bwd.push((j - len, j));
        j -= len;
    }
    bwd.reverse();
    let singles = |v: &Vec<(usize, usize)>| v.iter().filter(|(a, b)| b - a == 1).count();
    Ok(if (fwd.len(), singles(&fwd)) < (bwd.len(), singles(&bwd)) { fwd } else { bwd })
}

fn word_piece(d: &Dicts, text: &str, reading: &str) -> rusqlite::Result<Option<Piece>> {
    let entries = cedict::lookup(d.cedict, text)?;
    let mut ordered: Vec<&DictEntry> = entries.iter().filter(|e| same_reading(&e.pinyin, reading)).collect();
    ordered.extend(entries.iter().filter(|e| !same_reading(&e.pinyin, reading)));
    for e in ordered {
        let (sense, strong) = cedict_sense(d.cedict, e)?;
        if strong {
            let g = sense.definitions.iter().filter(|x| !is_classifier_note(x) && !is_weak_def(x)).take(2).cloned().collect::<Vec<_>>();
            return Ok(Some(Piece { text: text.into(), pinyin: sense.pinyin, gloss: g.join("; "), source: "cedict".into() }));
        }
    }
    Ok(gloss_for_headword(d, text)?.map(|(pinyin, gloss, source)| Piece { text: text.into(), pinyin, gloss, source }))
}

fn breakdown(d: &Dicts, word: &str, senses: &[Sense]) -> rusqlite::Result<(Vec<Piece>, Vec<Piece>)> {
    let chars: Vec<char> = word.chars().collect();
    if han_count(word) < 2 {
        return Ok((vec![], vec![]));
    }
    let (readings, trads) = align_reading(word, senses);
    let mut char_pieces = Vec::new();
    for (i, &c) in chars.iter().enumerate() {
        if is_han(c) {
            char_pieces.push((i, char_piece(d, c, trads[i], readings[i].as_deref())?));
        }
    }

    let mut words = Vec::new();
    if han_count(word) >= 3 && chars.iter().all(|&c| is_han(c)) {
        let pieces = segment(d, &chars)?;
        if pieces.iter().any(|(a, b)| b - a > 1) {
            for (a, b) in pieces {
                if b - a == 1 {
                    if let Some((_, p)) = char_pieces.iter().find(|(i, _)| *i == a) {
                        words.push(p.clone());
                    }
                    continue;
                }
                let text: String = chars[a..b].iter().collect();
                let reading = readings[a..b].iter().flatten().cloned().collect::<Vec<_>>().join(" ");
                match word_piece(d, &text, &reading)? {
                    Some(p) => words.push(p),
                    None => words.push(Piece { text, pinyin: reading, gloss: String::new(), source: String::new() }),
                }
            }
        }
    }
    Ok((words, char_pieces.into_iter().map(|(_, p)| p).collect()))
}

// ---------------------------------------------------------------------------
// Orchestration
// ---------------------------------------------------------------------------

pub fn lookup(
    d: &Dicts,
    word: &str,
    context: Option<&str>,
    offset: Option<usize>,
    doc_id: Option<i64>,
) -> rusqlite::Result<LookupResult> {
    let word = word.trim();
    let mut senses: Vec<Sense> = Vec::new();

    // Pass 3 first: its pinyin is reused for the glossary senses.
    let mut cedict_entries = cedict::lookup(d.cedict, word)?;
    let mut spec = match d.specialist {
        Some(s) => specialist::lookup(s, word)?,
        None => vec![],
    };
    // 玉不琢不成器 is stored as 玉不琢，不成器: try the punctuation-free index.
    if cedict_entries.is_empty() && spec.is_empty() {
        if let Some(s) = d.specialist {
            let norm: String = word.chars().filter(|&c| is_han(c)).collect();
            for (simp, _) in specialist::phrases(s, &norm)? {
                cedict_entries.extend(cedict::lookup(d.cedict, &simp)?);
                spec.extend(specialist::lookup(s, &simp)?);
            }
        }
    }
    let mut strong = Vec::new();
    let mut weak = Vec::new();
    for e in &cedict_entries {
        let (sense, is_strong) = cedict_sense(d.cedict, e)?;
        if is_strong { strong.push(sense) } else { weak.push(sense) }
    }
    let fallback_pinyin = strong
        .first()
        .or(weak.first())
        .map(|s| s.pinyin.clone())
        .or_else(|| spec.first().map(|e| e.pinyin.clone()))
        .unwrap_or_default();
    let simplified = strong.first().or(weak.first()).map(|s| s.simplified.clone()).unwrap_or_else(|| word.to_string());
    let traditional = strong.first().or(weak.first()).map(|s| s.traditional.clone()).unwrap_or_else(|| word.to_string());
    let glossary_sense = |english: String, pinyin: String, source: &str| Sense {
        simplified: simplified.clone(),
        traditional: traditional.clone(),
        pinyin,
        definitions: vec![english],
        source: source.into(),
        kind: "word".into(),
        vocab_id: None,
    };

    // Passes 1–2.
    if let Some(doc) = doc_id {
        if let Some(english) = glossary::paper_term(d.app, doc, word)? {
            senses.push(glossary_sense(english, fallback_pinyin.clone(), "paper"));
        }
    }
    if let Some((pinyin, english)) = glossary::user_correction(d.app, word)? {
        let pinyin = if pinyin.is_empty() { fallback_pinyin.clone() } else { pinyin };
        senses.push(glossary_sense(english, pinyin, "user"));
    }

    // Passes 3–4.
    let mut more = Vec::new();
    if strong.is_empty() {
        senses.extend(spec.iter().map(spec_sense));
    } else {
        let cedict_words: HashSet<String> =
            strong.iter().flat_map(|s| s.definitions.iter()).flat_map(|d| content_words(d)).collect();
        more = novel_senses(&spec, &cedict_words);
        senses.extend(strong);
    }
    senses.extend(weak);

    // Pass 7 for single characters nothing else covers.
    if senses.is_empty() && han_count(word) == 1 {
        if let Some(spec) = d.specialist {
            if let Some((pinyin, def)) = specialist::unihan(spec, word)? {
                if !def.is_empty() {
                    senses.push(Sense {
                        simplified: word.into(),
                        traditional: word.into(),
                        pinyin,
                        definitions: vec![def],
                        source: "unihan".into(),
                        kind: "char".into(),
                        vocab_id: None,
                    });
                }
            }
        }
    }

    // Pass 5.
    let phrases = match context {
        Some(ctx) => phrase_matches(d, word, ctx, offset, doc_id)?,
        None => vec![],
    };

    // Pass 6.
    let (words, chars) = breakdown(d, word, &senses)?;

    let is_idiom = senses.iter().chain(more.iter()).any(|s| matches!(s.kind.as_str(), "idiom" | "proverb"));
    let origin = spec.iter().map(|e| e.origin.trim()).find(|o| !o.is_empty()).map(String::from);
    let literal = spec
        .iter()
        .map(|e| e.literal.trim())
        .find(|l| !l.is_empty())
        .map(String::from)
        .or_else(|| {
            if han_count(word) < 3 {
                return None;
            }
            let pieces = if words.is_empty() { &chars } else { &words };
            let parts: Vec<String> = pieces.iter().map(|p| short_gloss(&p.gloss)).collect();
            (parts.iter().all(|p| !p.is_empty())).then(|| parts.join(" / "))
        });

    // Vocab membership, as before.
    {
        let mut stmt = d.app.prepare_cached("SELECT id FROM vocab WHERE simplified = ?1")?;
        for s in senses.iter_mut().chain(more.iter_mut()) {
            s.vocab_id = stmt.query_row([&s.simplified], |r| r.get(0)).ok();
        }
    }

    Ok(LookupResult { word: word.to_string(), senses, more, phrases, words, chars, literal, origin, is_idiom })
}

impl Engine {
    pub fn lookup_word(
        &self,
        word: String,
        context: Option<String>,
        offset: Option<usize>,
        doc_id: Option<i64>,
    ) -> Result<LookupResult, String> {
        let cedict_conn = self.cedict.lock().unwrap();
        let Some(cedict_conn) = cedict_conn.as_ref() else {
            return Err("CC-CEDICT database not found — run `python data/cedict/build_db.py` first (see PLAN.md).".into());
        };
        let spec_conn = self.specialist.lock().unwrap();
        let app_conn = self.db.lock().unwrap();
        let dicts = Dicts { cedict: cedict_conn, specialist: spec_conn.as_ref(), app: &app_conn };
        lookup(&dicts, &word, context.as_deref(), offset, doc_id).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    //! Run against the real built dictionaries (data/cedict/cedict.sqlite and
    //! data/specialist/specialist.sqlite), since what these check is how the
    //! passes behave on real dictionary data.
    use super::*;
    use crate::testing::repo_data;

    fn with_dicts(f: impl FnOnce(&Dicts)) {
        let cedict = cedict::open(&repo_data("cedict/cedict.sqlite")).expect("build data/cedict/cedict.sqlite first");
        let spec = specialist::open(&repo_data("specialist/specialist.sqlite"));
        let app = Connection::open_in_memory().unwrap();
        app.execute_batch(include_str!("../migrations/schema.sql")).unwrap();
        app.execute("INSERT INTO library (id, filename, title) VALUES (1, 'a.pdf', 'A')", []).unwrap();
        f(&Dicts { cedict: &cedict, specialist: spec.as_ref(), app: &app });
    }

    fn piece<'a>(pieces: &'a [Piece], text: &str) -> &'a Piece {
        pieces.iter().find(|p| p.text == text).unwrap_or_else(|| panic!("no piece {text} in {pieces:?}"))
    }

    #[test]
    fn idiom_characters_use_the_idioms_reading() {
        with_dicts(|d| {
            let r = lookup(d, "怒发冲冠", None, None, None).unwrap();
            assert!(r.is_idiom, "{r:?}");
            let fa = piece(&r.chars, "发");
            assert_eq!(fa.pinyin, "fa4");
            assert!(fa.gloss.contains("hair"), "发 should mean hair here: {fa:?}");
            assert!(piece(&r.chars, "冠").pinyin.starts_with("guan1"));
        });
    }

    #[test]
    fn proverb_breaks_into_words_backward() {
        with_dicts(|d| {
            let r = lookup(d, "玉不琢不成器", None, None, None).unwrap();
            // Found through the punctuation-free index (stored as 玉不琢，不成器).
            assert!(r.senses.iter().any(|s| s.kind == "proverb"), "{r:?}");
            assert_eq!(r.origin.as_deref().map(|o| o.contains("Book of Rites")), Some(true));
            // Backward matching keeps 成器 together; Wiktionary also lists
            // 不成器 ("to not grow up to be useful"), which is fine too.
            let texts: Vec<&str> = r.words.iter().map(|p| p.text.as_str()).collect();
            assert_eq!(texts[..3], ["玉", "不", "琢"], "{r:?}");
            assert!(texts.last().unwrap().ends_with("成器"), "{texts:?}");
            // Characters follow the proverb's own reading.
            assert_eq!(piece(&r.chars, "成").pinyin, "cheng2");
            assert!(piece(&r.chars, "成").gloss.contains("succeed"), "{:?}", r.chars);
            assert!(r.literal.is_some());
        });
    }

    #[test]
    fn clicked_piece_offers_the_whole_proverb() {
        with_dicts(|d| {
            let ctx = "古人说：玉不琢，不成器。";
            let r = lookup(d, "琢", Some(ctx), Some(6), None).unwrap();
            assert!(r.phrases.iter().any(|p| p.text.starts_with("玉不琢")), "{:?}", r.phrases);
        });
    }

    #[test]
    fn paper_glossary_outranks_and_feeds_phrase_check() {
        with_dicts(|d| {
            let mut app = Connection::open_in_memory().unwrap();
            app.execute_batch(include_str!("../migrations/schema.sql")).unwrap();
            app.execute("INSERT INTO library (id, filename, title) VALUES (1, 'a.pdf', 'A')", []).unwrap();
            glossary::save_paper_glossary(&mut app, 1, &[("线粒体自噬".into(), "mitophagy".into(), "".into())]).unwrap();
            let d = Dicts { app: &app, ..*d };
            let r = lookup(&d, "自噬", Some("发现线粒体自噬在细胞中"), Some(5), Some(1)).unwrap();
            assert_eq!(r.phrases.first().map(|p| (p.text.as_str(), p.source.as_str())), Some(("线粒体自噬", "paper")));
            let r = lookup(&d, "线粒体自噬", None, None, Some(1)).unwrap();
            assert_eq!(r.senses[0].source, "paper");
        });
    }

    #[test]
    fn weak_entries_follow_references() {
        with_dicts(|d| {
            // 綫 is only "variant of 線|线[xian4]" in CC-CEDICT.
            let r = lookup(d, "綫", None, None, None).unwrap();
            let s = &r.senses[0];
            assert!(s.definitions.iter().any(|x| x.contains('→')), "{s:?}");
        });
    }

    #[test]
    fn parse_reference_reads_cedict_format() {
        assert_eq!(parse_reference("variant of 線|线[xian4]"), Some((vec!["線".into(), "线".into()], "xian4".into())));
        assert_eq!(parse_reference("used in 蝙蝠[bian1 fu2]"), Some((vec!["蝙蝠".into()], "bian1 fu2".into())));
        assert_eq!(parse_reference("surname Yu"), None);
    }

    #[test]
    fn marked_pinyin_converts_to_numbered() {
        assert_eq!(to_numbered("zhuó,"), "zhuo2");
        assert_eq!(to_numbered("lǜ"), "lv4");
        assert_eq!(to_numbered("de"), "de5");
        assert_eq!(to_numbered("xian4"), "xian4");
    }

    #[test]
    fn short_gloss_trims_for_literal_line() {
        assert_eq!(short_gloss("to carve (jade); to polish"), "carve");
        assert_eq!(short_gloss("jade"), "jade");
    }
}
