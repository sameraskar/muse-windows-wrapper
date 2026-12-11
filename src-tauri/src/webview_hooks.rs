//! WebView2 event handlers installed directly on the CoreWebView2.
//!
//! The Tauri navigation and download callbacks never fire for some muse.ai
//! interactions (a github.com click produced no blocked line on 0.1.1, and
//! blob-URL attachments arrived nameless), so the same jobs are done one layer
//! down, where WebView2 reports every new window and every download with its
//! suggested name. The Tauri on_navigation handler stays as a fallback for
//! in-page navigations; clicks are deduplicated so one click can never open
//! the browser twice. Every step fails soft: an interface that is missing at
//! runtime only loses the extra behaviour, never the page.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, Url, WebviewWindow};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2DownloadOperation, ICoreWebView2_4, COREWEBVIEW2_DOWNLOAD_STATE,
    COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED,
};
use webview2_com::{
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, DownloadStartingEventHandler,
    ExecuteScriptCompletedHandler, NewWindowRequestedEventHandler, StateChangedEventHandler,
};
use windows::core::{Interface, PCWSTR, PWSTR};

use crate::downloads::{
    clean_file_name, file_name_from_url, live_target, name_from_content_disposition, suggested_name,
};
use crate::navigation::{is_allowed, origin_label};
use crate::notify;
use crate::state::WINDOW_LABEL;

/// Two clicks this far apart with the same URI count as one click.
pub const DEDUPE_WINDOW: Duration = Duration::from_secs(2);

/// Samer explicitly approved this one narrow exception to the no-injection
/// rule on 2026-12-11: on 0.1.2 a github.com click and a Ctrl+click did
/// nothing and logged nothing, while right-click then open in new window
/// reached the WebView2 handler, so muse.ai's own script swallows the click
/// before WebView2 sees a navigation. The script only forwards a plain http(s)
/// anchor click whose host is outside the allowlist to `window.open`, which the
/// NewWindowRequested handler turns into the default browser. It reads no page
/// content, writes nothing to the DOM, sends nothing anywhere else, ignores
/// allowlisted hosts, same-page anchors, other schemes and clicks without an
/// anchor, and does nothing if it runs twice.
pub const CLICK_FORWARD_SCRIPT: &str = r#"
(() => {
  if (window.__museExternalLinks) return;
  window.__museExternalLinks = true;
  const allowed = ["muse.ai", "facebook.com", "meta.com", "instagram.com"];
  const isAllowed = (host) => {
    const name = host.toLowerCase().replace(/\.$/, "");
    return allowed.some((base) => name === base || name.endsWith("." + base));
  };
  document.addEventListener("click", (event) => {
    let anchor = null;
    const path = typeof event.composedPath === "function" ? event.composedPath() : [];
    for (const node of path) {
      if (node && node.tagName === "A" && node.href) { anchor = node; break; }
    }
    if (!anchor) return;
    let url;
    try { url = new URL(anchor.href); } catch (_) { return; }
    if (url.protocol !== "http:" && url.protocol !== "https:") return;
    if (isAllowed(url.hostname)) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    window.open(anchor.href, "_blank");
  }, true);
})();
"#;

static LAST_EXTERNAL: Mutex<Option<(String, Instant)>> = Mutex::new(None);

/// True when the same URI was already opened for the browser inside
/// `DEDUPE_WINDOW`. Pure so the window logic can be unit tested; the caller
/// still records the attempt when this returns false.
pub fn is_recent_duplicate(last: Option<(&str, Instant)>, uri: &str, now: Instant) -> bool {
    match last {
        Some((seen, at)) => {
            seen == uri
                && now
                    .checked_duration_since(at)
                    .is_some_and(|elapsed| elapsed < DEDUPE_WINDOW)
        }
        None => false,
    }
}

fn should_open_externally(uri: &str, now: Instant) -> bool {
    let mut last = LAST_EXTERNAL.lock().expect("external link state");
    if is_recent_duplicate(
        last.as_ref().map(|(seen, at)| (seen.as_str(), *at)),
        uri,
        now,
    ) {
        return false;
    }
    *last = Some((uri.to_string(), now));
    true
}

/// Opens a blocked URI in the default browser, once per click even when both
/// the WebView2 handler and the Tauri fallback report it.
pub fn open_blocked(app: &AppHandle, url: &Url) {
    let uri = url.as_str().to_string();
    if !should_open_externally(&uri, Instant::now()) {
        log::info!("external link already opened origin={}", origin_label(url));
        return;
    }
    match tauri_plugin_opener::OpenerExt::opener(app).open_url(&uri, None::<&str>) {
        Ok(()) => log::info!("opened in the default browser origin={}", origin_label(url)),
        Err(error) => log::warn!("could not open the default browser: {error}"),
    }
}

/// Installs the handlers on every created window, recreations included.
pub fn install(window: &WebviewWindow, app: &AppHandle, downloads_dir: &Path) {
    let hook_app = app.clone();
    let download_app = app.clone();
    let downloads_dir = downloads_dir.to_path_buf();

    let result = window.with_webview(move |platform| {
        let controller = platform.controller();
        let core = match unsafe { controller.CoreWebView2() } {
            Ok(core) => core,
            Err(error) => {
                log::warn!("webview hooks not installed, no core webview: {error}");
                return;
            }
        };

        log::info!("downloads folder: {}", downloads_dir.display());
        install_click_forwarding(&core);

        let new_window_handler =
            NewWindowRequestedEventHandler::create(Box::new(move |_sender, args| {
                let Some(args) = args else { return Ok(()) };
                if let Err(error) = unsafe { args.SetHandled(true) } {
                    log::warn!("could not mark the new window handled: {error}");
                }
                let mut uri = PWSTR::null();
                if let Err(error) = unsafe { args.Uri(&mut uri) } {
                    log::warn!("new window request without a URI: {error}");
                    return Ok(());
                }
                let text = unsafe { uri.to_string() }.unwrap_or_default();
                let Ok(url) = text.parse::<Url>() else {
                    return Ok(());
                };
                log::info!("new window requested origin={}", origin_label(&url));
                if is_allowed(&url) {
                    if let Some(window) = hook_app.get_webview_window(WINDOW_LABEL) {
                        if let Err(error) = window.navigate(url) {
                            log::warn!("could not open the link in the window: {error}");
                        }
                    }
                } else {
                    open_blocked(&hook_app, &url);
                }
                Ok(())
            }));
        let mut token = 0i64;
        if let Err(error) = unsafe { core.add_NewWindowRequested(&new_window_handler, &mut token) }
        {
            log::warn!("new window handler not installed: {error}");
        }

        let download_handler =
            DownloadStartingEventHandler::create(Box::new(move |_sender, args| {
                let Some(args) = args else { return Ok(()) };
                let operation = unsafe { args.DownloadOperation() }.ok();
                let url = download_url(operation.as_ref());
                let disposition = operation.as_ref().and_then(|operation| {
                    read_wide(|path| unsafe { operation.ContentDisposition(path) })
                });
                let mut result_path = PWSTR::null();
                let default_path = if unsafe { args.ResultFilePath(&mut result_path) }.is_ok() {
                    unsafe { result_path.to_string() }
                        .ok()
                        .filter(|path| !path.is_empty())
                } else {
                    None
                };
                if let Some(path) = &default_path {
                    log::info!("WebView2 default download path: {path}");
                }
                let suggested = disposition
                    .as_deref()
                    .and_then(name_from_content_disposition)
                    .or_else(|| default_path.as_deref().and_then(suggested_name));
                let name = cleaned_or_default(
                    &suggested
                        .or_else(|| url.as_ref().map(file_name_from_url))
                        .unwrap_or_default(),
                );
                let target = live_target(&downloads_dir, &name);
                let wide: Vec<u16> = OsStr::new(&target)
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
                if let Err(error) = unsafe { args.SetResultFilePath(PCWSTR(wide.as_ptr())) } {
                    log::warn!("could not set the download target: {error}");
                }
                if let Err(error) = unsafe { args.SetHandled(true) } {
                    log::warn!("could not mark the download handled: {error}");
                }
                log::info!("download starting, saving to {}", target.display());
                if let Some(operation) = operation {
                    watch_download(&download_app, &operation, &name);
                }
                Ok(())
            }));
        let mut token = 0i64;
        match core.cast::<ICoreWebView2_4>() {
            Ok(core4) => {
                if let Err(error) =
                    unsafe { core4.add_DownloadStarting(&download_handler, &mut token) }
                {
                    log::warn!("download handler not installed: {error}");
                }
            }
            Err(error) => log::warn!("download handler not installed, no core webview 4: {error}"),
        }
    });

    if let Err(error) = result {
        log::warn!("webview hooks not installed, the Tauri fallback stays: {error}");
    }
}

fn install_click_forwarding(core: &ICoreWebView2) {
    let script: Vec<u16> = CLICK_FORWARD_SCRIPT
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let registered =
        AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|error_code, _id| {
            if error_code.is_ok() {
                log::info!("click forwarding script registered for every new document");
            } else {
                log::warn!("click forwarding script not registered: {error_code:?}");
            }
            Ok(())
        }));
    if let Err(error) =
        unsafe { core.AddScriptToExecuteOnDocumentCreated(PCWSTR(script.as_ptr()), &registered) }
    {
        log::warn!("click forwarding script not registered: {error}");
    }

    let executed = ExecuteScriptCompletedHandler::create(Box::new(|error_code, _result| {
        if error_code.is_ok() {
            log::info!("click forwarding script injected into the current page");
        } else {
            log::warn!("click forwarding script not injected: {error_code:?}");
        }
        Ok(())
    }));
    if let Err(error) = unsafe { core.ExecuteScript(PCWSTR(script.as_ptr()), &executed) } {
        log::warn!("click forwarding script not injected: {error}");
    }
}

fn read_wide(get: impl FnOnce(&mut PWSTR) -> windows::core::Result<()>) -> Option<String> {
    let mut value = PWSTR::null();
    get(&mut value).ok()?;
    unsafe { value.to_string() }
        .ok()
        .filter(|text| !text.is_empty())
}

fn download_url(operation: Option<&ICoreWebView2DownloadOperation>) -> Option<Url> {
    let operation = operation?;
    let mut uri = PWSTR::null();
    unsafe { operation.Uri(&mut uri) }.ok()?;
    let text = unsafe { uri.to_string() }.ok()?;
    text.parse().ok()
}

/// Toasts when the download completes or fails. The Tauri finished event no
/// longer exists for these downloads, so the state change carries both.
fn watch_download(app: &AppHandle, operation: &ICoreWebView2DownloadOperation, name: &str) {
    let app = app.clone();
    let name = name.to_string();
    let handler = StateChangedEventHandler::create(Box::new(move |sender, _args| {
        let Some(operation) = sender else {
            return Ok(());
        };
        let mut state = COREWEBVIEW2_DOWNLOAD_STATE(0);
        if let Err(error) = unsafe { operation.State(&mut state) } {
            log::warn!("could not read the download state: {error}");
            return Ok(());
        }
        if state.0 == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED.0 {
            log::info!("download finished: {name}");
            notify::toast(
                &app,
                "Download complete",
                &format!("{name} is in your Downloads folder."),
            );
        } else if state.0 == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED.0 {
            log::warn!("download failed: {name}");
            notify::toast(&app, "Download failed", "The file was not saved.");
        }
        Ok(())
    }));
    let mut token = 0i64;
    if let Err(error) = unsafe { operation.add_StateChanged(&handler, &mut token) } {
        log::warn!("download state handler not installed: {error}");
    }
}

/// Name cleaning is shared with the Tauri fallback name logic; test it here so
/// both callers stay honest.
pub fn cleaned_or_default(name: &str) -> String {
    let cleaned = clean_file_name(name);
    if cleaned.is_empty() {
        "download".to_string()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn the_same_uri_inside_the_window_is_a_duplicate() {
        let now = Instant::now();
        assert!(!is_recent_duplicate(None, "https://x/", now));
        assert!(is_recent_duplicate(
            Some(("https://x/", now)),
            "https://x/",
            now
        ));
        assert!(!is_recent_duplicate(
            Some(("https://x/", now)),
            "https://y/",
            now
        ));
    }

    #[test]
    fn the_same_uri_after_the_window_is_new_again() {
        let now = Instant::now();
        let later = now + DEDUPE_WINDOW;
        assert!(!is_recent_duplicate(
            Some(("https://x/", now)),
            "https://x/",
            later
        ));
    }

    #[test]
    fn a_clock_that_went_back_is_not_a_duplicate() {
        let now = Instant::now();
        assert!(!is_recent_duplicate(
            Some(("https://x/", now + DEDUPE_WINDOW)),
            "https://x/",
            now
        ));
    }

    #[test]
    fn click_script_covers_every_allowed_host() {
        for host in crate::navigation::ALLOWED_HOSTS {
            assert!(
                CLICK_FORWARD_SCRIPT.contains(&format!("\"{host}\"")),
                "the script must allow {host}"
            );
        }
        assert!(CLICK_FORWARD_SCRIPT.contains("__museExternalLinks"));
        assert!(CLICK_FORWARD_SCRIPT.contains("window.open(anchor.href, \"_blank\")"));
    }

    #[test]
    fn cleaned_names_fall_back_to_download() {
        assert_eq!(cleaned_or_default("clip.mp4"), "clip.mp4");
        assert_eq!(cleaned_or_default("  ..  "), "download");
        assert_eq!(cleaned_or_default("a/b\\c:d"), "abcd");
    }
}
