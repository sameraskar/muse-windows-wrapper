#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod downloads;
mod hotkeys;
mod logging;
mod navigation;
mod notify;
mod permissions;
mod screenshot;
mod state;
mod tray;
mod webview_windows;
mod windowing;

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        // The single instance plugin has to be first so a second launch reaches it.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            log::info!("second launch detected, summoning the window");
            windowing::summon(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![state::AUTOSTART_ARG.to_string()]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    hotkeys::on_shortcut(app, shortcut, event);
                })
                .build(),
        )
        .setup(|app| {
            windowing::setup(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            windowing::on_window_event(window, event);
        })
        .build(tauri::generate_context!())
        .expect("failed to build the Muse application")
        .run(|app, event| {
            windowing::on_run_event(app, &event);
        });
}
