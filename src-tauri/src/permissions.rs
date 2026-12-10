use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
    COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ, COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
    COREWEBVIEW2_PERMISSION_KIND_MICROPHONE, COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
    COREWEBVIEW2_PERMISSION_STATE, COREWEBVIEW2_PERMISSION_STATE_ALLOW,
    COREWEBVIEW2_PERMISSION_STATE_DENY,
};
use webview2_com::PermissionRequestedEventHandler;
use windows::core::PWSTR;

use crate::navigation::{is_allowed_host, origin_label};

/// Windows reports every WebView2 permission request here, and the decision is
/// made in Rust. The page never gets a native API to ask through.
pub fn install(window: &WebviewWindow) {
    let result = window.with_webview(|platform| {
        let controller = platform.controller();
        let core = match unsafe { controller.CoreWebView2() } {
            Ok(core) => core,
            Err(error) => {
                log::warn!("permission handler not installed, no core webview: {error}");
                return;
            }
        };

        let handler = PermissionRequestedEventHandler::create(Box::new(|_sender, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut kind = COREWEBVIEW2_PERMISSION_KIND(0);
            let mut uri = PWSTR::null();
            let kind_ok = unsafe { args.PermissionKind(&mut kind) }.is_ok();
            let uri_ok = unsafe { args.Uri(&mut uri) }.is_ok();
            if !kind_ok || !uri_ok {
                return Ok(());
            }
            let text = unsafe { uri.to_string() }.unwrap_or_default();
            let url: tauri::Url = match text.parse() {
                Ok(url) => url,
                Err(_) => return Ok(()),
            };
            if let Some(state) = decide(kind, &url) {
                if let Err(error) = unsafe { args.SetState(state) } {
                    log::warn!("could not answer the permission request: {error}");
                }
            }
            Ok(())
        }));

        let mut token = 0i64;
        match unsafe { core.add_PermissionRequested(&handler, &mut token) } {
            Ok(()) => log::info!("permission handler installed"),
            Err(error) => log::warn!("could not install the permission handler: {error}"),
        }
    });

    if let Err(error) = result {
        log::warn!("could not reach the webview for permissions: {error}");
    }
}

/// Microphone, camera and notifications for muse.ai only. Geolocation and
/// clipboard reads are always denied. Everything else is left at the WebView2
/// default.
fn decide(
    kind: COREWEBVIEW2_PERMISSION_KIND,
    url: &tauri::Url,
) -> Option<COREWEBVIEW2_PERMISSION_STATE> {
    let host = url.host_str().unwrap_or_default();
    let allowed_host = is_allowed_host(host);

    let state = if !allowed_host {
        COREWEBVIEW2_PERMISSION_STATE_DENY
    } else if kind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE
        || kind == COREWEBVIEW2_PERMISSION_KIND_CAMERA
        || kind == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS
    {
        COREWEBVIEW2_PERMISSION_STATE_ALLOW
    } else if kind == COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION
        || kind == COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ
    {
        COREWEBVIEW2_PERMISSION_STATE_DENY
    } else {
        log::info!(
            "permission request kind={} origin={} left at default",
            kind.0,
            origin_label(url)
        );
        return None;
    };

    log::info!(
        "permission request kind={} origin={} answered with state={}",
        kind.0,
        origin_label(url),
        state.0
    );
    Some(state)
}
