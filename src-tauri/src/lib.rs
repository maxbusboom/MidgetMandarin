//! The desktop shell: a Tauri app around the engine (../engine).
//!
//! It supplies what the engine leaves to the platform: events to every open
//! window, the OS keychain, file dialogs, where files live, and the sidecar
//! process. See docs/desktop-and-web.md.

mod commands;
mod keychain;
mod resources;
mod sidecar_process;

use std::sync::{Arc, Mutex};

use engine::{Engine, EngineConfig};
use tauri::{AppHandle, Emitter, Manager};

use crate::resources::Resources;
use crate::sidecar_process::SidecarProcess;

/// The desktop's `Events`: a Tauri event to every window.
struct WindowEvents(AppHandle);

impl engine::Events for WindowEvents {
    fn emit(&self, event: &str, payload: serde_json::Value) {
        let _ = self.0.emit(event, payload);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(SidecarProcess(Mutex::new(None)))
        .setup(|app| {
            let resource_dir = app.path().resource_dir()?;
            let resources = Resources::locate(&resource_dir);

            let engine = Engine::open(
                EngineConfig {
                    data_dir: app.path().app_data_dir()?,
                    cedict_path: resources.cedict.clone(),
                    specialist_path: resources.specialist.clone(),
                },
                Arc::new(keychain::Keychain),
                Arc::new(WindowEvents(app.handle().clone())),
            )?;
            app.manage(engine);

            let child = sidecar_process::spawn(&resource_dir, &resources).expect("failed to spawn NLP sidecar");
            let state = app.state::<SidecarProcess>();
            *state.0.lock().unwrap() = Some(child);

            Ok(())
        })
        // Every command in the engine's list (engine/src/commands.rs), which
        // also generates the interface's types: the two can't drift apart.
        .invoke_handler(commands::handler())
        .on_window_event(|window, event| {
            // Phase 6 adds detachable chat/dictionary windows — only kill the
            // sidecar when the main window (not a popped-out one) closes,
            // otherwise closing e.g. the chat popout would take down the NLP
            // backend for every other window still open.
            if let tauri::WindowEvent::Destroyed = event {
                if window.label() == "main" {
                    if let Some(state) = window.try_state::<SidecarProcess>() {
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
