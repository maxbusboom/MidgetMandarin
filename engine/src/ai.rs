//! BYOK AI features (PLAN.md phase 5): a thin provider abstraction over
//! Anthropic/OpenAI, key storage through the shell's Secrets (the OS keychain
//! on desktop), document-scoped chat, "use in
//! a sentence", and a segmentation-fallback for spans jieba+CEDICT couldn't
//! resolve. Nothing here ever runs unless the user turns AI on and supplies
//! their own key — `require_enabled` gates every command before any key
//! lookup or network call happens.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::Engine;

const SETTINGS_KEY: &str = "ai_settings";
const MAX_CONTEXT_CHARS: usize = 8000;

#[derive(Serialize, Deserialize, Clone, Debug, TS)]
pub struct AiSettings {
    pub enabled: bool,
    #[ts(type = "\"anthropic\" | \"openai\"")]
    pub provider: String,
    pub model: String,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: "anthropic".into(),
            model: "claude-haiku-4-5-20251001".into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, TS)]
pub struct ChatMessage {
    #[ts(type = "\"user\" | \"assistant\"")]
    pub role: String,
    pub content: String,
}

fn read_settings(conn: &Connection) -> AiSettings {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", [SETTINGS_KEY], |row| {
        row.get::<_, String>(0)
    })
    .ok()
    .and_then(|s| serde_json::from_str(&s).ok())
    .unwrap_or_default()
}

fn write_settings(conn: &Connection, settings: &AiSettings) -> Result<(), String> {
    let json = serde_json::to_string(settings).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![SETTINGS_KEY, json],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn require_enabled(conn: &Connection) -> Result<AiSettings, String> {
    let settings = read_settings(conn);
    if !settings.enabled {
        return Err("AI features are turned off — enable them in AI Settings.".into());
    }
    Ok(settings)
}

fn truncate_context(text: &str) -> String {
    if text.chars().count() <= MAX_CONTEXT_CHARS {
        text.to_string()
    } else {
        let truncated: String = text.chars().take(MAX_CONTEXT_CHARS).collect();
        format!("{truncated}\n\n[...document truncated to fit the model's context window...]")
    }
}

// API keys are stored under the provider's name ("anthropic", "openai").

impl Engine {
    /// The saved key for `provider`, or the message to show if there isn't one.
    async fn api_key(&self, provider: &str) -> Result<String, String> {
        match self.secret(provider).await {
            Ok(Some(key)) => Ok(key),
            _ => Err("No API key saved for this provider — add one in AI Settings.".to_string()),
        }
    }
}

#[async_trait::async_trait]
trait Provider {
    async fn chat(
        &self,
        api_key: &str,
        model: &str,
        system: &str,
        messages: &[ChatMessage],
        max_tokens: u32,
    ) -> Result<String, String>;
}

struct AnthropicProvider;

#[async_trait::async_trait]
impl Provider for AnthropicProvider {
    async fn chat(
        &self,
        api_key: &str,
        model: &str,
        system: &str,
        messages: &[ChatMessage],
        max_tokens: u32,
    ) -> Result<String, String> {
        let body = serde_json::json!({
            "model": model,
            "max_tokens": max_tokens,
            "system": system,
            "messages": messages.iter().map(|m| serde_json::json!({"role": m.role, "content": m.content})).collect::<Vec<_>>(),
        });
        let resp = reqwest::Client::new()
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Anthropic request failed: {e}"))?;

        let status = resp.status();
        let value: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            let msg = value["error"]["message"].as_str().unwrap_or("request failed");
            return Err(format!("Anthropic error: {msg}"));
        }
        value["content"][0]["text"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| "unexpected Anthropic response shape".to_string())
    }
}

struct OpenAiProvider;

#[async_trait::async_trait]
impl Provider for OpenAiProvider {
    async fn chat(
        &self,
        api_key: &str,
        model: &str,
        system: &str,
        messages: &[ChatMessage],
        max_tokens: u32,
    ) -> Result<String, String> {
        let mut all_messages = vec![serde_json::json!({"role": "system", "content": system})];
        all_messages.extend(messages.iter().map(|m| serde_json::json!({"role": m.role, "content": m.content})));
        let body = serde_json::json!({
            "model": model,
            "messages": all_messages,
            "max_completion_tokens": max_tokens,
        });

        let resp = reqwest::Client::new()
            .post("https://api.openai.com/v1/chat/completions")
            .bearer_auth(api_key)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("OpenAI request failed: {e}"))?;

        let status = resp.status();
        let value: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            let msg = value["error"]["message"].as_str().unwrap_or("request failed");
            return Err(format!("OpenAI error: {msg}"));
        }
        value["choices"][0]["message"]["content"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| "unexpected OpenAI response shape".to_string())
    }
}

fn provider_for(name: &str) -> Result<Box<dyn Provider + Send + Sync>, String> {
    match name {
        "anthropic" => Ok(Box::new(AnthropicProvider)),
        "openai" => Ok(Box::new(OpenAiProvider)),
        other => Err(format!("unknown AI provider: {other}")),
    }
}

impl Engine {
    pub fn get_ai_settings(&self) -> Result<AiSettings, String> {
        let conn = self.db.lock().unwrap();
        Ok(read_settings(&conn))
    }

    pub fn set_ai_settings(&self, settings: AiSettings) -> Result<(), String> {
        let conn = self.db.lock().unwrap();
        write_settings(&conn, &settings)
    }

    pub async fn save_api_key(&self, provider: String, key: String) -> Result<(), String> {
        self.set_secret(&provider, &key).await
    }

    pub async fn has_api_key(&self, provider: String) -> Result<bool, String> {
        Ok(self.secret(&provider).await?.is_some())
    }

    pub async fn delete_api_key(&self, provider: String) -> Result<(), String> {
        self.delete_secret(&provider).await
    }

    pub async fn ai_chat(&self, doc_id: Option<i64>, messages: Vec<ChatMessage>) -> Result<String, String> {
        let (settings, doc_text) = {
            let conn = self.db.lock().unwrap();
            let settings = require_enabled(&conn)?;
            let doc_text = doc_id.and_then(|id| {
                conn.query_row("SELECT extracted_text FROM library WHERE id = ?1", [id], |row| row.get::<_, String>(0))
                    .ok()
            });
            (settings, doc_text)
        };

        let api_key = self.api_key(&settings.provider).await?;
        let provider = provider_for(&settings.provider)?;

        let system = match doc_text {
            Some(text) => format!(
                "You are a helpful assistant for a Mandarin Chinese reading app. The user is reading \
                 the document below. Answer questions about it, and help explain vocabulary, grammar, \
                 and meaning. Keep answers concise.\n\n--- Document ---\n{}",
                truncate_context(&text)
            ),
            None => "You are a helpful assistant for a Mandarin Chinese reading app. Keep answers concise.".to_string(),
        };

        provider.chat(&api_key, &settings.model, &system, &messages, 1024).await
    }

    pub async fn ai_use_in_sentence(&self, word: String) -> Result<String, String> {
        let settings = {
            let conn = self.db.lock().unwrap();
            require_enabled(&conn)?
        };
        let api_key = self.api_key(&settings.provider).await?;
        let provider = provider_for(&settings.provider)?;

        let system = "You are a helpful assistant for a Mandarin Chinese learner. Given a word, write \
                      one natural example sentence in Chinese using it, then give an English translation \
                      on the next line. Keep it short and beginner-friendly."
            .to_string();
        let messages = vec![ChatMessage { role: "user".into(), content: format!("Word: {word}") }];

        provider.chat(&api_key, &settings.model, &system, &messages, 1024).await
    }

    /// Segmentation fallback: triggered from the frontend specifically when
    /// jieba+CEDICT couldn't resolve a clicked span (no dictionary entry found)
    /// — a real, detectable proxy for "low confidence" since jieba itself
    /// exposes no confidence score. Common on poetry/classical Chinese/names.
    pub async fn ai_explain_span(&self, span: String, context: String) -> Result<String, String> {
        let settings = {
            let conn = self.db.lock().unwrap();
            require_enabled(&conn)?
        };
        let api_key = self.api_key(&settings.provider).await?;
        let provider = provider_for(&settings.provider)?;

        let system = "You are a Mandarin Chinese dictionary assistant. The user's word segmenter and \
                      dictionary couldn't resolve a span of text, which sometimes happens with classical \
                      Chinese, poetry, or names. Given the span and its surrounding sentence, identify \
                      what it most likely means (breaking it into the correct word(s) if the segmentation \
                      was wrong), and give pinyin and a brief definition/explanation."
            .to_string();
        let messages = vec![ChatMessage {
            role: "user".into(),
            content: format!("Span: {span}\nSentence: {context}"),
        }];

        provider.chat(&api_key, &settings.model, &system, &messages, 1024).await
    }
}

// ---------------------------------------------------------------------------
// Word splitting (Settings → Word splitter → "Your AI model"); the job that
// drives it is splitter.rs.

/// What a split request needs, gathered while the DB lock is held so the
/// network call can run without it.
pub(crate) struct AiConfig {
    pub provider: String,
    pub model: String,
    api_key: String,
}

impl AiConfig {
    /// Cache key: results from one model are kept apart from another's.
    pub fn model_key(&self) -> String {
        format!("{}:{}", self.provider, self.model)
    }
}

impl Engine {
    /// AI turned on and a key saved — doesn't touch the network.
    pub(crate) async fn ai_config(&self) -> Result<AiConfig, String> {
        let settings = {
            let conn = self.db.lock().unwrap();
            require_enabled(&conn)?
        };
        let api_key = self.api_key(&settings.provider).await?;
        Ok(AiConfig { provider: settings.provider, model: settings.model, api_key })
    }

    /// (enabled, has key, provider, model) for the settings screens.
    pub(crate) async fn ai_status(&self) -> (bool, bool, String, String) {
        let settings = {
            let conn = self.db.lock().unwrap();
            read_settings(&conn)
        };
        let has_key = matches!(self.secret(&settings.provider).await, Ok(Some(_)));
        (settings.enabled, has_key, settings.provider, settings.model)
    }
}

/// The cache key for the model currently chosen, without reading the API key
/// from Secrets (see AiConfig::model_key).
pub(crate) fn current_model_key(conn: &Connection) -> String {
    let settings = read_settings(conn);
    format!("{}:{}", settings.provider, settings.model)
}

const SPLIT_SYSTEM: &str = "You split Chinese text into words and tag each word's part of speech, \
for a reading app for learners of Chinese. Read each piece as a whole and decide every word \
boundary from its meaning in context.

Rules:
- Use the input characters exactly, in order: joining your words must give back the piece \
  exactly (whitespace aside). Never correct, convert, normalise, translate or drop anything, \
  including punctuation, digits and Latin letters.
- Keep technical terms, names and fixed expressions together as single words when that is \
  how they are read (线粒体, 恶性肿瘤, 幽门螺杆菌, 乌鲁木齐); split ordinary phrases into their words.
- Tag each word with one of: n noun (also names, places, organisations, time words, and \
  localisers such as 上 中 里), v verb (also modal verbs such as 能 会 要, and 得 meaning \
  \"must\"), a adjective (also non-predicate adjectives such as 恶性 随机), d adverb, \
  r pronoun or demonstrative, m numeral, q measure word, p preposition, c conjunction, \
  u particle (的 地 得 了 着 过 吗 呢 吧 啊 and similar), e interjection, o onomatopoeia, \
  w punctuation, x anything not Chinese (Latin letters, digits, symbols).
- Give an idiom or set phrase the part of speech it plays in the sentence.

Reply with JSON only, no commentary: {\"words\": [[\"word/tag\", ...], ...]} with one \
array per input piece, in the same order.";

/// Splits each piece into (word, tag) pairs with the user's AI model. A
/// piece whose words don't rebuild it (whitespace aside) comes back None;
/// Err only when the request itself fails (no network, bad key, …).
pub(crate) async fn split_pieces(cfg: &AiConfig, pieces: &[String]) -> Result<Vec<Option<Vec<(String, String)>>>, String> {
    let provider = provider_for(&cfg.provider)?;
    let input = serde_json::json!({ "pieces": pieces }).to_string();
    let messages = vec![ChatMessage { role: "user".into(), content: input }];
    let chars: usize = pieces.iter().map(|p| p.chars().count()).sum();
    // "word/tag" plus JSON quoting is a few tokens per character.
    let max_tokens = (chars as u32 * 4 + 512).clamp(1024, 16000);
    let reply = provider.chat(&cfg.api_key, &cfg.model, SPLIT_SYSTEM, &messages, max_tokens).await?;
    Ok(parse_split_reply(&reply, pieces))
}

fn parse_split_reply(reply: &str, pieces: &[String]) -> Vec<Option<Vec<(String, String)>>> {
    let none = || vec![None; pieces.len()];
    // Models sometimes wrap JSON in a code fence or a sentence.
    let (Some(start), Some(end)) = (reply.find('{'), reply.rfind('}')) else {
        return none();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&reply[start..=end]) else {
        return none();
    };
    let Some(lists) = value["words"].as_array() else {
        return none();
    };
    pieces
        .iter()
        .enumerate()
        .map(|(i, piece)| {
            let words = lists.get(i)?.as_array()?;
            let pairs: Vec<(String, String)> = words
                .iter()
                .filter_map(|w| w.as_str())
                .map(|w| match w.rsplit_once('/') {
                    Some((word, tag)) if !word.is_empty() && tag.chars().all(|c| c.is_ascii_lowercase()) && !tag.is_empty() => {
                        (word.to_string(), tag.to_string())
                    }
                    _ => (w.to_string(), "x".to_string()),
                })
                .collect();
            let joined: String = pairs.iter().map(|(w, _)| w.as_str()).collect::<String>();
            let strip = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
            (strip(&joined) == strip(piece)).then_some(pairs)
        })
        .collect()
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
    fn ai_settings_round_trip() {
        let conn = test_db();
        assert!(!read_settings(&conn).enabled, "AI should default to off");

        let custom = AiSettings { enabled: true, provider: "openai".into(), model: "gpt-4o-mini".into() };
        write_settings(&conn, &custom).unwrap();
        let read = read_settings(&conn);
        assert!(read.enabled);
        assert_eq!(read.provider, "openai");
        assert_eq!(read.model, "gpt-4o-mini");
    }

    #[test]
    fn require_enabled_blocks_when_off_by_default() {
        let conn = test_db();
        let err = require_enabled(&conn).unwrap_err();
        assert!(err.contains("turned off"));
    }

    #[test]
    fn require_enabled_passes_through_settings_when_on() {
        let conn = test_db();
        write_settings(&conn, &AiSettings { enabled: true, provider: "anthropic".into(), model: "m".into() }).unwrap();
        let settings = require_enabled(&conn).unwrap();
        assert_eq!(settings.provider, "anthropic");
    }

    #[test]
    fn truncate_context_leaves_short_text_untouched() {
        let text = "你好世界";
        assert_eq!(truncate_context(text), text);
    }

    #[test]
    fn truncate_context_truncates_long_text() {
        let text = "字".repeat(MAX_CONTEXT_CHARS + 500);
        let result = truncate_context(&text);
        assert!(result.contains("truncated"));
        assert!(result.chars().count() < text.chars().count());
    }

    #[test]
    fn provider_for_rejects_unknown_names() {
        assert!(provider_for("anthropic").is_ok());
        assert!(provider_for("openai").is_ok());
        assert!(provider_for("not-a-real-provider").is_err());
    }

    #[test]
    fn split_reply_parses_and_validates_each_piece() {
        let pieces = vec!["他从小学钢琴。".to_string(), "门把手坏了".to_string(), "abc".to_string()];
        let reply = "```json\n{\"words\": [[\"他/r\", \"从小/d\", \"学/v\", \"钢琴/n\", \"。/w\"], \
                     [\"门/n\", \"把手/n\", \"坏/v\"], [\"1/2/x\"]]}\n```";
        let out = parse_split_reply(reply, &pieces);
        assert_eq!(out[0].as_ref().unwrap()[1], ("从小".to_string(), "d".to_string()));
        assert!(out[1].is_none(), "dropped 了 must be rejected");
        assert!(out[2].is_none());
        assert_eq!(parse_split_reply("sorry, no", &pieces), vec![None, None, None]);
    }
}
