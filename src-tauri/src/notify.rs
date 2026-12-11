use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

/// One Windows toast. Failures are logged, never fatal.
pub fn toast(app: &AppHandle, title: &str, body: &str) {
    match app.notification().builder().title(title).body(body).show() {
        Ok(()) => log::info!("notification shown: {title}"),
        Err(error) => log::warn!("could not show notification: {title}: {error}"),
    }
}
