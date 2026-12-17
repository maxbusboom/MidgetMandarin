mod ai;
mod anki;
mod cedict;
mod db;
mod glossary;
mod library;
mod lookup;
mod settings;
mod sidecar;
mod specialist;
mod splitter;
mod vocab;

use std::sync::Mutex;

use rusqlite::Connection;
use tauri::Manager;

pub struct AppDb(pub Mutex<Connection>);

#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[tauri::command]
async fn sidecar_health() -> Result<serde_json::Value, String> {
    sidecar::health_check().await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(sidecar::SidecarProcess(Mutex::new(None)))
        .setup(|app| {
            let resource_dir = app.path().resource_dir()?;
            app.manage(cedict::CedictDb(Mutex::new(cedict::open(&resource_dir))));
            app.manage(specialist::SpecialistDb(Mutex::new(specialist::open(&resource_dir))));

            let app_data_dir = app.path().app_data_dir()?;
            let conn = db::open(&app_data_dir)?;
            app.manage(AppDb(Mutex::new(conn)));

            let child = sidecar::spawn(&resource_dir).expect("failed to spawn NLP sidecar");
            let state = app.state::<sidecar::SidecarProcess>();
            *state.0.lock().unwrap() = Some(child);

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            greet,
            sidecar_health,
            library::import_pdf,
            library::import_pdf_paths,
            library::get_thumbnail,
            library::list_library,
            library::get_document,
            library::get_page_image,
            library::delete_document,
            lookup::lookup_word,
            glossary::save_correction,
            glossary::delete_correction,
            vocab::add_vocab,
            vocab::remove_vocab,
            vocab::list_vocab,
            settings::get_reading_settings,
            settings::set_reading_settings,
            anki::export_vocab_to_anki,
            ai::get_ai_settings,
            ai::set_ai_settings,
            ai::save_api_key,
            ai::has_api_key,
            ai::delete_api_key,
            ai::ai_chat,
            ai::ai_use_in_sentence,
            ai::ai_explain_span,
            splitter::get_splitter_options,
            splitter::set_splitter
        ])
        .on_window_event(|window, event| {
            // Phase 6 adds detachable chat/dictionary windows — only kill the
            // sidecar when the main window (not a popped-out one) closes,
            // otherwise closing e.g. the chat popout would take down the NLP
            // backend for every other window still open.
            if let tauri::WindowEvent::Destroyed = event {
                if window.label() == "main" {
                    if let Some(state) = window.try_state::<sidecar::SidecarProcess>() {
                        if let Some(mut child) = state.0.lock().unwrap().take() {
                            let _ = child.kill();
                        }
                    }
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
