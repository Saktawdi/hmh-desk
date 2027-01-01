use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{
    AppHandle, Manager,
    image::Image,
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

const ID: &str = "hmh";
const MARK: Image<'static> = tauri::include_image!("icons/64x64.png");
const RED: [u8; 3] = [244, 63, 72];

#[derive(Default)]
struct Clicks {
    generation: u64,
    double: Option<Instant>,
    icon_blur: Option<Instant>,
}

pub fn blur(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("tray") {
        let scale = window.scale_factor().unwrap_or(1.0);
        let over_icon = app
            .cursor_position()
            .ok()
            .zip(
                app.tray_by_id(ID)
                    .and_then(|icon| icon.rect().ok().flatten()),
            )
            .is_some_and(|(cursor, rect)| {
                let position = rect.position.to_physical::<f64>(scale);
                let size = rect.size.to_physical::<f64>(scale);
                cursor.x >= position.x
                    && cursor.x <= position.x + size.width
                    && cursor.y >= position.y
                    && cursor.y <= position.y + size.height
            });
        if let Some(state) = app.try_state::<Mutex<Clicks>>() {
            state
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .icon_blur = over_icon.then(Instant::now);
        }
        let _ = window.hide();
    }
}

fn clicks(app: &AppHandle, event: TrayIconEvent) {
    let state = app.state::<Mutex<Clicks>>();
    let mut state = state.lock().unwrap_or_else(|error| error.into_inner());
    #[cfg(target_os = "windows")]
    let delay = u64::from(super::windows::double_click_ms());
    #[cfg(not(target_os = "windows"))]
    let delay = 300;
    match event {
        TrayIconEvent::DoubleClick {
            button: MouseButton::Left,
            ..
        } => {
            state.generation += 1;
            state.double = Some(Instant::now());
            drop(state);
            super::show_main(app);
        }
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } => {
            if state
                .double
                .is_some_and(|time| time.elapsed() < Duration::from_millis(delay))
            {
                return;
            }
            state.generation += 1;
            let generation = state.generation;
            // A click on the icon blurs the popup before Windows sends button-up.
            // Preserve that close instead of reopening it after the double-click delay.
            let keep_hidden = state
                .icon_blur
                .take()
                .is_some_and(|time| time.elapsed() <= Duration::from_millis(delay + 250));
            let handle = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(delay));
                let app = handle.clone();
                let _ = handle.run_on_main_thread(move || {
                    let state = app.state::<Mutex<Clicks>>();
                    let current = state
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .generation;
                    if current == generation && !keep_hidden {
                        super::toggle(&app);
                    }
                });
            });
        }
        TrayIconEvent::Click {
            button: MouseButton::Right,
            ..
        } => {
            state.generation += 1;
        }
        _ => (),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Appearance {
    dark: bool,
    missing: bool,
}

impl Appearance {
    fn template(self) -> bool {
        // AppKit would tint the red dot as part of the template too.
        cfg!(target_os = "macos") && !self.missing
    }

    fn icon(self) -> Image<'static> {
        let ink = if self.dark { 255 } else { 0 };
        let mut pixels = MARK.rgba().to_vec();
        for (i, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            pixel[..3].fill(ink);
            if self.missing {
                // A five-pixel dot at 16 px, separated from the mark by a transparent gap.
                let x = (i % 64) as f32 + 0.5;
                let y = (i / 64) as f32 + 0.5;
                let distance = (x - 50.0).hypot(y - 14.0);
                if distance < 10.5 {
                    pixel[..3].copy_from_slice(&RED);
                    pixel[3] = (255.0 * (10.5 - distance).min(1.0)) as u8;
                } else {
                    pixel[3] = (pixel[3] as f32 * (distance - 13.5).clamp(0.0, 1.0)) as u8;
                }
            }
        }
        Image::new_owned(pixels, MARK.width(), MARK.height())
    }
}

// The watcher and the desktop can change independently. Apply both on the UI
// thread so a queued theme refresh cannot replay an old badge.
struct TrayState {
    desired: Appearance,
    shown: Option<Appearance>,
}

impl TrayState {
    fn change(&mut self, change: impl FnOnce(&mut Appearance)) -> Option<Appearance> {
        change(&mut self.desired);
        (self.shown != Some(self.desired)).then_some(self.desired)
    }
}

fn update(app: &AppHandle, change: impl FnOnce(&mut Appearance) + Send + 'static) {
    let handle = app.clone();
    let result = app.run_on_main_thread(move || {
        let state = handle.state::<Mutex<TrayState>>();
        let Some(next) = state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .change(change)
        else {
            return;
        };
        let applied = handle.tray_by_id(ID).is_some_and(|tray| {
            tray.set_icon_with_as_template(Some(next.icon()), next.template())
                .is_ok()
        });
        let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
        if !applied && state.shown.is_some() {
            crate::audit::system("tray_icon", 0, "ERR_IO");
        }
        state.shown = applied.then_some(next);
    });
    if result.is_err() {
        crate::audit::system("tray_icon", 0, "ERR_IO");
    }
}

pub fn badge(app: &AppHandle, on: bool) {
    update(app, move |state| state.missing = on);
}

fn theme_changed(app: &AppHandle, dark: bool) {
    update(app, move |state| state.dark = dark);
}

#[cfg(windows)]
fn taskbar_dark() -> Option<bool> {
    // The Windows taskbar and application color modes can be set independently.
    let key = windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .ok()?;
    Some(key.get_u32("SystemUsesLightTheme").ok()? == 0)
}

#[cfg(windows)]
fn follow_theme(app: &AppHandle) {
    let app = app.clone();
    // WindowEvent::ThemeChanged misses taskbar-only changes. Read only the
    // system preference here, without refreshing projects or credentials.
    std::thread::spawn(move || {
        while app.tray_by_id(ID).is_some() {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let Some(dark) = taskbar_dark() else {
                continue;
            };
            // Also retry if the shell briefly rejected a theme or badge update.
            let state = app.state::<Mutex<TrayState>>();
            let shown = state.lock().unwrap_or_else(|e| e.into_inner()).shown;
            if shown.is_none_or(|s| s.dark != dark) {
                theme_changed(&app, dark);
            }
        }
    });
}

#[cfg(target_os = "linux")]
fn follow_theme(app: &AppHandle) -> bool {
    use gtk::prelude::GtkSettingsExt;
    fn dark(settings: &gtk::Settings) -> bool {
        settings.is_gtk_application_prefer_dark_theme()
            || settings
                .gtk_theme_name()
                .is_some_and(|s| s.to_ascii_lowercase().contains("dark"))
    }
    let Some(settings) = gtk::Settings::default() else {
        return false;
    };
    let handle = app.clone();
    settings
        .connect_gtk_application_prefer_dark_theme_notify(move |s| theme_changed(&handle, dark(s)));
    let handle = app.clone();
    settings.connect_gtk_theme_name_notify(move |s| theme_changed(&handle, dark(s)));
    dark(&settings)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn follow_theme(app: &AppHandle) -> bool {
    let Some(window) = app.get_webview_window("main") else {
        return false;
    };
    let handle = app.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::ThemeChanged(theme) = event {
            theme_changed(&handle, *theme == tauri::Theme::Dark);
        }
    });
    window.theme().is_ok_and(|t| t == tauri::Theme::Dark)
}

pub(super) fn setup(
    app: &AppHandle,
) -> tauri::Result<impl FnOnce(hmh_core::registry::Language) + Send + 'static> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    let initial_language = crate::system_language();
    let item = |id, key| {
        MenuItem::with_id(
            app,
            id,
            crate::locale(initial_language, key),
            true,
            None::<&str>,
        )
    };
    let show = item("hmh-show", "showMain")?;
    let sync = item("hmh-sync", "syncGlobal")?;
    let settings = item("hmh-settings", "settings")?;
    let quit = item("hmh-quit", "quitDesk")?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &sync, &settings, &separator, &quit])?;
    app.manage(Mutex::new(Clicks::default()));
    #[cfg(windows)]
    let dark = taskbar_dark().unwrap_or(true);
    #[cfg(not(windows))]
    let dark = follow_theme(app);
    let initial = Appearance {
        dark,
        missing: false,
    };
    app.manage(Mutex::new(TrayState {
        desired: initial,
        shown: Some(initial),
    }));
    let builder = TrayIconBuilder::with_id(ID)
        .icon(initial.icon())
        .icon_as_template(initial.template())
        .tooltip("HMH Desk")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|icon, event| clicks(icon.app_handle(), event))
        .on_menu_event(|app, event| match event.id().as_ref() {
            "hmh-show" => super::show_main(app),
            "hmh-sync" => super::sync_hosts(app),
            "hmh-settings" => {
                super::show_main(app);
                let _ = tauri::Emitter::emit_to(app, "main", "navigate", "settings");
            }
            "hmh-quit" => app.exit(0),
            _ => (),
        });
    builder.build(app)?;
    #[cfg(windows)]
    follow_theme(app);
    Ok(move |lang| {
        if lang != initial_language {
            for (item, key) in [
                (show, "showMain"),
                (sync, "syncGlobal"),
                (settings, "settings"),
                (quit, "quitDesk"),
            ] {
                if item.set_text(crate::locale(lang, key)).is_err() {
                    crate::audit::startup_error("tray_language", "ERR_IO");
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_survives_theme_changes_and_failed_updates() {
        let initial = Appearance {
            dark: false,
            missing: false,
        };
        let mut state = TrayState {
            desired: initial,
            shown: Some(initial),
        };
        assert_eq!(state.change(|s| s.missing = false), None);
        state.shown = state.change(|s| s.missing = true);
        assert!(state.shown.unwrap().missing);
        let dark = state.change(|s| s.dark = true).unwrap();
        assert!(dark.dark && dark.missing);
        state.shown = None;
        assert_eq!(state.change(|s| s.dark = true), Some(dark));
        state.shown = Some(dark);
        assert_eq!(state.change(|s| s.dark = true), None);
        assert_eq!(
            state.change(|s| s.missing = false),
            Some(Appearance {
                dark: true,
                missing: false
            })
        );
    }

    #[test]
    fn theme_preserves_mask_and_badge() {
        assert_eq!((MARK.width(), MARK.height()), (64, 64));
        for missing in [false, true] {
            let light = Appearance {
                dark: false,
                missing,
            };
            let dark = Appearance {
                dark: true,
                missing,
            };
            assert_eq!(light.template(), cfg!(target_os = "macos") && !missing);
            let (a, b) = (light.icon(), dark.icon());
            let mut dot_pixels = 0;
            let (light_pixels, _) = a.rgba().as_chunks::<4>();
            let (dark_pixels, _) = b.rgba().as_chunks::<4>();
            for (i, (p, q)) in light_pixels.iter().zip(dark_pixels).enumerate() {
                assert_eq!(p[3], q[3]);
                if p[..3] == RED {
                    assert_eq!(p, q);
                    assert!(i % 64 > 32 && i / 64 < 32);
                    dot_pixels += 1;
                } else {
                    assert_eq!(p[..3], [0; 3]);
                    assert_eq!(q[..3], [255; 3]);
                }
                if !missing {
                    assert_eq!(p[3], MARK.rgba()[i * 4 + 3]);
                }
            }
            assert_eq!(dot_pixels > 0, missing);
        }
    }
}
