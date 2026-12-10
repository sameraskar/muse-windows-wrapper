use std::sync::Mutex;

use tauri::menu::{CheckMenuItem, MenuBuilder, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;

use crate::state::AppCore;
use crate::windowing;

pub struct TrayHandles {
    pub keep_ready: Mutex<CheckMenuItem<Wry>>,
    pub start_with_windows: Mutex<CheckMenuItem<Wry>>,
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let config = app.state::<AppCore>().config_snapshot();

    let open = MenuItem::with_id(app, "open", "Open Muse", true, None::<&str>)?;
    let screenshot = MenuItem::with_id(
        app,
        "screenshot",
        "Screenshot to clipboard",
        true,
        None::<&str>,
    )?;
    let keep_ready = CheckMenuItem::with_id(
        app,
        "keep-ready",
        "Keep ready",
        true,
        config.keep_ready,
        None::<&str>,
    )?;
    let start_with_windows = CheckMenuItem::with_id(
        app,
        "start-with-windows",
        "Start with Windows",
        true,
        config.start_with_windows,
        None::<&str>,
    )?;
    let downloads = MenuItem::with_id(
        app,
        "downloads-folder",
        "Open Downloads folder",
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", "Quit Muse", true, None::<&str>)?;
    let first_separator = PredefinedMenuItem::separator(app)?;
    let second_separator = PredefinedMenuItem::separator(app)?;

    let menu = MenuBuilder::new(app)
        .items(&[
            &open,
            &screenshot,
            &first_separator,
            &keep_ready,
            &start_with_windows,
            &downloads,
            &second_separator,
            &quit,
        ])
        .build()?;

    let mut builder = TrayIconBuilder::with_id("muse-tray")
        .tooltip("Muse")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            on_menu(app, event.id().as_ref());
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                windowing::toggle(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;

    app.manage(TrayHandles {
        keep_ready: Mutex::new(keep_ready),
        start_with_windows: Mutex::new(start_with_windows),
    });
    Ok(())
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "open" => windowing::summon(app),
        "screenshot" => windowing::screenshot_to_clipboard(app),
        "keep-ready" => {
            let core = app.state::<AppCore>();
            let mut config = core.config_snapshot();
            config.keep_ready = !config.keep_ready;
            core.set_config(config.clone());
            windowing::save_config(app);
            log::info!("keep ready set to {}", config.keep_ready);
            if let Some(handles) = app.try_state::<TrayHandles>() {
                if let Ok(item) = handles.keep_ready.lock() {
                    let _ = item.set_checked(config.keep_ready);
                }
            }
        }
        "start-with-windows" => {
            let core = app.state::<AppCore>();
            let mut config = core.config_snapshot();
            let wanted = !config.start_with_windows;
            let result = if wanted {
                app.autolaunch().enable()
            } else {
                app.autolaunch().disable()
            };
            match result {
                Ok(()) => {
                    config.start_with_windows = wanted;
                    core.set_config(config.clone());
                    windowing::save_config(app);
                    log::info!("start with windows set to {wanted}");
                    if let Some(handles) = app.try_state::<TrayHandles>() {
                        if let Ok(item) = handles.start_with_windows.lock() {
                            let _ = item.set_checked(wanted);
                        }
                    }
                }
                Err(error) => {
                    log::warn!("could not change start with windows: {error}");
                    crate::notify::toast(
                        app,
                        "Muse start with Windows",
                        &format!("Windows refused the change: {error}"),
                    );
                }
            }
        }
        "downloads-folder" => {
            let dir = app.state::<AppCore>().downloads_dir.clone();
            let target = dir.to_string_lossy().to_string();
            if let Err(error) =
                tauri_plugin_opener::OpenerExt::opener(app).open_path(target, None::<&str>)
            {
                log::warn!("could not open downloads folder: {error}");
            }
        }
        "quit" => windowing::quit(app),
        _ => {}
    }
}
