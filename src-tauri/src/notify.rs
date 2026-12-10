use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

/// One Windows toast. Failures are logged, never fatal.
pub fn toast(app: &AppHandle, title: &str, body: &str) {
    if let Err(error) = app
        .notification()
        .builder()
        .title(title)
        .body(body)
        .show()
    {
        log::warn!("could not show notification: {error}");
    }
}
