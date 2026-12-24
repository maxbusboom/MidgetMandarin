//! Talks to the Python NLP sidecar over local HTTP.
//!
//! Starting and stopping the sidecar process belongs to the shell: the
//! desktop app runs it as a child process (src-tauri/src/sidecar_process.rs).

/// The port the sidecar listens on, on 127.0.0.1.
pub const SIDECAR_PORT: u16 = 7420;

async fn post_json(endpoint: &str, body: serde_json::Value) -> Result<serde_json::Value, String> {
    let url = format!("http://127.0.0.1:{SIDECAR_PORT}{endpoint}");
    let resp = reqwest::Client::new()
        .post(&url)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("sidecar request failed: {e}"))?;

    if resp.status().is_success() {
        resp.json::<serde_json::Value>().await.map_err(|e| e.to_string())
    } else {
        let detail = resp
            .json::<serde_json::Value>()
            .await
            .ok()
            .and_then(|v| v.get("detail").and_then(|d| d.as_str()).map(str::to_string))
            .unwrap_or_else(|| "sidecar request failed".to_string());
        Err(detail)
    }
}

pub struct ExtractResult {
    pub page_count: i64,
    pub text: String,
    /// Per-page interleaved text/image blocks — opaque JSON, since the
    /// frontend is the one that interprets its shape (see PLAN.md phase 2).
    pub blocks: serde_json::Value,
    /// The splitter that actually ran (see `segmenters`).
    pub segmenter: String,
}

/// `segmenter`: a local splitter name ("pkuseg", "ltp-base", "ltp-small"),
/// or None for the best one installed.
pub async fn extract_content(path: &std::path::Path, segmenter: Option<&str>) -> Result<ExtractResult, String> {
    let mut value = post_json(
        "/extract",
        serde_json::json!({ "path": path.to_string_lossy(), "segmenter": segmenter }),
    )
    .await?;
    let page_count = value["page_count"].as_i64().ok_or("sidecar response missing page_count")?;
    let text = value["text"]
        .as_str()
        .ok_or("sidecar response missing text")?
        .to_string();
    let blocks = value["blocks"].take();
    let segmenter = value["segmenter"].as_str().unwrap_or("pkuseg").to_string();
    Ok(ExtractResult { page_count, text, blocks, segmenter })
}

/// Local splitters installed in the sidecar, best first, and the one used
/// when none is named.
pub async fn segmenters() -> Result<(Vec<String>, String), String> {
    let url = format!("http://127.0.0.1:{SIDECAR_PORT}/segmenters");
    let value: serde_json::Value = reqwest::get(&url)
        .await
        .map_err(|e| format!("sidecar request failed: {e}"))?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let available = serde_json::from_value(value["available"].clone()).map_err(|e| e.to_string())?;
    let default = value["default"].as_str().unwrap_or("pkuseg").to_string();
    Ok((available, default))
}

/// Checks words from the AI splitter against `text` and returns reader
/// tokens; Err if they don't rebuild the text exactly.
pub async fn finalize(text: &str, pairs: &[(String, String)]) -> Result<serde_json::Value, String> {
    let mut value = post_json("/finalize", serde_json::json!({ "text": text, "pairs": pairs })).await?;
    Ok(value["tokens"].take())
}

/// Author-glossed terms in `text` (线粒体自噬(mitophagy)), each with its
/// candidate term boundaries for glossary::pick_term.
pub async fn extract_glossary(text: &str) -> Result<Vec<crate::glossary::ExtractedPair>, String> {
    let mut value = post_json("/glossary", serde_json::json!({ "text": text })).await?;
    serde_json::from_value(value["pairs"].take()).map_err(|e| format!("bad /glossary response: {e}"))
}

/// `overrides`: block text → tokens the app already has (the AI splitter).
pub async fn render_page(
    path: &std::path::Path,
    page_number: i64,
    dpi: u32,
    segmenter: Option<&str>,
    overrides: Option<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    post_json(
        "/page",
        serde_json::json!({
            "path": path.to_string_lossy(),
            "page_number": page_number,
            "dpi": dpi,
            "segmenter": segmenter,
            "overrides": overrides,
        }),
    )
    .await
}

pub async fn export_anki(
    words: serde_json::Value,
    deck_name: &str,
    output_path: &std::path::Path,
) -> Result<(), String> {
    post_json(
        "/export_anki",
        serde_json::json!({
            "words": words,
            "deck_name": deck_name,
            "output_path": output_path.to_string_lossy(),
        }),
    )
    .await?;
    Ok(())
}

pub async fn health_check() -> Result<serde_json::Value, String> {
    let url = format!("http://127.0.0.1:{SIDECAR_PORT}/health");

    // The sidecar takes a moment to boot (Python interpreter + FastAPI/uvicorn
    // startup), so retry briefly instead of failing on the first attempt.
    let mut last_err = String::new();
    for _ in 0..60 {
        match reqwest::get(&url).await {
            Ok(resp) => {
                return resp
                    .json::<serde_json::Value>()
                    .await
                    .map_err(|e| e.to_string());
            }
            Err(e) => {
                last_err = e.to_string();
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            }
        }
    }
    Err(format!("sidecar not reachable at {url}: {last_err}"))
}
