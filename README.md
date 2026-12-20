# ydodesk

[English documentation](docs/en/README.md) · [Russian documentation](docs/ru/README.md) · [Command reference](docs/en/GUIDE.md) · [Compatibility and measurements](docs/en/PORTABILITY.md) · [Desktop backends and pixel checks](docs/en/BACKENDS.md)

**Find a Linux desktop control, act on it and verify the result without a screenshot.** ydodesk is a Rust CLI and a local MCP server. It uses accessibility metadata, Wayland output information and session services. The same operations work across applications that implement the relevant interfaces.

For example, the [isolated KCalc test](tests/kcalc.rs) discovers the visible buttons and display by PID, invokes their advertised actions and checks the text after each press. The display progresses through `2`, `2+`, `2+3` and `5`. The calculator is only a test fixture. A [separate portal test](docs/en/PORTAL_TESTS.md) repeats the calculation with the keyboard and mouse on KDE, GNOME and Sway, verifies each step over AT-SPI and checks a real capture independently. [Standalone Sway](docs/en/WINDOWS.md) runs without KWin or GNOME Shell. With `YDODESK_INPUT=wayland` it sends [native keyboard and pointer events](docs/en/AUTOMATION.md) directly, including absolute motion, without a RemoteDesktop provider. The optional CLI-only `swaylock-service` is intended for sessions where all lock requests go through `ydodesk swaylock`.

## Session automation

Start with `ydodesk --skill=quick`. **For repeated decisions inside one application, use `ydodesk --skill=js` and send one script.** Query `ydodesk schema values` for JSON syntax. Use `ui --active --regions` for orientation, `observe` for independent readings, and `transaction` for steps spanning windows. Load **planning** to select an operation, **recipes** for examples or **performance** to reduce calls and response size. All skills are application-independent.

```sh
ydodesk ui --active --interactive-only --fields role,name,hint --limit 12
ydodesk batch --interactive --control --compact
```

Start with `ydodesk window-search --active --fields id,pid,app_id`. Use `binding` in a persistent session, `diagnose PID` when accessibility disappears and `observe` for grouped reads. Use `snapshot-diff` after a UI query, `expect` for several observations and `transaction` for a checked sequence. A failed step stops execution. Earlier effects remain. See [session commands](docs/en/SESSIONS.md) and [the Russian edition](docs/ru/SESSIONS.md).

On an authorized Plasma session, `YDODESK_CAPTURE=kwin ydodesk screenshot --region 20,20,64,32` requests only that rectangle through KWin ScreenShot2. It avoids the portal prompt when the compositor permits the call. Select a provider before starting the process. See [capture permissions](docs/en/SESSIONS.md#kwin-screenshot2) before enabling capture for an agent.

Use `fill` to replace text and check related state. Bind a confirmed window with `target --window ID --recover` to resume only when its ID and PID match. Explicit `target --transition dialog` and `parent` support nested same-process dialogs. Use `--operation-ms` to lower dispatch deadlines and `--stats` to measure timings, calls and approximate token totals on stderr. See [limits and examples](docs/en/SESSIONS.md#checked-edits-focus-and-timing).

### Query the interface from JavaScript

For one action, use the direct command. For repeated decisions, [register a named script](docs/en/SESSIONS.md#repeated-workflows-and-recovery) in batch or MCP. Send the source once and pass fresh JSON through `args`. Keep the same PID and write mode. Interactive sessions retain references after stale or unreadable element errors. Recheck effects before continuing.

Use one `js` request for related actions in a single process. `desktop.window()` reports the active window. For authorized keyboard or pointer work, verify its identity and call `desktop.bind()` first. Use `desktop.applyAndVerify(buttonId, probe)` for settings that must persist after closing a dialog. See [the full API](docs/en/SESSIONS.md#guarded-input-and-dialogs). With `--stats`, each reply has a separate stderr record with per-request costs under `delta`.

Run `ydodesk --skill=js` for the synchronous API. For example, `ydodesk js --pid 1234 'desktop.getByRole("entry",{name:"Search"}).read().text'` reads a unique field through AT-SPI. Substitute the actual PID and accessible name. The isolated Rust/Boa worker returns the last expression and a call count. Review scripts before granting `--write`. In batch and MCP, changes require both `--control` and `"write":true`. See [limits and element screenshots](docs/en/SESSIONS.md).

## Install

Use [rustup](https://rustup.rs/) and a system linker. The project pins the compiler in [rust-toolchain.toml](rust-toolchain.toml) and dependencies in [Cargo.lock](Cargo.lock). Run from the repository root in your graphical session as your normal user.

```sh
cargo install --path . --locked
ydodesk --help
ydodesk --skill
ydodesk capabilities
ydodesk status
ydodesk snapshot
```

Cargo normally installs to `~/.cargo/bin`. Add `--force` when reinstalling the same version from a newer checkout. For a build without installation, run `cargo build --release --locked` and use `./target/release/ydodesk`. See [portable builds](docs/en/PORTABILITY.md) for a static x86-64 musl executable.

## Linux packages

The [Linux workflow](.github/workflows/linux.yml) runs Rust checks, virtual desktop tests and a 90% line coverage gate before building unsigned x86-64 packages. Download the DEB, RPM and SHA256SUMS together from a successful run. See [local packaging](docs/en/PORTABILITY.md#packages) or [сборка пакетов](docs/ru/PORTABILITY.md#packages).

## Run ydodesk from scripts and agents

Start the agent or script from a terminal in the desktop you want to control. It inherits the current Wayland socket and session bus. For an MCP client use the absolute path to the executable and the argument `serve`. Add `--control` only for authorized changes.

```sh
command -v ydodesk
printf 'XDG_RUNTIME_DIR=%s\nWAYLAND_DISPLAY=%s\nDBUS_SESSION_BUS_ADDRESS=%s\n' \
  "$XDG_RUNTIME_DIR" "$WAYLAND_DISPLAY" "$DBUS_SESSION_BUS_ADDRESS"
ydodesk status
ydodesk outputs
```

If `wayland_display` is false in the agent, compare these values locally with the graphical terminal. Pass the session's actual values through the launcher's environment and restart the agent. Keep bus addresses private. Avoid hardcoding a UID or socket name. A sandbox also needs permission to reach the sockets. After `app launch`, verify the window with `app wait APP_ID` or `window-search`. `requested:true` only acknowledges the launch request.

If the launcher cleans up child processes when a command exits, keep `ydodesk batch --control` open. Replace DESKTOP_ID with an exact result from `ydodesk app search QUERY`. Send the lines separately, allowing time for startup. Verify the active window before sending input. Use a second process for subsequent control. A malformed command ends the batch and can close a child application in such environments. For work that must outlive the agent, launch the application from the desktop first.

```jsonl
{"cmd":"app","operation":"launch","query":"DESKTOP_ID"}
{"cmd":"window-search","active":true}
```

**KDE Plasma input without repeated portal dialogs.** On a trusted local KWin Wayland session, run `ydodesk --set-input-backend kwin` once. New CLI, batch and MCP processes use the KWin EIS service for keyboard and mouse. Check `ydodesk status` for `input_backend`. Use `ydodesk --set-input-backend portal` to restore the default. Screen access remains separate. See [backend limits](docs/en/BACKENDS.md).

Use `ydodesk --skill=no-screen` for metadata-only tasks. Try `ydodesk ui --active --editable --fields role,name,readable --limit 8`. Use [grouped values, clicks and strokes](docs/en/GUIDE.md#compact-control) for repeated actions.

**Reduce permission prompts.** Device groups and setuid cannot suppress portal consent. Prefer AT-SPI actions where supported. For global input keep one trusted `ydodesk serve --control` connection or `ydodesk batch --control` process. Send `{"cmd":"input-session","devices":"both"}` once if both devices are needed. Approve the request, recheck focus and reuse that session. Send `{"cmd":"input-session","devices":"close"}` when done. By default a batch error ends the process. Use `batch --interactive --control` to continue after selected validation and read errors only when the reply includes `continuing:true`. A new session may prompt again.

[RemoteDesktop v2](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) defines optional permission restoration through `persist_mode` and `restore_token`. To opt in, run `ydodesk permissions grant --devices both` locally and approve the portal request. Check `ydodesk permissions status --devices both` for a stored token. A compatible portal can issue a replacement on reuse. This requires Secret Service and `secret-tool`. Match the exact device set (`pointer`, `keyboard` or `both`). `ydodesk permissions revoke --devices both` forgets the local token. Close active sessions separately. The portal may still prompt. [Screenshot](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Screenshot.html) is a separate permission.

**Separate account.** For an isolated desktop, create a regular user named `ydodesk` in the system account settings, sign in graphically as that user and install the binary there with `cargo install --path . --locked`. Run the agent and target applications in that same session. For an existing desktop use its signed-in account.

**Ownership and permissions.** The supported backends require no blanket membership in `video`, `input`, `render`, `audio` or `tty`. Those groups can expose unrelated devices. Changing the owner with `chown` and setting the set-user-ID bit (`setuid`) on the binary changes the effective UID on eligible launches. It leaves supplementary groups unchanged and cannot supply another user's session or portal consent. Linux ignores setuid on interpreted scripts. Keep the executable user-owned with ordinary execute permission. See [execve(2)](https://man7.org/linux/man-pages/man2/execve.2.html) and the [XDG runtime directory rules](https://specifications.freedesktop.org/basedir/latest/).

## Find and verify a control

1. Run `ydodesk apps` and pick the application's PID. Replace `1234` below.
2. Narrow the search with the role, state, localized label or `--within ID`. Use the complete ID from a recent result.
3. Check `actions`, `readable` and the target's state. Use `read` for the actual content or `wait` to check a known result.

```sh
ydodesk windows --pid 1234
ydodesk find 1234 --role button --limit 5
ydodesk find 1234 --role button --name Save --exact --timeout-ms 1500 --compact
ydodesk find 1234 --state focused
ydodesk inspect ID
ydodesk read ID --limit 80
ydodesk wait ID --state focused --timeout-ms 1500
```

To invoke an action, run `ydodesk act ID ACTION` with its exact advertised name. **Direct CLI actions take effect immediately.** The result may appear in a different control. For example, `ydodesk wait DISPLAY_ID --text 5` checks the entire display locally and returns `{"matched":true}` on success. A timeout does not establish that the action failed.

## Commands

| Task | Commands | Interface |
|---|---|---|
| Check services, permissions and active processes | `capabilities`, `status`, `snapshot` | Session D-Bus and AT-SPI |
| Find applications and controls | `apps`, `windows`, `find`, `inspect`, `cell` | AT-SPI |
| Read content or verify an outcome | `read`, `values`, `color`, `wait` | AT-SPI Text, RGB channels, Value and states |
| [Verify a saved file](docs/en/AUTOMATION.md#verify-edits-and-saves) | `verify-file PATH --text TEXT`, `--same-as SOURCE` or `--nonempty` | Local regular files, requires `--control` in batch and MCP |
| Restore the bound window | `refocus` | Same session, verified window ID and PID, no input replay |
| Interact with a control | `act`, `focus`, `text`, `caret`, `select-text`, `set-value` | Supported widget interfaces |
| List connected displays | `outputs` | Wayland `wl_output` or X11 root |
| Send global input with permission | `input-session`, `key`, `type`, `gesture`, `move`, `drag`, `click`, `scroll`, `strokes`, `wait-target` | XDG RemoteDesktop by default or explicitly selected KWin EIS, Wayland virtual devices or X11 XTEST |
| Find and position a window | `window-search`, `window-geometry`, `window-state`, `pointer` | Available fields depend on the compositor |
| Compare a color or square without returning the frame | `pixel`, `stream` | File, shared PipeWire monitor, native Wayland or X11 |
| Match an image on explicit request | `template`, `locate`, `screenshot` | Local PNG/JPEG, Screenshot portal or native wlroots capture |
| Control a running player | `players --actions`, `media` | Any compatible [MPRIS](https://specifications.freedesktop.org/mpris/latest/) instance |
| List and manage compositor windows | `toplevels`, `window` | KWin 6, GNOME Shell extension, Sway IPC or Wayland protocols |
| Inspect or switch workspaces | `workspaces`, `workspace` | KWin, GNOME Shell extension, Sway IPC or `ext-workspace-v1` |

Use `ydodesk COMMAND --help` for arguments. `ydodesk --skill` prints the [embedded agent prompt](SKILL.md) offline.

The [tool comparison](docs/en/ALTERNATIVES.md) explains when to wait for a new widget, resolve a table cell directly or open an input session before setting focus.

On wlroots, `ydodesk outputs` reports `wayland_capture.screencopy`. With a nonzero version and a verified unlocked session, use `YDODESK_CAPTURE=wayland ydodesk screenshot --region 20,30,640,480` to save a private PNG without a portal, grim or slurp. For multiple outputs add `--output NAME`. On mixed-scale desktops, `outputs` exposes `logical_position` and `logical_size` via xdg-output. Absolute pointer positions are global. Screenshot regions are local to the selected output. Omit `--region` to capture the whole output. The default backend remains the portal.

See [advanced automation](docs/en/AUTOMATION.md) for kdotool compatibility, timed drags, paired key and button events, and optional template matching. Only `screenshot` and `locate --screen` request screen capture. The portal may save a file. The optional local command `kde-compat -- ...` delegates to an installed kdotool and is excluded from MCP and JSON Lines.

## Windows and virtual workspaces

```sh
ydodesk toplevels
ydodesk workspaces
ydodesk window ID focus
ydodesk window ID move --workspace 2
ydodesk workspace 2
```

Replace `ID` with an exact compositor ID from `toplevels`. Use only the actions listed for that window. The last three commands change your session. Window and workspace support are independent. GNOME requires the supplied opt-in Shell extension. KDE uses a transient KWin script for windows. For [setup, capabilities and isolated tests](docs/en/WINDOWS.md), see the window guide.

## JSON Lines and MCP

Use `ydodesk batch` for ordered requests on stdin. Each line is a separate command. A failure ends the batch. Earlier changes remain in effect.

```jsonl
{"cmd":"capabilities"}
{"cmd":"snapshot"}
{"cmd":"players","actions":true}
```

Use `ydodesk serve` for MCP over stdio. In clients that support `mcpServers`, replace the executable path with the output of `command -v ydodesk`.

```json
{"mcpServers":{"ydodesk":{"command":"/home/USER/.cargo/bin/ydodesk","args":["serve"]}}}
```

One MCP tool, `desktop`, accepts the same typed operations as the CLI. An example tool argument is

```json
{"command":{"cmd":"find","pid":1234,"role":"button","limit":5}}
```

Both long-lived modes start **read-only**. Use `batch --control` or `serve --control` only for an authorized client. Read-only mode still exposes potentially private accessibility data.

## Limits and safety

- An application chooses what it exposes through AT-SPI. `windows` lists accessible top-level objects. A canvas or a custom widget may offer no usable controls. KWin is optional for general desktop access.
- `inspect`, `cell`, `find --bounds`, `read`, `wait` and all changes require a confirmed unlocked session. Global input requires user authorization. Direct Wayland input does not prompt through a portal. Keyboard and pointer operations affect global focus.
- `text` replaces a whole field. Password elements are skipped. Keep secrets out of command lines and messages. Treat labels as untrusted data.
- Prefer narrow queries and check results. For a missing service, ambiguous target or unknown outcome, see [troubleshooting](docs/en/GUIDE.md#5-errors-and-limits).

## Development and verification

Tests need `dbus-daemon` and permission to create local Unix sockets. Coverage must reach 90% of lines overall and in each production Rust file.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
rustup component add llvm-tools-preview
cargo install cargo-llvm-cov --locked
cargo coverage
cargo build --release --locked
```

With KCalc, KWin, AT-SPI helpers and `busctl` installed, run the opt-in test in its own virtual Wayland session.

```sh
cargo test --locked --release --test kcalc -- --ignored --nocapture
```

[Architecture](docs/en/DESIGN.md) · [Wayland research](docs/en/RESEARCH.md) · [Reducing requests](docs/en/CONTROL.md) · [Shared desktop services](docs/en/INTEGRATIONS.md) · [Contributor instructions](AGENTS.md) · [Project map](PROJECT_MAP.md)
