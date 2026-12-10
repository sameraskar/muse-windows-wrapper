use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, Window, WindowEvent};

use crate::config::{self, Config};
use crate::state::{Action, AppCore, Event, Paths, Phase, AUTOSTART_ARG, START_URL, WINDOW_LABEL};
use crate::{downloads, hotkeys, logging, navigation, notify, permissions, screenshot, tray};

/// Wry's own default string. Any argument string replaces it, so it is repeated
/// here whenever a switch of our own is needed.
const WRYS_DEFAULT_BROWSER_ARGS: &str =
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";

pub fn setup(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let local = app.path().app_local_data_dir()?;
    std::fs::create_dir_all(&local)?;
    let log_dir = local.join("logs");
    logging::init(&log_dir);
    log::info!("Muse {} starting", env!("CARGO_PKG_VERSION"));

    let config_file = local.join("config.json");
    let config = config::load(&config_file);
    if !config_file.exists() {
        if let Err(error) = config::save(&config_file, &config) {
            log::warn!("could not write the default config: {error}");
        }
    }

    let downloads_dir = app
        .path()
        .download_dir()
        .unwrap_or_else(|_| local.join("Downloads"));
    if let Err(error) = std::fs::create_dir_all(&downloads_dir) {
        log::warn!("could not create the downloads folder: {error}");
    }

    let started_by_windows = std::env::args().any(|argument| argument == AUTOSTART_ARG);

    let core = AppCore {
        paths: Paths {
            profile_gpu_on: local.join("webview2"),
            profile_gpu_off: local.join("webview2-gpu-off"),
            log_dir,
            config_file,
        },
        downloads_dir,
        config: Mutex::new(config.clone()),
        phase: Mutex::new(if started_by_windows {
            Phase::Destroyed
        } else {
            Phase::Visible
        }),
        hidden_since: Mutex::new(None),
        destroy_allowed: std::sync::atomic::AtomicBool::new(false),
        quitting: std::sync::atomic::AtomicBool::new(false),
    };
    app.manage(core);

    sync_autostart(app, &config);

    let registered = hotkeys::register(app);
    app.manage(registered);
    tray::build(app)?;

    if started_by_windows {
        log::info!("started by Windows, staying in the tray until summoned");
    } else if let Err(error) = create_window(app) {
        log::error!("could not create the window: {error}");
    }

    start_threshold_watch(app.clone());
    Ok(())
}

fn sync_autostart(app: &AppHandle, config: &Config) {
    use tauri_plugin_autostart::ManagerExt;
    match app.autolaunch().is_enabled() {
        Ok(enabled) if enabled == config.start_with_windows => {}
        Ok(enabled) => {
            let result = if config.start_with_windows {
                app.autolaunch().enable()
            } else {
                app.autolaunch().disable()
            };
            match result {
                Ok(()) => log::info!("start with windows aligned to the config: {enabled}"),
                Err(error) => log::warn!("could not align start with windows: {error}"),
            }
        }
        Err(error) => log::warn!("could not read the autostart state: {error}"),
    }
}

pub fn create_window(app: &AppHandle) -> tauri::Result<()> {
    let (config, data_directory, downloads_dir) = {
        let core = app.state::<AppCore>();
        let config = core.config_snapshot();
        let data_directory = if config.gpu_acceleration {
            core.paths.profile_gpu_on.clone()
        } else {
            core.paths.profile_gpu_off.clone()
        };
        (config, data_directory, core.downloads_dir.clone())
    };

    let url = if navigation::start_url_reachable("muse.ai") {
        WebviewUrl::External(START_URL.parse().expect("the start url is valid"))
    } else {
        log::warn!("muse.ai not reachable, showing the offline page");
        WebviewUrl::App("offline.html".into())
    };

    let navigation_app = app.clone();
    let new_window_app = app.clone();
    let download_app = app.clone();
    let mut builder = WebviewWindowBuilder::new(app, WINDOW_LABEL, url)
        .title("Muse")
        .inner_size(config.window.width as f64, config.window.height as f64)
        .min_inner_size(
            config::MIN_WINDOW_WIDTH as f64,
            config::MIN_WINDOW_HEIGHT as f64,
        )
        .visible(false)
        .data_directory(data_directory)
        // Tauri's own drag and drop handler has to be off for HTML5 file drops.
        .disable_drag_drop_handler()
        .on_navigation(move |url| {
            if navigation::is_allowed(url) {
                return true;
            }
            log::info!("blocked navigation to {}", navigation::origin_label(url));
            open_externally(&navigation_app, url.as_str());
            false
        })
        .on_new_window(move |url, _features| {
            if navigation::is_allowed(&url) {
                if let Some(window) = new_window_app.get_webview_window(WINDOW_LABEL) {
                    if let Err(error) = window.navigate(url) {
                        log::warn!("could not open the link in the window: {error}");
                    }
                }
            } else {
                log::info!("blocked new window to {}", navigation::origin_label(&url));
                open_externally(&new_window_app, url.as_str());
            }
            tauri::webview::NewWindowResponse::Deny
        })
        .on_download(move |_webview, event| {
            downloads::on_download(&download_app, &downloads_dir, event)
        });

    if !config.gpu_acceleration {
        // Different browser arguments mean a different profile directory, which
        // is why the GPU off switch uses its own folder.
        builder =
            builder.additional_browser_args(&format!("--disable-gpu {WRYS_DEFAULT_BROWSER_ARGS}"));
    }

    if let (Some(x), Some(y)) = (config.window.x, config.window.y) {
        if position_is_on_screen(x, y, app) {
            builder = builder.position(x as f64, y as f64);
        } else {
            log::info!("the saved window position is off screen, centering instead");
        }
    }
    if config.window.maximized {
        builder = builder.maximized(true);
    }

    let window = builder.build()?;
    permissions::install(&window);
    window.show()?;
    window.set_focus()?;
    log::info!("window created");
    Ok(())
}

fn open_externally(app: &AppHandle, url: &str) {
    use tauri_plugin_opener::OpenerExt;
    if let Err(error) = app.opener().open_url(url, None::<&str>) {
        log::warn!("could not open the link in the default browser: {error}");
    }
}

fn position_is_on_screen(x: i32, y: i32, app: &AppHandle) -> bool {
    let Ok(monitors) = app.available_monitors() else {
        return false;
    };
    let screens: Vec<(i32, i32, u32, u32)> = monitors
        .iter()
        .map(|monitor| {
            let position = monitor.position();
            let size = monitor.size();
            (position.x, position.y, size.width, size.height)
        })
        .collect();
    bounds_are_on_screen(x, y, &screens)
}

/// The title bar corner plus a slice of the window must land on a real screen.
pub fn bounds_are_on_screen(x: i32, y: i32, screens: &[(i32, i32, u32, u32)]) -> bool {
    const REACH: i32 = 120;
    screens.iter().any(|(left, top, width, height)| {
        x + REACH >= *left
            && x <= *left + *width as i32 - 40
            && y >= *top - 10
            && y + 40 <= *top + *height as i32
    })
}

pub fn summon(app: &AppHandle) {
    let actions = app.state::<AppCore>().dispatch(Event::Summon);
    for action in actions {
        apply(app, action);
    }
}

pub fn toggle(app: &AppHandle) {
    let phase = app.state::<AppCore>().phase_now();
    if phase == Phase::Visible {
        if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
            let visible = window.is_visible().unwrap_or(false);
            let focused = window.is_focused().unwrap_or(false);
            let minimized = window.is_minimized().unwrap_or(false);
            if visible && focused && !minimized {
                hide_to_tray(app);
                return;
            }
        }
    }
    summon(app);
}

pub fn hide_to_tray(app: &AppHandle) {
    save_window_state(app);
    let actions = app.state::<AppCore>().dispatch(Event::Hide);
    for action in actions {
        apply(app, action);
    }
}

fn apply(app: &AppHandle, action: Action) {
    let window = app.get_webview_window(WINDOW_LABEL);
    match action {
        Action::Show => {
            if let Some(window) = &window {
                let _ = window.show();
            }
        }
        Action::Focus => {
            if let Some(window) = &window {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }
        Action::Resume => {
            if let Some(window) = &window {
                crate::webview_windows::resume(window);
            }
        }
        Action::Suspend => {
            if let Some(window) = &window {
                crate::webview_windows::suspend(window);
            }
        }
        Action::HideWindow => {
            if let Some(window) = &window {
                let _ = window.hide();
            }
        }
        Action::Destroy => destroy_window(app),
        Action::Recreate => recreate_window(app),
    }
}

fn destroy_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window(WINDOW_LABEL) else {
        return;
    };
    let core = app.state::<AppCore>();
    core.destroy_allowed.store(true, Ordering::SeqCst);
    log::info!("destroying the window after the hidden threshold");
    if let Err(error) = window.close() {
        log::warn!("could not close the window: {error}");
        core.destroy_allowed.store(false, Ordering::SeqCst);
    }
}

/// Creating a window inside a synchronous handler is a deadlock risk on
/// Windows, so recreation is queued to the main thread from a separate thread.
fn recreate_window(app: &AppHandle) {
    let handle = app.clone();
    thread::spawn(move || {
        let creator = handle.clone();
        let queued = handle.run_on_main_thread(move || {
            if let Err(error) = create_window(&creator) {
                log::error!("could not recreate the window: {error}");
            }
        });
        if let Err(error) = queued {
            log::error!("could not queue the window recreation: {error}");
        }
    });
}

pub fn screenshot_to_clipboard(app: &AppHandle) {
    match screenshot::capture_primary_to_clipboard() {
        Ok(()) => {
            log::info!("screenshot copied to the clipboard");
            notify::toast(
                app,
                "Screenshot copied",
                "The screen is on the clipboard. Press Ctrl+V to paste it.",
            );
        }
        Err(error) => {
            log::warn!("screenshot failed: {error}");
            notify::toast(app, "Screenshot failed", &error);
        }
    }
    summon(app);
}

pub fn quit(app: &AppHandle) {
    save_window_state(app);
    app.state::<AppCore>()
        .quitting
        .store(true, Ordering::SeqCst);
    log::info!("quitting");
    app.exit(0);
}

pub fn save_config(app: &AppHandle) {
    let core = app.state::<AppCore>();
    let config = core.config_snapshot();
    if let Err(error) = config::save(&core.paths.config_file, &config) {
        log::warn!("could not save the config: {error}");
    }
}

pub fn save_window_state(app: &AppHandle) {
    let Some(window) = app.get_webview_window(WINDOW_LABEL) else {
        return;
    };
    let core = app.state::<AppCore>();
    let mut config = core.config_snapshot();
    let scale = window.scale_factor().unwrap_or(1.0);

    if let Ok(maximized) = window.is_maximized() {
        config.window.maximized = maximized;
    }
    if !config.window.maximized {
        if let Ok(size) = window.inner_size() {
            let size = size.to_logical::<f64>(scale);
            config.window.width = size.width.round().max(config::MIN_WINDOW_WIDTH as f64) as u32;
            config.window.height = size.height.round().max(config::MIN_WINDOW_HEIGHT as f64) as u32;
        }
        if let Ok(position) = window.outer_position() {
            let position = position.to_logical::<f64>(scale);
            config.window.x = Some(position.x.round() as i32);
            config.window.y = Some(position.y.round() as i32);
        }
    }

    core.set_config(config);
    save_config(app);
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != WINDOW_LABEL {
        return;
    }
    let app = window.app_handle();
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            let core = app.state::<AppCore>();
            if core.destroy_allowed.swap(false, Ordering::SeqCst) {
                save_window_state(app);
                *core.phase.lock().expect("phase lock") = Phase::Destroyed;
                log::info!("window destroyed");
                return;
            }
            api.prevent_close();
            first_hide_notice(app);
            hide_to_tray(app);
        }
        WindowEvent::Resized(_) => {
            if window.is_minimized().unwrap_or(false) {
                let core = app.state::<AppCore>();
                if core.phase_now() == Phase::Visible {
                    log::info!("window minimized, suspending the webview");
                    let actions = core.dispatch(Event::Hide);
                    drop(core);
                    for action in actions {
                        apply(app, action);
                    }
                }
            }
        }
        _ => {}
    }
}

fn first_hide_notice(app: &AppHandle) {
    let core = app.state::<AppCore>();
    let mut config = core.config_snapshot();
    if config.first_hide_notice_shown {
        return;
    }
    config.first_hide_notice_shown = true;
    core.set_config(config);
    drop(core);
    save_config(app);
    notify::toast(
        app,
        "Muse is still running",
        "Muse is in the notification area. Right click the tray icon and choose Quit Muse to close it.",
    );
}

pub fn on_run_event(app: &AppHandle, event: &RunEvent) {
    if let RunEvent::ExitRequested { api, code, .. } = event {
        save_window_state(app);
        if code.is_none() {
            api.prevent_exit();
        }
    }
}

fn start_threshold_watch(app: AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(Duration::from_secs(15));
        {
            let core = app.state::<AppCore>();
            let config = core.config_snapshot();
            if config.keep_ready || core.phase_now() != Phase::HiddenSuspended {
                continue;
            }
            let since = *core.hidden_since.lock().expect("hidden lock");
            let Some(since) = since else {
                continue;
            };
            let threshold = Duration::from_secs(u64::from(config.hidden_threshold_minutes) * 60);
            if since.elapsed() < threshold {
                continue;
            }
            log::info!(
                "hidden for {} minutes, destroying the webview",
                config.hidden_threshold_minutes
            );
            let actions = core.dispatch(Event::Threshold);
            drop(core);
            for action in actions {
                apply(&app, action);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_positions_stay_inside_a_screen() {
        let screens = [(0, 0, 1680, 1050)];
        assert!(bounds_are_on_screen(100, 100, &screens));
        assert!(bounds_are_on_screen(-100, 0, &screens));
        assert!(!bounds_are_on_screen(-5000, 100, &screens));
        assert!(!bounds_are_on_screen(100, 2000, &screens));
    }

    #[test]
    fn a_second_screen_counts_too() {
        let screens = [(0, 0, 1680, 1050), (1680, 0, 1920, 1080)];
        assert!(bounds_are_on_screen(2000, 100, &screens));
    }
}
