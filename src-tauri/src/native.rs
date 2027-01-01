use hmh_core::{Code, Result, registry::Theme};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

mod tray;
#[cfg(target_os = "windows")]
mod windows;
pub use tray::badge;
pub use tray::blur as tray_blur;

// hmh-core starts git internally without a per-child creation flag. Give its
// children a private, windowless console to inherit from this GUI process.
#[cfg(windows)]
pub fn prepare_console() -> std::io::Result<()> {
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
        time::Duration,
    };
    use win32console::console::WinConsole;
    if WinConsole::get_input_code_page().is_ok() {
        return Ok(());
    }
    let root = std::env::var_os("SystemRoot").ok_or(std::io::ErrorKind::NotFound)?;
    let program = std::path::PathBuf::from(root).join("System32/sort.exe");
    if !program.is_absolute() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    // The system utility waits for EOF on an empty pipe. No shell, arguments,
    // paths from the WebView or application data are passed to it.
    let mut helper = Command::new(program)
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let start = std::time::Instant::now();
    let attached = loop {
        let result = WinConsole::attach_console(helper.id());
        if result.is_ok()
            || start.elapsed() >= Duration::from_millis(500)
            || helper.try_wait()?.is_some()
        {
            break result;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    // Signal EOF and bound cleanup even if a system utility stops responding.
    drop(helper.stdin.take());
    while helper.try_wait()?.is_none() {
        if start.elapsed() >= Duration::from_secs(1) {
            helper.kill()?;
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    // Dropping the Windows process handle never waits for a delayed child.
    attached
}

static VERSION: Mutex<Option<String>> = Mutex::new(None);
static CONFLICT: AtomicBool = AtomicBool::new(false);
static REBIND: Mutex<()> = Mutex::new(());
pub fn hotkey_error() -> bool {
    CONFLICT.load(Ordering::Relaxed)
}
pub fn version() -> Option<String> {
    VERSION.lock().ok()?.clone()
}
pub fn hint(app: &AppHandle, v: Option<String>) -> Result<()> {
    if v.as_ref()
        .is_some_and(|s| s.len() > 64 || semver::Version::parse(s).is_err())
    {
        return Err(Code::ErrArguments.into());
    }
    *VERSION.lock().map_err(|_| Code::ErrConflict)? = v;
    let _ = app.emit_to("tray", "desk-changed", ());
    Ok(())
}
#[cfg(windows)]
pub fn accent() -> Option<String> {
    use ::windows::UI::ViewManagement::{UIColorType, UISettings};
    let v = UISettings::new()
        .ok()?
        .GetColorValue(UIColorType::Accent)
        .ok()?;
    Some(format!("#{:02x}{:02x}{:02x}", v.R, v.G, v.B))
}
#[cfg(not(windows))]
pub fn accent() -> Option<String> {
    None
}
fn parse(key: &str) -> Result<Shortcut> {
    key.parse::<Shortcut>()
        .ok()
        .filter(|k| !k.mods.is_empty())
        .ok_or(Code::ErrArguments.into())
}
pub fn shortcuts(app: &AppHandle, panel: &str, tray: &str, old: &str, test: bool) -> Result<()> {
    let _guard = REBIND.lock().map_err(|_| Code::ErrConflict)?;
    let p = parse(panel)?;
    let keys = app.global_shortcut();
    let prev = parse(old).ok().filter(|v| keys.is_registered(*v));
    let next = if tray.is_empty() {
        None
    } else {
        Some(parse(tray)?)
    };
    if next == Some(p) {
        return Err(Code::ErrConflict.into());
    }
    if prev != next {
        if let Some(k) = next {
            keys.register(k).map_err(|_| Code::ErrConflict)?;
            if test {
                keys.unregister(k).map_err(|_| Code::ErrConflict)?;
            }
        }
        if !test
            && let Some(k) = prev
            && keys.unregister(k).is_err()
        {
            if let Some(n) = next {
                let _ = keys.unregister(n);
            }
            return Err(Code::ErrConflict.into());
        }
    }
    if !test {
        CONFLICT.store(false, Ordering::Relaxed)
    }
    Ok(())
}
// A WebView may finish its first render before setup. Show it once both
// the existing window material and actual content (or an error) are ready.
#[derive(Default)]
struct FirstShow(std::sync::atomic::AtomicU8);
impl FirstShow {
    const MATERIAL: u8 = 1;
    const CONTENT: u8 = 2;
    const SHOWN: u8 = 4;

    fn mark(&self, flag: u8) -> bool {
        let previous = self.0.fetch_or(flag, Ordering::AcqRel);
        previous | flag == Self::MATERIAL | Self::CONTENT && previous & flag == 0
    }
    fn ready(&self) -> bool {
        self.0.load(Ordering::Acquire) & (Self::MATERIAL | Self::CONTENT)
            == Self::MATERIAL | Self::CONTENT
    }
    fn shown(&self) -> bool {
        self.0.load(Ordering::Acquire) & Self::SHOWN != 0
    }
}
static STARTUP: FirstShow = FirstShow(std::sync::atomic::AtomicU8::new(0));

// A script or IPC failure can prevent the WebView from ever asking to show.
// This native recovery path needs neither JS nor disk access on the UI thread.
fn guard_startup(app: AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        if STARTUP.shown() {
            return;
        }
        crate::audit::startup_error("startup_timeout", "ERR_TIMEOUT");
        let lang = crate::system_language();
        let handle = app.clone();
        app.dialog()
            .message(crate::locale(lang, "renderFailed"))
            .title("HMH Desk")
            .kind(MessageDialogKind::Error)
            .buttons(MessageDialogButtons::OkCancelCustom(
                crate::locale(lang, "reload"),
                crate::locale(lang, "quit"),
            ))
            .show(move |retry| {
                // A slow first render may have recovered while the dialog was open.
                if STARTUP.shown() {
                    return;
                }
                if !retry {
                    handle.exit(0);
                    return;
                }
                if let Some(window) = handle.get_webview_window("main") {
                    STARTUP.0.fetch_and(!FirstShow::CONTENT, Ordering::AcqRel);
                    let _ = window.reload();
                }
                guard_startup(handle);
            });
    });
}

pub fn show_main(app: &AppHandle) {
    if !STARTUP.ready() {
        return;
    }
    if let Some(t) = app.get_webview_window("tray") {
        let _ = t.hide();
    }
    if let Some(w) = app.get_webview_window("main") {
        crate::audit::phase("show_begin");
        if w.show().is_err() {
            crate::audit::startup_error("show_failed", "ERR_IO");
            return;
        }
        STARTUP.0.fetch_or(FirstShow::SHOWN, Ordering::Release);
        crate::audit::phase("show_returned");
        let _ = w.unminimize();
        let _ = w.set_focus();
        crate::audit::phase("focus_returned");
    }
}
pub fn refresh_theme(app: &AppHandle, theme: Theme) {
    let chosen = match theme {
        hmh_core::registry::Theme::Light => Some(tauri::Theme::Light),
        hmh_core::registry::Theme::Dark => Some(tauri::Theme::Dark),
        hmh_core::registry::Theme::System => None,
    };
    for label in ["main", "tray"] {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.set_theme(chosen);
            #[cfg(target_os = "windows")]
            if label == "main" {
                let handle = window.clone();
                let _ = window.run_on_main_thread(move || {
                    let _ = windows::appearance(
                        &handle,
                        handle.theme().ok() == Some(tauri::Theme::Dark),
                    );
                });
            }
        }
    }
}

pub fn resize_tray(app: &AppHandle, height: f64) -> Result<()> {
    // The measured CSS card excludes the 8px transparent shadow margin per side.
    const SHADOW_PADDING: f64 = 16.0;
    if !height.is_finite() || !(100.0..=1200.0).contains(&height) {
        return Err(Code::ErrArguments.into());
    }
    let window = app.get_webview_window("tray").ok_or(Code::ErrConfig)?;
    let height = height.ceil().clamp(160.0, 620.0) + SHADOW_PADDING;
    let width = 292.0 + SHADOW_PADDING;
    let scale = window.scale_factor().map_err(|_| Code::ErrIo)?;
    let old = window.inner_size().map_err(|_| Code::ErrIo)?;
    if (f64::from(old.height) / scale - height).abs() < 1.0
        && (f64::from(old.width) / scale - width).abs() < 1.0
    {
        return Ok(());
    }
    let position = window.outer_position().ok();
    window
        .set_size(tauri::LogicalSize::new(width, height))
        .map_err(|_| Code::ErrIo)?;
    if let Some(position) = position
        && window.is_visible().unwrap_or(false)
    {
        let y = position.y + old.height as i32 - (height * scale).round() as i32;
        let _ = window.set_position(tauri::PhysicalPosition::new(position.x, y));
    }
    Ok(())
}

pub fn reveal(path: &std::path::Path) -> Result<()> {
    crate::access::safe(path)?;
    let parent = path.parent().ok_or(Code::ErrUnsafePath)?;
    #[cfg(target_os = "windows")]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut command = std::process::Command::new("explorer.exe");
        command.creation_flags(0x08000000);
        if path.exists() {
            command.arg(format!("/select,{}", path.to_string_lossy()));
        } else {
            command.arg(parent);
        }
        command
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("open");
        if path.exists() {
            command.arg("-R").arg(path);
        } else {
            command.arg(parent);
        }
        command
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut command = {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(parent);
        command
    };
    command.spawn()?;
    Ok(())
}

pub fn open_file(app: &AppHandle, path: &std::path::Path) -> Result<()> {
    crate::access::safe(path)?;
    #[cfg(target_os = "windows")]
    {
        let path = path.to_owned();
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        app.run_on_main_thread(move || {
            let result = crate::access::safe(&path).and_then(|()| {
                windows::open_file(&path).map_err(|status| {
                    Code::ErrIo.with(serde_json::json!({"reason":"DEFAULT_APP","status":status}))
                })
            });
            let _ = tx.send(result);
        })
        .map_err(|_| Code::ErrIo)?;
        rx.recv_timeout(std::time::Duration::from_secs(30))
            .map_err(|_| Code::ErrTimeout)?
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        let status = std::process::Command::new(if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        })
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(Code::ErrIo
                .with(serde_json::json!({"reason":"DEFAULT_APP","status":status.code()})))
        }
    }
}

pub fn open_directory(path: &std::path::Path) -> Result<()> {
    crate::access::safe(path)?;
    if !path.is_dir() {
        return Err(Code::ErrUnsafePath.into());
    }
    let mut command = std::process::Command::new(if cfg!(target_os = "windows") {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    });
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command.arg(path).spawn()?;
    Ok(())
}

pub fn sync_hosts(app: &AppHandle) {
    show_main(app);
    let _ = app.emit_to("main", "navigate", "hosts");
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let result = crate::audit::call("tray_sync_hosts", true, || -> Result<_> {
            let e = crate::engine(&app)?;
            let config = e.config()?;
            let mut errors = Vec::new();
            for id in ["codex", "claude", "antigravity"] {
                let copy = config
                    .extensions
                    .get("hmh_desk")
                    .is_some_and(|desk| desk["copy"][id] == true);
                if let Err(error) = e.global_sync(id, copy, false) {
                    errors.push(error.code);
                }
            }
            Ok(errors)
        });
        let _ = app.emit_to(
            "main",
            "tray-sync-result",
            result.is_ok_and(|errors| errors.is_empty()),
        );
        let _ = app.emit("desk-changed", ());
    });
}
pub fn toggle(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("tray") {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
            return;
        }
        if let Ok(pos) = app.cursor_position()
            && let Ok(Some(m)) = app.monitor_from_point(pos.x, pos.y)
            && let Ok(sz) = w.outer_size()
        {
            let a = m.work_area();
            let x = a.position.x;
            let y = a.position.y;
            let _ = w.set_position(tauri::PhysicalPosition::new(
                (pos.x as i32 - sz.width as i32 / 2)
                    .min(x + (a.size.width as i32 - sz.width as i32) - 6)
                    .max(x),
                (pos.y as i32 - sz.height as i32)
                    .min(y + a.size.height as i32 - sz.height as i32 - 6)
                    .max(y),
            ));
        }
        let _ = app.emit_to("tray", "desk-changed", ());
        let _ = w.show();
        let _ = w.set_focus();
    }
}
pub fn action(app: &AppHandle, action: &str) -> Result<()> {
    let w = app.get_webview_window("main").ok_or(Code::ErrConfig)?;
    match action {
        "mounted" => {
            crate::audit::phase("main_mount");
            Ok(())
        }
        "ready" => {
            crate::audit::phase("main_painted");
            Ok(())
        }
        "projects-ready" => {
            crate::audit::phase("projects_painted");
            Ok(())
        }
        "render-error" => {
            crate::audit::startup_error("main_render", "ERR_CONFIG");
            Ok(())
        }
        "read-error" => {
            crate::audit::startup_error("main_read", "ERR_IO");
            Ok(())
        }
        "show" => {
            if STARTUP.mark(FirstShow::CONTENT) {
                show_main(app);
            }
            Ok(())
        }
        "min" => w.minimize(),
        "max" => {
            if w.is_maximized().unwrap_or(false) {
                w.unmaximize()
            } else {
                w.maximize()
            }
        }
        "drag" => w.start_dragging(),
        "close" => w.hide(),
        "quit" => {
            app.exit(0);
            Ok(())
        }
        "overlay" | "base" => {
            // The dialog already owns its backdrop. A whole-window Acrylic accent
            // also paints the resize gutters on Windows 10. Keep the frame stable.
            Ok(())
        }
        _ => return Err(Code::ErrArguments.into()),
    }
    .map_err(|_| Code::ErrIo.into())
}
#[cfg(windows)]
fn install_backdrop(window: &tauri::WebviewWindow) {
    use ::windows::UI::ViewManagement::UISettings;
    let Some(frame) = windows::install_frame(window) else {
        return;
    };
    if !UISettings::new()
        .and_then(|settings| settings.AdvancedEffectsEnabled())
        .unwrap_or(false)
    {
        return;
    }
    let effect = match frame {
        // window-vibrancy 0.6 uses DWMWA_SYSTEMBACKDROP_TYPE / DWMSBT_MAINWINDOW
        // on Windows 11 22621+. Never use the legacy Acrylic accent on this path.
        windows::Frame::Modern => window_vibrancy::apply_mica(window, None),
        windows::Frame::Legacy => window_vibrancy::apply_blur(window, None),
    };
    // Clear both the Win32 backing pixels and WebView2's default white page.
    // Otherwise cached caption pixels remain visible through the glass.
    if effect.is_ok()
        && window
            .set_background_color(Some(tauri::window::Color(0, 0, 0, 0)))
            .is_ok()
    {
        window.manage(frame);
        sync_backdrop(window.as_ref());
    }
}

// Setup and the first page load can finish in either order. Reapply the same
// CSS hint on reload, without changing the native frame or switching effects.
#[cfg(windows)]
pub fn sync_backdrop(view: &tauri::Webview) {
    if let Some(frame) = view.try_state::<windows::Frame>() {
        let _ = view.eval(match *frame {
            windows::Frame::Modern => "document.documentElement.dataset.backdrop = 'mica'",
            windows::Frame::Legacy => "document.documentElement.dataset.backdrop = 'blur'",
        });
    }
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let localize = tray::setup(app)?;
    crate::audit::phase("tray_ready");
    for label in ["main", "tray"] {
        if let Some(_w) = app.get_webview_window(label) {
            #[cfg(windows)]
            if label == "main" {
                install_backdrop(&_w);
                let _ = windows::appearance(&_w, _w.theme().ok() == Some(tauri::Theme::Dark));
                let window = _w.clone();
                _w.on_window_event(move |event| {
                    if let tauri::WindowEvent::ThemeChanged(theme) = event {
                        let _ = windows::appearance(&window, *theme == tauri::Theme::Dark);
                    }
                });
            }
            #[cfg(target_os = "macos")]
            let _ = window_vibrancy::apply_vibrancy(
                &_w,
                window_vibrancy::NSVisualEffectMaterial::Sidebar,
                None,
                None,
            );
        }
    }
    crate::audit::phase("material_ready");
    if STARTUP.mark(FirstShow::MATERIAL) {
        show_main(app);
    }
    guard_startup(app.clone());
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Ok(engine) = crate::engine(&app) else {
            crate::audit::startup_error("engine", "ERR_CONFIG");
            return;
        };
        // A single snapshot drives native UI. No registry I/O in menu callbacks.
        if let Ok(cfg) = engine.config() {
            let lang = crate::language(&engine, &cfg);
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                localize(lang);
                refresh_theme(&handle, cfg.theme);
                crate::audit::phase("theme_ready");
            });
            if let Some(s) = cfg.shortcuts.get("tray") {
                let panel = cfg
                    .shortcuts
                    .get("panel")
                    .map_or("CommandOrControl+K", String::as_str);
                if shortcuts(&app, panel, s, "", false).is_err() {
                    CONFLICT.store(true, Ordering::Relaxed);
                    let _ = app.emit_to("main", "desk-changed", ());
                }
            }
        } else {
            crate::audit::startup_error("native_config", "ERR_CONFIG");
        }
        crate::audit::phase("shortcuts_complete");
        crate::watcher::start(app, engine);
    });
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_show_works_in_either_order_and_never_reshows_after_close() {
        for (first, last) in [
            (FirstShow::CONTENT, FirstShow::MATERIAL),
            (FirstShow::MATERIAL, FirstShow::CONTENT),
        ] {
            let state = FirstShow::default();
            assert!(!state.mark(first));
            assert!(!state.ready());
            assert!(!state.mark(first));
            assert!(state.mark(last));
            assert!(state.ready());
            assert!(!state.shown());
            state.0.fetch_or(FirstShow::SHOWN, Ordering::Release);
            assert!(state.shown());
            assert!(!state.mark(FirstShow::CONTENT));
            assert!(state.ready());
        }
    }
    #[test]
    fn shortcut_aliases() {
        assert!(parse("K").is_err());
        assert_eq!(
            parse("CommandOrControl+K").unwrap(),
            parse("CmdOrCtrl+K").unwrap()
        )
    }
}
