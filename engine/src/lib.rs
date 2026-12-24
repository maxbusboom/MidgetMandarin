//! Midget Mandarin's engine: everything the app does, with no UI shell.
//!
//! The desktop app (src-tauri) and, later, a web server are thin shells
//! around one `Engine` (docs/desktop-and-web.md). The engine never touches a
//! window, a dialog or the OS keychain. Where it needs the platform, the
//! shell supplies it:
//!
//! - `Events`: telling every open window that something changed;
//! - `Secrets`: where AI API keys are kept;
//! - `EngineConfig`: where data lives and where the dictionaries are.
//!
//! Each public method on `Engine` backs one command the interface calls
//! (src/platform/types.ts). The methods live next to their logic, one
//! `impl Engine` block per module.

mod ai;
mod anki;
mod cedict;
mod commands;
mod db;
mod glossary;
mod library;
mod lookup;
mod settings;
pub mod sidecar;
mod specialist;
mod splitter;
pub mod typescript;
mod vocab;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use rusqlite::Connection;

// For the command list's macros, which name these from other crates.
pub use serde_json;

pub use ai::{AiSettings, ChatMessage};
pub use commands::COMMAND_NAMES;
pub use library::{DocumentText, ImportOutcome, LibraryEntry};
pub use lookup::LookupResult;
pub use settings::ReadingSettings;
pub use splitter::SplitterOptions;
pub use vocab::VocabEntry;

/// Sends an app-wide event to every open window, such as
/// "ai-split-progress". The interface subscribes with `platform.on`.
pub trait Events: Send + Sync {
    fn emit(&self, event: &str, payload: serde_json::Value);
}

/// Stores small secrets, such as an AI provider's API key, by name.
///
/// Calls may block for a long time: the macOS keychain can stop and ask the
/// user. The engine only ever calls these on a background thread, never
/// while holding a lock, and remembers each answer for the session (see
/// `Engine::secret`).
pub trait Secrets: Send + Sync {
    /// Ok(None) when nothing is stored under `name`.
    fn get(&self, name: &str) -> Result<Option<String>, String>;
    fn set(&self, name: &str, value: &str) -> Result<(), String>;
    /// Deleting something that isn't stored is not an error.
    fn delete(&self, name: &str) -> Result<(), String>;
}

/// Where the engine keeps and finds its files.
pub struct EngineConfig {
    /// The user's data: the database, and imported PDFs under `library/`.
    pub data_dir: PathBuf,
    /// CC-CEDICT, built by scripts/build-dictionaries.sh. If missing, lookups
    /// report it instead of the app failing to start.
    pub cedict_path: PathBuf,
    /// The specialist dictionary layer. Optional: lookups skip it if missing.
    pub specialist_path: PathBuf,
}

pub struct Engine {
    db: Mutex<Connection>,
    cedict: Mutex<Option<Connection>>,
    specialist: Mutex<Option<Connection>>,
    data_dir: PathBuf,
    secrets: Arc<dyn Secrets>,
    /// Secrets read or written this session: name → value, None if there
    /// is none. An async lock, so callers wait for a pending read (such as
    /// a keychain prompt) without blocking a thread, and without a second
    /// prompt.
    secret_cache: tokio::sync::Mutex<HashMap<String, Option<String>>>,
    events: Arc<dyn Events>,
}

impl Engine {
    /// Opens (and if needed creates) the user's database, and the
    /// dictionaries if they exist.
    pub fn open(config: EngineConfig, secrets: Arc<dyn Secrets>, events: Arc<dyn Events>) -> Result<Arc<Self>, String> {
        let conn = db::open(&config.data_dir).map_err(|e| format!("couldn't open the app database: {e}"))?;
        Ok(Arc::new(Self {
            db: Mutex::new(conn),
            cedict: Mutex::new(cedict::open(&config.cedict_path)),
            specialist: Mutex::new(specialist::open(&config.specialist_path)),
            data_dir: config.data_dir,
            secrets,
            secret_cache: tokio::sync::Mutex::new(HashMap::new()),
            events,
        }))
    }

    /// The secret stored under `name`, read on a background thread the first
    /// time and remembered afterwards. Never call it while holding `db`.
    /// A failed read (the user refused the keychain prompt, say) isn't
    /// remembered, so the next call asks again.
    pub(crate) async fn secret(&self, name: &str) -> Result<Option<String>, String> {
        let mut cache = self.secret_cache.lock().await;
        if let Some(value) = cache.get(name) {
            return Ok(value.clone());
        }
        let secrets = Arc::clone(&self.secrets);
        let key = name.to_string();
        let value = tokio::task::spawn_blocking(move || secrets.get(&key)).await.map_err(|e| e.to_string())??;
        cache.insert(name.to_string(), value.clone());
        Ok(value)
    }

    pub(crate) async fn set_secret(&self, name: &str, value: &str) -> Result<(), String> {
        let mut cache = self.secret_cache.lock().await;
        let secrets = Arc::clone(&self.secrets);
        let (key, val) = (name.to_string(), value.to_string());
        tokio::task::spawn_blocking(move || secrets.set(&key, &val)).await.map_err(|e| e.to_string())??;
        cache.insert(name.to_string(), Some(value.to_string()));
        Ok(())
    }

    pub(crate) async fn delete_secret(&self, name: &str) -> Result<(), String> {
        let mut cache = self.secret_cache.lock().await;
        let secrets = Arc::clone(&self.secrets);
        let key = name.to_string();
        tokio::task::spawn_blocking(move || secrets.delete(&key)).await.map_err(|e| e.to_string())??;
        cache.insert(name.to_string(), None);
        Ok(())
    }

    fn emit(&self, event: &str, payload: impl serde::Serialize) {
        if let Ok(value) = serde_json::to_value(payload) {
            self.events.emit(event, value);
        }
    }

    /// Whether the Python sidecar is up, retrying briefly while it starts.
    pub async fn sidecar_health(&self) -> Result<serde_json::Value, String> {
        sidecar::health_check().await
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::Mutex;

    /// A file under the repository's data/ folder, for tests that use the
    /// real built dictionaries.
    pub fn repo_data(rel: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data").join(rel)
    }

    #[derive(Default)]
    pub struct MemorySecrets(pub Mutex<HashMap<String, String>>);

    impl super::Secrets for MemorySecrets {
        fn get(&self, name: &str) -> Result<Option<String>, String> {
            Ok(self.0.lock().unwrap().get(name).cloned())
        }
        fn set(&self, name: &str, value: &str) -> Result<(), String> {
            self.0.lock().unwrap().insert(name.into(), value.into());
            Ok(())
        }
        fn delete(&self, name: &str) -> Result<(), String> {
            self.0.lock().unwrap().remove(name);
            Ok(())
        }
    }

    /// Records every event, in order.
    #[derive(Default)]
    pub struct RecordedEvents(pub Mutex<Vec<(String, serde_json::Value)>>);

    impl super::Events for RecordedEvents {
        fn emit(&self, event: &str, payload: serde_json::Value) {
            self.0.lock().unwrap().push((event.into(), payload));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    /// The engine works end to end with a shell's own Events and Secrets,
    /// without the sidecar or any dictionary.
    #[tokio::test]
    async fn engine_runs_with_injected_platform() {
        let dir = std::env::temp_dir().join(format!("mm-engine-test-{}", uuid::Uuid::new_v4()));
        let secrets = Arc::new(MemorySecrets::default());
        let events = Arc::new(RecordedEvents::default());
        let engine = Engine::open(
            EngineConfig {
                data_dir: dir.clone(),
                cedict_path: dir.join("missing-cedict.sqlite"),
                specialist_path: dir.join("missing-specialist.sqlite"),
            },
            secrets.clone(),
            events.clone(),
        )
        .unwrap();

        assert!(dir.join("midget-mandarin.sqlite").exists());

        engine.add_vocab("你好".into(), "你好".into(), "ni3 hao3".into(), "hello".into(), None).unwrap();
        assert_eq!(engine.list_vocab().unwrap().len(), 1);

        engine.save_api_key("anthropic".into(), "sk-test".into()).await.unwrap();
        assert!(engine.has_api_key("anthropic".into()).await.unwrap());
        assert_eq!(secrets.get("anthropic").unwrap().as_deref(), Some("sk-test"));
        engine.delete_api_key("anthropic".into()).await.unwrap();
        assert!(!engine.has_api_key("anthropic".into()).await.unwrap());

        engine.set_splitter("pkuseg".into()).unwrap();
        assert_eq!(
            events.0.lock().unwrap().as_slice(),
            &[("splitter-changed".to_string(), serde_json::json!("pkuseg"))]
        );
        assert!(engine.set_splitter("nonsense".into()).is_err());

        let missing = engine.lookup_word("你好".into(), None, None, None).unwrap_err();
        assert!(missing.contains("CC-CEDICT"));

        std::fs::remove_dir_all(&dir).ok();
    }

    /// A keychain that blocks until released, like a prompt the user hasn't
    /// answered, and counts how often it's asked.
    struct PromptingSecrets {
        calls: std::sync::atomic::AtomicUsize,
        answer: Mutex<std::sync::mpsc::Receiver<()>>,
    }

    impl Secrets for PromptingSecrets {
        fn get(&self, _: &str) -> Result<Option<String>, String> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.answer.lock().unwrap().recv().map_err(|e| e.to_string())?;
            Ok(Some("sk-test".into()))
        }
        fn set(&self, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn delete(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
    }

    /// While a keychain prompt is open, the rest of the engine keeps working,
    /// and two requests for the same key share the one prompt.
    #[tokio::test]
    async fn keychain_prompt_blocks_nothing_else() {
        use std::sync::atomic::Ordering;
        let dir = std::env::temp_dir().join(format!("mm-engine-test-{}", uuid::Uuid::new_v4()));
        let (answer, waiting) = std::sync::mpsc::channel();
        let secrets = Arc::new(PromptingSecrets { calls: 0.into(), answer: Mutex::new(waiting) });
        let engine = Engine::open(
            EngineConfig {
                data_dir: dir.clone(),
                cedict_path: dir.join("missing-cedict.sqlite"),
                specialist_path: dir.join("missing-specialist.sqlite"),
            },
            secrets.clone(),
            Arc::new(RecordedEvents::default()),
        )
        .unwrap();

        let first = tokio::spawn({
            let engine = Arc::clone(&engine);
            async move { engine.has_api_key("anthropic".into()).await }
        });
        let second = tokio::spawn({
            let engine = Arc::clone(&engine);
            async move { engine.has_api_key("anthropic".into()).await }
        });
        let started = std::time::Instant::now();
        while secrets.calls.load(Ordering::SeqCst) == 0 {
            assert!(started.elapsed().as_secs() < 5, "the keychain was never asked");
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }

        // The prompt is open. The database and settings still answer at once.
        engine.add_vocab("你好".into(), "你好".into(), "ni3 hao3".into(), "hello".into(), None).unwrap();
        assert_eq!(engine.list_vocab().unwrap().len(), 1);
        assert!(!engine.get_ai_settings().unwrap().enabled);

        answer.send(()).unwrap();
        assert!(first.await.unwrap().unwrap());
        assert!(second.await.unwrap().unwrap());
        assert_eq!(secrets.calls.load(Ordering::SeqCst), 1, "the second request should reuse the first answer");

        std::fs::remove_dir_all(&dir).ok();
    }
}
