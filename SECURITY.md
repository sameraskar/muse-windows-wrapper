# Security

Muse is an unofficial, MIT licensed project. It is not made by, endorsed by or
connected to muse.ai or Meta.

## Reporting a security issue

Open an issue at
https://github.com/sameraskar/muse-windows-wrapper/issues and say in the title
that it is a security report. If the details would put other users at risk,
describe the impact first and leave out the step-by-step exploit until a fix is
planned. There is no bug bounty and no guaranteed response time.

Never paste a password, a session cookie or a token into an issue. The log tail
is useful, but read it first and remove anything personal.

## What the app does with your data

- No telemetry, no analytics, no crash reporting, no update check.
- Nothing is sent anywhere except what muse.ai itself loads in the window.
- No native API is exposed to the page. The page is muse.ai in the system
  WebView2 runtime and cannot call into the Rust side.
- One script is injected, and it does one thing: a capture-phase click listener
  that forwards an off-allowlist link click to your default browser with
  `window.open`. It reads no page content, changes no DOM and sends nothing else.
- The only local data is the WebView2 profile (your muse.ai session), the config
  file and the log, all under `%LOCALAPPDATA%\com.samer.musewrapper`.
