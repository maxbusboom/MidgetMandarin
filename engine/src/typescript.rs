//! Writes src/platform/generated.ts: the TypeScript types of every command's
//! arguments and result, and of the structs they use, all from the command
//! list (commands.rs) and the Rust types themselves (ts-rs).
//!
//! Regenerate with `npm run gen:types`; `npm run build` does it first. The
//! test below fails if the checked-in file is out of date.

use ts_rs::{Config, TS};

use crate::lookup::{Piece, Sense};
use crate::{
    AiSettings, ChatMessage, DocumentText, ImportOutcome, LibraryEntry, LookupResult, ReadingSettings,
    SplitterOptions, VocabEntry,
};

/// Where the file lives, from the engine crate's folder.
pub const OUTPUT: &str = "../src/platform/generated.ts";

fn config() -> Config {
    // JSON numbers arrive in JavaScript as `number`, whatever their Rust
    // width, so i64 must not be typed `bigint`.
    Config::new().with_large_int("number")
}

/// `page_number` → `pageNumber`, as Tauri and `Engine::dispatch` expect.
fn camel_case(name: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for ch in name.chars() {
        if ch == '_' {
            upper = true;
        } else if upper {
            out.extend(ch.to_uppercase());
            upper = false;
        } else {
            out.push(ch);
        }
    }
    out
}

/// Lays out ts-rs's one-line `type X = { a: A, /** doc */ b: B, };` with one
/// field per line, so the generated file reads like hand-written code. Only
/// splits on commas outside comments, strings and `<...>`.
fn one_field_per_line(decl: &str) -> String {
    let (Some(open), Some(close)) = (decl.find("= { "), decl.rfind('}')) else {
        return decl.to_string();
    };
    let head = &decl[..open + 3];
    let body = &decl[open + 4..close];
    let tail = &decl[close..];

    let mut fields: Vec<String> = Vec::new();
    let mut current = String::new();
    let (mut in_comment, mut in_string, mut angle) = (false, false, 0i32);
    let chars: Vec<char> = body.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();
        if in_comment {
            current.push(ch);
            if ch == '*' && next == Some('/') {
                current.push('/');
                i += 1;
                in_comment = false;
            }
        } else if in_string {
            current.push(ch);
            if ch == '"' {
                in_string = false;
            }
        } else {
            match ch {
                '/' if next == Some('*') => in_comment = true,
                '"' => in_string = true,
                '<' => angle += 1,
                '>' => angle -= 1,
                _ => {}
            }
            if ch == ',' && angle == 0 {
                fields.push(std::mem::take(&mut current));
            } else {
                current.push(ch);
            }
        }
        i += 1;
    }
    if !current.trim().is_empty() {
        fields.push(current);
    }

    let mut out = format!("{head}\n");
    for field in fields {
        for line in field.trim().lines() {
            let line = line.trim();
            // Doc-comment continuation lines keep their leading " *".
            let indent = if line.starts_with('*') { "   " } else { "  " };
            out.push_str(indent);
            out.push_str(line);
            out.push('\n');
        }
        // The field itself ended the last line: close it with ";".
        out.pop();
        out.push_str(";\n");
    }
    out.push_str(tail);
    out
}

/// One command's argument and result types, in TypeScript.
struct Signature {
    name: &'static str,
    /// (camelCase name, type, optional)
    args: Vec<(String, String, bool)>,
    result: String,
}

macro_rules! ts_result {
    ($cfg:expr, $ret:ty, $ts:literal) => {
        String::from($ts)
    };
    ($cfg:expr, $ret:ty) => {
        <$ret as TS>::name($cfg)
    };
}

macro_rules! signatures {
    (
        engine { $( $kind:tt $name:ident ( $( $arg:ident : $ty:ty ),* ) -> $ret:ty $( as $ret_ts:literal )? ; )* }
        shell { $( $shell:ident ( $( $sarg:ident : $sty:ty ),* ) -> $sret:ty ; )* }
    ) => {
        fn signatures(cfg: &Config) -> Vec<Signature> {
            vec![
                $( Signature {
                    name: stringify!($name),
                    args: vec![ $( (camel_case(stringify!($arg)), <$ty as TS>::name(cfg), <$ty as TS>::IS_OPTION) ),* ],
                    result: ts_result!(cfg, $ret $(, $ret_ts)?),
                }, )*
                $( Signature {
                    name: stringify!($shell),
                    args: vec![ $( (camel_case(stringify!($sarg)), <$sty as TS>::name(cfg), <$sty as TS>::IS_OPTION) ),* ],
                    result: <$sret as TS>::name(cfg),
                }, )*
            ]
        }
    };
}

crate::for_each_command!(signatures);

/// The whole file.
pub fn bindings() -> String {
    let cfg = config();
    let mut out = String::from(
        "// Generated from engine/src/commands.rs and the engine's types by\n\
         // `npm run gen:types`. Do not edit: change the Rust and regenerate.\n\n",
    );

    for decl in [
        LibraryEntry::decl(&cfg),
        ImportOutcome::decl(&cfg),
        DocumentText::decl(&cfg),
        Sense::decl(&cfg),
        Piece::decl(&cfg),
        LookupResult::decl(&cfg),
        VocabEntry::decl(&cfg),
        ReadingSettings::decl(&cfg),
        SplitterOptions::decl(&cfg),
        AiSettings::decl(&cfg),
        ChatMessage::decl(&cfg),
    ] {
        out.push_str("export ");
        out.push_str(&one_field_per_line(&decl));
        out.push_str("\n\n");
    }

    let sigs = signatures(&cfg);
    out.push_str("/** Each command's arguments, as the interface sends them. */\nexport interface CommandArgs {\n");
    for sig in &sigs {
        if sig.args.is_empty() {
            out.push_str(&format!("  {}: Record<string, never>;\n", sig.name));
        } else {
            let fields: Vec<String> = sig
                .args
                .iter()
                .map(|(name, ty, optional)| format!("{name}{}: {ty}", if *optional { "?" } else { "" }))
                .collect();
            out.push_str(&format!("  {}: {{ {} }};\n", sig.name, fields.join("; ")));
        }
    }
    out.push_str("}\n\n/** Each command's result. */\nexport interface CommandResults {\n");
    for sig in &sigs {
        out.push_str(&format!("  {}: {};\n", sig.name, sig.result));
    }
    out.push_str("}\n\n/** Every command the engine answers. */\nexport type Command = keyof CommandArgs;\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camel_case_matches_tauri() {
        assert_eq!(camel_case("page_number"), "pageNumber");
        assert_eq!(camel_case("source_doc_id"), "sourceDocId");
        assert_eq!(camel_case("id"), "id");
    }

    /// src/platform/generated.ts must match the Rust. If this fails, run
    /// `npm run gen:types` and commit the result.
    #[test]
    fn generated_typescript_is_current() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(OUTPUT);
        let on_disk = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            on_disk == bindings(),
            "{} is out of date: run `npm run gen:types`",
            path.display()
        );
    }
}
