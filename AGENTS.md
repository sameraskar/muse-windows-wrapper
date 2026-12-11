# Working rules for this repository

Standing rules for any agent or person changing this repository. They are
requirements, not advice.

## Builds

- GitHub Actions is the only build machine. Every build, test and installer run
  happens in `.github/workflows/build.yml` and `.github/workflows/release.yml`.
- Never install or download a Rust toolchain, the Tauri CLI, NSIS or any other
  build dependency on SAM_11. No `rustup`, no `cargo`, no toolchain downloads on
  the target machine, ever. A local `cargo` is not required and not expected.
- Never claim behaviour on SAM_11 from a CI run. CI proves the code compiles,
  passes `cargo fmt --check`, `cargo clippy -D warnings` and `cargo test`, and
  packages. Windows behaviour is proven only in a manual test on SAM_11, with the
  result recorded in `TESTING.md`.
- A change is done when the Actions run for its commit is green. Read the failing
  step and fix the cause; never add `continue-on-error` or skip a step.

## Git access

- Only repository: `https://github.com/sameraskar/muse-windows-wrapper.git`.
- Use the pre-provisioned `GITHUB_TOKEN` environment variable and nothing else.
  Never ask for a token or a password.
- Pass it only as a one-off `http.extraheader` built at runtime from the
  environment variable, per command, and unset the variable afterwards.
- Every network git command also uses `git -c http.sslBackend=openssl`; the
  schannel backend fails inside the sandbox.
- Never store the token: not in git config at any level, not in a remote URL, not
  in a file, a script, a commit or a shell history file.
- Never force-push. Add commits.
- The repository stays private. Do not change its visibility.

## Files

- No em dashes in any file. Use a comma, a colon or two sentences.
- PowerShell files, if any are ever added, are pure ASCII or UTF-8 with a BOM.
  Nothing else opens reliably on this machine.
- Source files are edited with exact text replacement, never with `sed -i` or a
  script that rewrites them.
- Only one approved exception to the no-injection rule exists: the click
  forwarding script in `src-tauri/src/webview_hooks.rs`. Do not add another
  script to the page, and do not widen that one.

## Releases

- The version appears in three places and they must agree: `package.json`,
  `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`.
- Every user facing change gets a `CHANGELOG.md` entry under its version.
- A release is a `v<version>` tag push. The release workflow attaches
  `Muse_<version>_x64-setup.exe` to the GitHub release. Never upload a hand built
  installer.
- `TESTING.md` version references and the frozen regression bar stay current.

## Documentation

- Keep the docs tight: `README.md` for the reader (install, first five minutes,
  configuration, limits), `TESTING.md` for the acceptance script and the frozen
  numbers.
- Every command and path in the docs must match the code and be checkable on the
  machine.
