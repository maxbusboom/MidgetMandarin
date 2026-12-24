//! The desktop's commands, built from the engine's one command list
//! (engine/src/commands.rs).
//!
//! - Engine commands are generated below: each is a `#[tauri::command]` that
//!   calls the `Engine` method of the same name with the same arguments.
//!   Tauri maps the interface's camelCase names (`pageNumber`) to them.
//! - Shell commands are written by hand at the bottom, because they need the
//!   desktop: they show a native file dialog, then hand the chosen path to
//!   the engine. The list names them, so leaving one out won't compile.
//!
//! Every command is `async`. Tauri runs a plain `fn` command on the main
//! thread, so one that waited (on the database lock, or on a keychain
//! prompt) would freeze every window until it finished. Async commands run
//! on background threads.

use std::path::PathBuf;
use std::sync::Arc;

use engine::{Engine, LibraryEntry};
use tauri::{AppHandle, Runtime, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

type Eng<'a> = State<'a, Arc<Engine>>;

macro_rules! tauri_commands {
    (
        engine { $( $kind:tt $name:ident ( $( $arg:ident : $ty:ty ),* ) -> $ret:ty $( as $ret_ts:literal )? ; )* }
        shell { $( $shell:ident ( $( $sarg:ident : $sty:ty ),* ) -> $sret:ty ; )* }
    ) => {
        /// One wrapper per engine command.
        pub mod generated {
            use super::*;

            $(
                #[tauri::command]
                pub async fn $name( $( $arg: $ty, )* engine: Eng<'_> ) -> Result<$ret, String> {
                    engine::__call_engine!($kind engine.inner().$name($( $arg ),*))
                }
            )*
        }

        /// Every command, for `tauri::Builder::invoke_handler`. Generic over
        /// the runtime so tests can drive it with Tauri's mock runtime.
        pub fn handler<R: Runtime>() -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
            tauri::generate_handler![ $( generated::$name, )* $( $shell, )* ]
        }
    };
}

engine::for_each_command!(tauri_commands);

// --- Shell commands ------------------------------------------------------------

/// Runs a blocking native file dialog off the async runtime.
async fn dialog_path<R: Runtime>(
    app: &AppHandle<R>,
    show: impl FnOnce(&AppHandle<R>) -> Option<FilePath> + Send + 'static,
) -> Result<Option<PathBuf>, String> {
    let app = app.clone();
    let picked = tokio::task::spawn_blocking(move || show(&app)).await.map_err(|e| e.to_string())?;
    picked.map(|p| p.into_path().map_err(|e| e.to_string())).transpose()
}

#[tauri::command]
pub async fn import_pdf<R: Runtime>(app: AppHandle<R>, engine: Eng<'_>) -> Result<LibraryEntry, String> {
    let picked = dialog_path(&app, |app| app.dialog().file().add_filter("PDF", &["pdf"]).blocking_pick_file()).await?;
    let Some(path) = picked else {
        return Err("no file selected".into());
    };
    engine.import_pdf(&path).await
}

#[tauri::command]
pub async fn export_vocab_to_anki<R: Runtime>(app: AppHandle<R>, engine: Eng<'_>) -> Result<String, String> {
    engine.check_vocab_exportable()?;
    let picked = dialog_path(&app, |app| {
        app.dialog()
            .file()
            .add_filter("Anki Deck", &["apkg"])
            .set_file_name("midget-mandarin-vocab.apkg")
            .blocking_save_file()
    })
    .await?;
    let Some(path) = picked else {
        return Err("no destination selected".into());
    };
    engine.export_vocab_to_anki(&path).await
}

#[cfg(test)]
mod tests {
    //! Drives the generated commands through Tauri's own IPC, with its mock
    //! runtime, exactly as the interface calls them: camelCase arguments,
    //! missing optional ones, and the error path.

    use std::sync::Arc;

    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY};
    use tauri::webview::InvokeRequest;
    use tauri::{Manager, WebviewWindow, WebviewWindowBuilder};

    struct NoSecrets;
    impl engine::Secrets for NoSecrets {
        fn get(&self, _: &str) -> Result<Option<String>, String> {
            Ok(None)
        }
        fn set(&self, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn delete(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
    }

    struct NoEvents;
    impl engine::Events for NoEvents {
        fn emit(&self, _: &str, _: serde_json::Value) {}
    }

    fn webview(dir: &std::path::Path) -> WebviewWindow<MockRuntime> {
        let engine = engine::Engine::open(
            engine::EngineConfig {
                data_dir: dir.to_path_buf(),
                cedict_path: dir.join("missing.sqlite"),
                specialist_path: dir.join("missing.sqlite"),
            },
            Arc::new(NoSecrets),
            Arc::new(NoEvents),
        )
        .unwrap();
        let app = mock_builder()
            .invoke_handler(super::handler())
            .build(mock_context(noop_assets()))
            .unwrap();
        app.manage(engine);
        WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap()
    }

    fn call(webview: &WebviewWindow<MockRuntime>, cmd: &str, args: serde_json::Value) -> Result<serde_json::Value, serde_json::Value> {
        get_ipc_response(
            webview,
            InvokeRequest {
                cmd: cmd.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: "tauri://localhost".parse().unwrap(),
                body: InvokeBody::Json(args),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        )
        .map(|body| body.deserialize().unwrap())
    }

    #[test]
    fn generated_commands_answer_the_interface() {
        let dir = std::env::temp_dir().join(format!("mm-tauri-test-{}", uuid_like()));
        let webview = webview(&dir);

        let added = call(
            &webview,
            "add_vocab",
            serde_json::json!({"simplified": "你好", "traditional": "你好", "pinyin": "ni3 hao3", "definition": "hello", "sourceDocId": null}),
        )
        .unwrap();
        assert_eq!(added["simplified"], "你好");

        // `sourceDocId` left out, as `undefined` is.
        call(
            &webview,
            "add_vocab",
            serde_json::json!({"simplified": "中国", "traditional": "中國", "pinyin": "Zhong1 guo2", "definition": "China"}),
        )
        .unwrap();
        let listed = call(&webview, "list_vocab", serde_json::json!({})).unwrap();
        assert_eq!(listed.as_array().unwrap().len(), 2);

        call(&webview, "remove_vocab", serde_json::json!({ "id": added["id"] })).unwrap();
        assert_eq!(call(&webview, "list_vocab", serde_json::json!({})).unwrap().as_array().unwrap().len(), 1);

        // Two-word argument names must arrive camelCase. Document 999 doesn't
        // exist, so the database refuses it only if `sourceDocId` got through;
        // the snake_case spelling isn't an argument name, so it's ignored.
        let word = |simplified: &str| serde_json::json!({"simplified": simplified, "traditional": simplified, "pinyin": "", "definition": "x"});
        let mut camel = word("一");
        camel["sourceDocId"] = serde_json::json!(999);
        let err = call(&webview, "add_vocab", camel).unwrap_err();
        assert!(err.as_str().unwrap().contains("FOREIGN KEY"), "{err}");
        let mut snake = word("二");
        snake["source_doc_id"] = serde_json::json!(999);
        call(&webview, "add_vocab", snake).unwrap();

        // An object argument round-trips.
        let settings = call(&webview, "get_reading_settings", serde_json::json!({})).unwrap();
        let mut changed = settings.clone();
        changed["font_size"] = serde_json::json!(22.0);
        call(&webview, "set_reading_settings", serde_json::json!({ "settings": changed })).unwrap();
        assert_eq!(call(&webview, "get_reading_settings", serde_json::json!({})).unwrap()["font_size"], 22.0);

        // Engine errors come back as the error, not a crash.
        let err = call(&webview, "set_splitter", serde_json::json!({ "choice": "nonsense" })).unwrap_err();
        assert!(err.as_str().unwrap().contains("unknown splitter"), "{err}");
        let err = call(&webview, "lookup_word", serde_json::json!({ "word": "你好" })).unwrap_err();
        assert!(err.as_str().unwrap().contains("CC-CEDICT"), "{err}");

        std::fs::remove_dir_all(&dir).ok();
    }

    fn uuid_like() -> String {
        format!("{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos())
    }
}
