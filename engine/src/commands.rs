//! The one list of commands the interface can call (docs/desktop-and-web.md,
//! phase 3). Everything that has to agree on it is generated from it:
//!
//! - the desktop's Tauri handlers (src-tauri/src/commands.rs);
//! - `Engine::dispatch`, which a web server routes requests through;
//! - the TypeScript types in src/platform/generated.ts (engine/src/typescript.rs).
//!
//! A command added, removed, renamed or given a new argument here changes all
//! three at once; a shell that doesn't keep up fails to compile.
//!
//! The list has two parts:
//!
//! - `engine`: commands that are one `Engine` method, with the same name and
//!   arguments. `sync` or `async` says whether the method is async.
//! - `shell`: commands each shell must write itself, because they need the
//!   platform: choosing a file to import, and where to save the Anki deck.
//!   The desktop shows a native dialog; a web version would upload and
//!   download.
//!
//! Argument names are snake_case here and camelCase on the wire
//! (`page_number` ↔ `pageNumber`), as Tauri does. A result written
//! `as "unknown"` is JSON the engine passes through without reading, typed
//! on the interface side.

/// Calls `$callback!` with the whole command list. The callback sees:
///
/// ```text
/// engine {
///     sync|async name(arg: Type, ...) -> Result [as "ts type"];
///     ...
/// }
/// shell {
///     name(arg: Type, ...) -> Result;
///     ...
/// }
/// ```
#[macro_export]
macro_rules! for_each_command {
    ($callback:ident) => {
        $callback! {
            engine {
                // Library
                async import_pdf_paths(paths: Vec<String>) -> $crate::ImportOutcome;
                async get_thumbnail(id: i64) -> String;
                sync list_library() -> Vec<$crate::LibraryEntry>;
                async get_document(id: i64) -> $crate::DocumentText;
                async get_page_image(id: i64, page_number: i64) -> $crate::serde_json::Value as "unknown";
                sync delete_document(id: i64) -> ();

                // Dictionary and vocab
                sync lookup_word(word: String, context: Option<String>, offset: Option<usize>, doc_id: Option<i64>) -> $crate::LookupResult;
                sync save_correction(term: String, pinyin: String, english: String) -> ();
                sync delete_correction(term: String) -> ();
                sync add_vocab(simplified: String, traditional: String, pinyin: String, definition: String, source_doc_id: Option<i64>) -> $crate::VocabEntry;
                sync remove_vocab(id: i64) -> ();
                sync list_vocab() -> Vec<$crate::VocabEntry>;

                // Settings
                sync get_reading_settings() -> $crate::ReadingSettings;
                sync set_reading_settings(settings: $crate::ReadingSettings) -> ();
                async get_splitter_options() -> $crate::SplitterOptions;
                sync set_splitter(choice: String) -> ();

                // AI
                sync get_ai_settings() -> $crate::AiSettings;
                sync set_ai_settings(settings: $crate::AiSettings) -> ();
                async save_api_key(provider: String, key: String) -> ();
                async has_api_key(provider: String) -> bool;
                async delete_api_key(provider: String) -> ();
                async ai_chat(doc_id: Option<i64>, messages: Vec<$crate::ChatMessage>) -> String;
                async ai_use_in_sentence(word: String) -> String;
                async ai_explain_span(span: String, context: String) -> String;

                // Diagnostics
                async sidecar_health() -> $crate::serde_json::Value as "unknown";
            }
            shell {
                // Ask the user for a PDF, then Engine::import_pdf.
                import_pdf() -> $crate::LibraryEntry;
                // Engine::check_vocab_exportable, ask where to save, then
                // Engine::export_vocab_to_anki. Returns where it was saved.
                export_vocab_to_anki() -> String;
            }
        }
    };
}

/// Calls an engine method, awaiting it if it's async.
#[doc(hidden)]
#[macro_export]
macro_rules! __call_engine {
    (sync $call:expr) => {
        $call
    };
    (async $call:expr) => {
        $call.await
    };
}

/// Builds `Engine::dispatch` from the list.
macro_rules! dispatch_table {
    (
        engine { $( $kind:tt $name:ident ( $( $arg:ident : $ty:ty ),* ) -> $ret:ty $( as $ret_ts:literal )? ; )* }
        shell { $( $shell:ident ( $( $sarg:ident : $sty:ty ),* ) -> $sret:ty ; )* }
    ) => {
        impl crate::Engine {
            /// Runs the engine command `command` with its arguments as JSON
            /// (camelCase names, as the interface sends them) and returns its
            /// result as JSON. A web server routes every request through this;
            /// the desktop calls the methods directly through Tauri.
            ///
            /// Shell commands, such as `import_pdf`, aren't here: each shell
            /// writes its own.
            pub async fn dispatch(
                self: &std::sync::Arc<Self>,
                command: &str,
                args: serde_json::Value,
            ) -> Result<serde_json::Value, String> {
                // No arguments may arrive as null rather than {}.
                let args = if args.is_null() { serde_json::json!({}) } else { args };
                match command {
                    $(
                        stringify!($name) => {
                            #[derive(serde::Deserialize)]
                            #[serde(rename_all = "camelCase")]
                            struct Args { $( $arg: $ty ),* }
                            let Args { $( $arg ),* } = serde_json::from_value(args)
                                .map_err(|e| format!("bad arguments for {command}: {e}"))?;
                            let result: $ret = $crate::__call_engine!($kind self.$name($( $arg ),*))?;
                            serde_json::to_value(result).map_err(|e| e.to_string())
                        }
                    )*
                    $( stringify!($shell) => Err(format!(
                        "{command} needs the platform (a file dialog or an upload), so each shell implements it"
                    )), )*
                    _ => Err(format!("unknown command: {command}")),
                }
            }
        }

        /// Every command name, engine commands first, in list order.
        pub const COMMAND_NAMES: &[&str] = &[ $( stringify!($name), )* $( stringify!($shell), )* ];
    };
}

for_each_command!(dispatch_table);

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::COMMAND_NAMES;
    use crate::testing::{MemorySecrets, RecordedEvents};
    use crate::{Engine, EngineConfig};

    fn engine(dir: &std::path::Path) -> Arc<Engine> {
        Engine::open(
            EngineConfig {
                data_dir: dir.to_path_buf(),
                cedict_path: dir.join("missing-cedict.sqlite"),
                specialist_path: dir.join("missing-specialist.sqlite"),
            },
            Arc::new(MemorySecrets::default()),
            Arc::new(RecordedEvents::default()),
        )
        .unwrap()
    }

    /// Requests in the interface's own format reach the right method, with
    /// camelCase argument names, missing optional arguments, and no arguments.
    #[tokio::test]
    async fn dispatch_routes_json_requests() {
        let dir = std::env::temp_dir().join(format!("mm-dispatch-test-{}", uuid::Uuid::new_v4()));
        let engine = engine(&dir);

        let added = engine
            .dispatch(
                "add_vocab",
                serde_json::json!({
                    "simplified": "你好", "traditional": "你好", "pinyin": "ni3 hao3",
                    "definition": "hello", "sourceDocId": null
                }),
            )
            .await
            .unwrap();
        assert_eq!(added["simplified"], "你好");

        let listed = engine.dispatch("list_vocab", serde_json::Value::Null).await.unwrap();
        assert_eq!(listed.as_array().unwrap().len(), 1);

        // `sourceDocId` left out entirely, as `undefined` is on the wire.
        engine
            .dispatch(
                "add_vocab",
                serde_json::json!({"simplified": "中国", "traditional": "中國", "pinyin": "Zhong1 guo2", "definition": "China"}),
            )
            .await
            .unwrap();
        let id = engine.list_vocab().unwrap()[0].id;
        engine.dispatch("remove_vocab", serde_json::json!({ "id": id })).await.unwrap();
        assert_eq!(engine.list_vocab().unwrap().len(), 1);

        // `sourceDocId` really arrives: document 999 doesn't exist, so the
        // database refuses it. The snake_case spelling is ignored.
        let err = engine
            .dispatch(
                "add_vocab",
                serde_json::json!({"simplified": "一", "traditional": "一", "pinyin": "", "definition": "x", "sourceDocId": 999}),
            )
            .await
            .unwrap_err();
        assert!(err.contains("FOREIGN KEY"), "{err}");
        engine
            .dispatch(
                "add_vocab",
                serde_json::json!({"simplified": "二", "traditional": "二", "pinyin": "", "definition": "x", "source_doc_id": 999}),
            )
            .await
            .unwrap();

        let settings = engine.dispatch("get_reading_settings", serde_json::json!({})).await.unwrap();
        assert_eq!(settings["font_family"], "sans");

        let bad = engine.dispatch("remove_vocab", serde_json::json!({ "wrong": 1 })).await.unwrap_err();
        assert!(bad.contains("bad arguments for remove_vocab"), "{bad}");
        assert!(engine.dispatch("no_such_command", serde_json::json!({})).await.unwrap_err().contains("unknown"));
        assert!(engine.dispatch("import_pdf", serde_json::json!({})).await.unwrap_err().contains("each shell"));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn command_names_are_unique() {
        let mut names = COMMAND_NAMES.to_vec();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), COMMAND_NAMES.len());
        assert_eq!(COMMAND_NAMES.len(), 27);
    }
}
