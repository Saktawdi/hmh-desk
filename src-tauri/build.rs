#![forbid(unsafe_code)]
fn main() {
    let names: &[&str] = include!("commands.in");
    let commands = names
        .iter()
        .map(|cmd| format!("commands::{cmd}"))
        .collect::<Vec<_>>()
        .join(",");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("ERR_CONFIG"));
    std::fs::write(
        out.join("handler.rs"),
        format!("tauri::generate_handler![{commands}]"),
    )
    .expect("ERR_IO");
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(names)),
    )
    .expect("ERR_CONFIG");
}
