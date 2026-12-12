//! The shell owns update checks, never the page. One check shortly after
//! startup, then at most one every 24 hours while Muse sits in the tray or has
//! destroyed its window. A manual check from the tray always runs.
//!
//! The transport, signature and installer all come from tauri-plugin-updater.
//! The endpoint is the latest GitHub release manifest; the public key is pinned
//! in tauri.conf.json, so a tampered manifest or installer is refused.

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager};
use tauri_plugin_updater::UpdaterExt;

use crate::dialogs::{self, Choice};
use crate::state::AppCore;
use crate::{notify, windowing};

pub const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// Long enough for the page to settle, short enough that a release is noticed.
const STARTUP_DELAY: Duration = Duration::from_secs(15);
const TICK: Duration = Duration::from_secs(10 * 60);

static CHECK_RUNNING: AtomicBool = AtomicBool::new(false);

/// Starts the resident check loop. It is a plain thread so it keeps ticking
/// while the window is suspended or destroyed.
pub fn start(app: AppHandle) {
    thread::spawn(move || {
        thread::sleep(STARTUP_DELAY);
        loop {
            if due(&app) {
                check(&app, false);
            }
            thread::sleep(TICK);
        }
    });
}

/// Tray: Check for updates.
pub fn check_from_menu(app: &AppHandle) {
    check(app, true);
}

/// True when an automatic check is allowed and the last one is old enough. The
/// interval is 24 hours; a check exactly 24 hours old counts as due.
pub fn is_due(enabled: bool, last_check: Option<&str>, now: u64) -> bool {
    if !enabled {
        return false;
    }
    match last_check.and_then(|text| text.parse::<u64>().ok()) {
        Some(last) => now.saturating_sub(last) >= CHECK_INTERVAL.as_secs(),
        None => true,
    }
}

/// The page that lists what changed, opened by View release notes.
pub fn release_notes_url(version: &str) -> String {
    format!("https://github.com/sameraskar/muse-windows-wrapper/releases/tag/v{version}")
}

fn due(app: &AppHandle) -> bool {
    let config = app.state::<AppCore>().config_snapshot();
    is_due(
        config.update_check_enabled,
        config.last_update_check.as_deref(),
        now_epoch(),
    )
}

fn check(app: &AppHandle, manual: bool) {
    if CHECK_RUNNING.swap(true, Ordering::SeqCst) {
        log::info!("an update check is already running");
        return;
    }
    let handle = app.clone();
    thread::spawn(move || {
        let result = tauri::async_runtime::block_on(run(&handle, manual));
        CHECK_RUNNING.store(false, Ordering::SeqCst);
        if let Err(error) = result {
            log::warn!("update check failed: {error}");
            if manual {
                notify::toast(&handle, "Muse updates", &error);
            }
        }
    });
}

async fn run(app: &AppHandle, manual: bool) -> Result<(), String> {
    let updater = app
        .updater()
        .map_err(|error| format!("the updater is not available: {error}"))?;
    let found = updater
        .check()
        .await
        .map_err(|error| format!("could not reach the update server: {error}"))?;
    record_check(app);

    let Some(update) = found else {
        log::info!("no update available");
        if manual {
            dialogs::tell(
                "Muse updates",
                "Muse is up to date. You have the newest version.",
            );
        }
        return Ok(());
    };

    let version = update.version.clone();
    if !manual {
        let dismissed = app.state::<AppCore>().config_snapshot().dismissed_version;
        if dismissed.as_deref() == Some(version.as_str()) {
            log::info!("update {version} was put off, not asking again automatically");
            return Ok(());
        }
    }

    let notes = update.body.clone().unwrap_or_default();
    match dialogs::ask_install_update(&version, &notes) {
        Choice::Install => {
            log::info!("installing update {version}");
            let result = update
                .download_and_install(
                    |_chunk, _total| {},
                    || log::info!("update downloaded, the installer takes over"),
                )
                .await;
            if let Err(error) = result {
                log::warn!("could not install update {version}: {error}");
                return Err(format!("The update could not be installed: {error}"));
            }
            // On Windows the plugin launches the installer and ends the
            // process, so there is nothing to do after this point.
            log::info!("update {version} installed");
        }
        Choice::Later => {
            windowing::change_config(app, |config| {
                config.dismissed_version = Some(version.clone());
                config.dismissed_at = Some(now_epoch().to_string());
            });
            log::info!("update {version} put off by the user");
        }
        Choice::Notes => {
            let url = release_notes_url(&version);
            log::info!("opening the release notes for {version}");
            if let Err(error) =
                tauri_plugin_opener::OpenerExt::opener(app).open_url(url, None::<&str>)
            {
                log::warn!("could not open the release notes: {error}");
                notify::toast(
                    app,
                    "Muse updates",
                    &format!("Could not open the notes: {error}"),
                );
            }
        }
    }
    Ok(())
}

fn record_check(app: &AppHandle) {
    windowing::change_config(app, |config| {
        config.last_update_check = Some(now_epoch().to_string());
    });
}

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_is_due_at_twenty_four_hours_and_not_before() {
        let now = 1_800_000_000u64;
        let day = CHECK_INTERVAL.as_secs();
        assert!(is_due(true, None, now), "a first run is due");
        assert!(!is_due(true, Some(&(now - day + 1).to_string()), now));
        assert!(is_due(true, Some(&(now - day).to_string()), now));
        assert!(is_due(true, Some(&(now - day * 3).to_string()), now));
    }

    #[test]
    fn the_toggle_off_means_never_and_a_bad_stamp_means_now() {
        let now = 1_800_000_000u64;
        assert!(!is_due(false, None, now));
        assert!(!is_due(false, Some("0"), now));
        assert!(is_due(true, Some("not a timestamp"), now));
    }

    #[test]
    fn release_notes_point_at_the_release_tag() {
        assert_eq!(
            release_notes_url("1.1.0"),
            "https://github.com/sameraskar/muse-windows-wrapper/releases/tag/v1.1.0"
        );
    }
}
