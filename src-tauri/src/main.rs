#![deny(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod access;
mod audit;
mod cli;
mod commands;
mod mcp;
mod native;
mod project_store;
mod watcher;
use hmh_core::{
    Code, Engine,
    registry::{Config, Language},
};
use std::sync::OnceLock;
use tauri::{AppHandle, Manager};

// Tauri can dispatch IPC while creating configured windows, before setup runs.
// Install the slot on the builder. Only blocking workers may initialize it.
#[derive(Default)]
struct DesktopCore(OnceLock<Engine>);

fn engine(app: &AppHandle) -> hmh_core::Result<Engine> {
    let core = app.try_state::<DesktopCore>().ok_or(Code::ErrConfig)?;
    if let Some(engine) = core.0.get() {
        return Ok(engine.clone());
    }
    let home = app.path().home_dir().map_err(|_| Code::ErrConfig)?;
    Ok(core
        .0
        .get_or_init(|| {
            audit::phase("engine_begin");
            #[cfg(windows)]
            if native::prepare_console().is_err() {
                audit::startup_error("console", "ERR_IO");
            }
            audit::phase("console_complete");
            let engine = Engine::new(home);
            audit::phase("engine_ready");
            engine
        })
        .clone())
}

fn system_language() -> Language {
    if sys_locale::get_locale().is_some_and(|l| l.starts_with("zh")) {
        Language::Chinese
    } else {
        Language::English
    }
}
fn follow_language(e: &Engine, cfg: &Config) -> bool {
    cfg.extensions
        .get("hmh_desk")
        .and_then(|v| v["follow_language"].as_bool())
        .unwrap_or_else(|| !e.data.join("config.json").exists())
}
fn language(e: &Engine, cfg: &Config) -> Language {
    if follow_language(e, cfg) {
        system_language()
    } else {
        cfg.language
    }
}
fn locale(lang: Language, key: &str) -> String {
    let zh = lang == Language::Chinese;
    let text = if zh {
        include_str!("../../src/locales/zh-CN.json")
    } else {
        include_str!("../../src/locales/en-US.json")
    };
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|d| d[key].as_str().map(str::to_owned))
        .unwrap_or_else(|| key.to_owned())
}
fn main() {
    audit::phase("process_start");
    tauri::Builder::default()
        .on_page_load(|view, payload| {
            let main = view.label() == "main";
            let started = matches!(payload.event(), tauri::webview::PageLoadEvent::Started);
            #[cfg(windows)]
            if main && !started {
                native::sync_backdrop(view);
            }
            audit::phase(match (main, started) {
                (true, true) => "main_load",
                (true, false) => "main_loaded",
                (false, true) => "tray_load",
                (false, false) => "tray_loaded",
            });
        })
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    if event.state == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        native::toggle(app)
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(access::Granted::default())
        .manage(DesktopCore::default())
        .setup(|app| {
            audit::phase("setup_start");
            native::setup(app.handle())?;
            audit::phase("setup_complete");
            Ok(())
        })
        .on_window_event(|w, ev| {
            if w.label() == "tray" && matches!(ev, tauri::WindowEvent::Focused(false)) {
                native::tray_blur(w.app_handle());
            }
        })
        .invoke_handler(include!(concat!(env!("OUT_DIR"), "/handler.rs")))
        .run(tauri::generate_context!())
        .expect("ERR_CONFIG");
}
