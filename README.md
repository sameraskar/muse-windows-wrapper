# Muse

Muse is a personal, unofficial Windows desktop wrapper around
[muse.ai](https://muse.ai). It is not made by, endorsed by or connected to
muse.ai or Meta. It exists so one person, on one machine, gets a real window
with a tray icon, hotkeys, a screenshot shortcut and a shell that gets out of
the way when the window is hidden.

The page itself is untouched: it is muse.ai, loaded in the system WebView2
runtime. There is no page injection, no script that reads or rewrites the site,
and the page gets no native API.

Version 0.1.3 is the link, numbering and toast proof build on top of the 0.1.0
prototype gate. It is unsigned, so Windows SmartScreen will warn the first time
it runs. Choose "More info" and then "Run anyway". There is no code signing
certificate for this project.

## Install

1. Download `Muse_0.1.3_x64-setup.exe` from the GitHub Actions artifact or the
   release page.
2. Run it. It installs per user, in your own AppData, with no administrator
   prompt.
3. Start Muse from the Start menu. The first launch loads muse.ai and asks you
   to sign in on the site itself. Muse never sees the password.

Uninstalling keeps your sign-in profile, because the profile lives outside the
install folder.

## First five minutes

- Sign in to muse.ai in the window. It stays signed in across restarts.
- Press `Ctrl+Alt+M` to hide the window. Press it again to bring it back.
- Press `Ctrl+Alt+S` for a screenshot of the primary screen. It lands on the
  clipboard and Muse comes to the front. Paste with `Ctrl+V`.
- Close the window with X. Muse keeps running in the notification area; the
  first time this happens Windows shows a notification that says so.
- To really quit: right click the tray icon and choose **Quit Muse**.

## Hotkeys

| Action | First choice | Fallback 1 | Fallback 2 |
| --- | --- | --- | --- |
| Show and hide | `Ctrl+Alt+M` | `Ctrl+Shift+M` | `Ctrl+Alt+Space` |
| Screenshot to clipboard | `Ctrl+Alt+S` | `Ctrl+Shift+S` | none |

If another program already owns a combination, Muse tries the next one in the
list and tells you in a notification which one it actually registered. If every
combination is taken it says so and keeps running with tray access only.

Pressing show/hide while the window is visible and focused hides it. While it is
visible but behind other windows it brings it to the front. Hotkeys work while
the window is hidden, minimized or destroyed.

## Quit, hide and the memory ladder

Muse has four states, and they are the whole point of the project:

1. Visible. The page runs normally. Memory looks like a browser tab, which is
   expected.
2. Hidden or minimized. The WebView2 controller is set invisible, the memory
   usage target is set low and the page is suspended, like a sleeping tab.
3. Hidden past the threshold (30 minutes by default). The window and the WebView
   are destroyed completely. Only the small Rust shell and the tray icon remain.
   Summoning recreates the window and reloads muse.ai from the saved profile.
4. Quit. Nothing stays resident.

The threshold is `hidden_threshold_minutes` in the config file.

**Unsent drafts are at risk.** The shell cannot tell whether a voice recording
is running, an upload is in flight or a draft is unsent, because detecting that
would need page injection, which this project does not do. The threshold and the
**Keep ready** toggle are the only protections. If you are about to leave a
long recording or an unsent message, turn **Keep ready** on in the tray menu.

## Tray menu

- **Open Muse**: show and focus the window, recreating it if it was destroyed.
- **Screenshot to clipboard**: same as the hotkey.
- **Keep ready**: when on, the WebView is never destroyed while hidden. Off by
  default.
- **Start with Windows**: when on, Muse starts in the tray at sign-in without
  creating a WebView until you summon it. Off by default.
- **Open Downloads folder**.
- **Quit Muse**: saves state and ends the process.

A second launch of Muse does not start a second copy: it summons the window that
is already running, even if that window is hidden or was destroyed.

## Configuration

One hand editable file:

```
%LOCALAPPDATA%\com.samer.musewrapper\config.json
```

Delete it to return to defaults. If it is missing or corrupt, Muse starts with
defaults instead of failing.

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `window.width` | number | `1400` | Restored window width in logical pixels. Minimum 900. |
| `window.height` | number | `900` | Restored window height in logical pixels. Minimum 600. |
| `window.x` | number or null | `null` | Restored left position. Ignored if it would be off screen. |
| `window.y` | number or null | `null` | Restored top position. Ignored if it would be off screen. |
| `window.maximized` | boolean | `false` | Restore maximized. |
| `hidden_threshold_minutes` | number | `30` | Minutes hidden before the WebView is destroyed. Clamped to 1 to 1440. |
| `gpu_acceleration` | boolean | `true` | Hardware acceleration. Off uses a separate profile, see below. |
| `keep_ready` | boolean | `false` | Never destroy the WebView while hidden. |
| `start_with_windows` | boolean | `false` | Start at sign-in, in the tray. |
| `first_hide_notice_shown` | boolean | `false` | Set by Muse after the first X-to-tray notification. |

### The GPU switch uses its own profile

WebViews with different browser arguments use different data directories, so the
GPU off mode has its own profile folder:

```
%LOCALAPPDATA%\com.samer.musewrapper\webview2-gpu-off
```

Flipping `gpu_acceleration` means signing in again in that profile. The GPU on
profile, `%LOCALAPPDATA%\com.samer.musewrapper\webview2`, is the main one.

## Logs

```
%LOCALAPPDATA%\com.samer.musewrapper\logs\muse.log
```

Plain text, 1 MB per file, at most five files (`muse.log` plus `muse.1.log` to
`muse.4.log`). Lifecycle events only: start, show, hide, suspend result,
destroy, recreate, hotkey registration, blocked navigation origins, navigation
failures, download completion. Never page content, never full URLs, never
anything you typed. Timestamps are UTC.

## Clearing sign-in

Delete the WebView2 profile folder while Muse is not running:

```
%LOCALAPPDATA%\com.samer.musewrapper\webview2
```

The next launch shows muse.ai signed out. Deleting the whole
`%LOCALAPPDATA%\com.samer.musewrapper` folder clears the sign-in profile, the
config and the logs together.

## Downloads

Files go to your Downloads folder with the name the site sends. An existing
file is never overwritten: the second copy becomes `name (1).ext`, and names are
reserved as soon as a download starts so two downloads can never share one. The
chosen name and the WebView2 default path are logged, every toast logs whether
Windows accepted it, and the tray menu has **Open Downloads folder**.

## External links

Anything outside muse.ai and the Meta sign-in hosts opens in your default
browser instead of inside the window, once per click even when the page opens it
through a new window or a plain link. Muse registers one small script on the page
that forwards an outside click to the browser when the site's own script would
otherwise swallow it; it reads no page content, changes nothing on the page and
sends nothing except that one `window.open` call. The window itself allows
muse.ai, facebook.com, meta.com and instagram.com and their subdomains, so
account sign-in finishes inside Muse. Every external request and blocked
navigation is logged by origin only (scheme and host, never the path), so the
allowlist can be completed from evidence if a flow ever needs one more host.

## What this build is not

- No auto-updater, no Microsoft Store listing, no code signing.
- No settings window. The tray toggles and the config file are the settings.
- No watched folder, no screenshot region selection, no configurable hotkeys.
- No telemetry and no analytics of any kind.

## Building it

Builds run on GitHub Actions, not on the target machine. The workflow in
`.github/workflows/build.yml` installs Node and Rust, generates the icon set from
`src-tauri/icon-source.png`, runs `cargo fmt --check`, `cargo clippy -D warnings`,
`cargo test` and `npx tauri build`, then uploads the NSIS installer artifact.
Pushing a `v*` tag runs `.github/workflows/release.yml`, which attaches the same
installer to a GitHub release with the matching changelog section.

Pinned versions: Tauri 2.13.0, tauri-build 2.8.0, Tauri CLI 2.13.0, the official
plugins global-shortcut 2.4.1, single-instance 2.5.5, autostart 2.7.0,
notification 2.8.1, opener 2.7.3, webview2-com 0.39.1 and windows 0.62.2 (the
versions Tauri 2.13.0 itself resolves; autostart 2.7.0 needs tauri ^2.12, which
is why the first pin could not resolve at all).
