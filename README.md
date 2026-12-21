# ydodesk

**Let your agent use Linux apps by reading their controls.**

[![Linux checks](https://github.com/Ferrociraptus/ydodesk/actions/workflows/linux.yml/badge.svg?branch=main)](https://github.com/Ferrociraptus/ydodesk/actions/workflows/linux.yml)
[![Release](https://img.shields.io/github/v/release/Ferrociraptus/ydodesk)](https://github.com/Ferrociraptus/ydodesk/releases/latest)

[Get started](#getting-started) · [Agent skill](#2-add-the-agent-skill) · [MCP setup](#connect-an-mcp-client) · [English manual](docs/en/README.md) · [На русском](docs/ru/README.md)

Ask an agent to **check a spreadsheet total, fill a form or arrange two windows side by side**. With ydodesk it can ask for a handful of fields, act on the right window and check what changed. A Rust binary provides a CLI, an interactive JSON Lines session and one local MCP tool.

> **What counts as success?** In the [calculator test](tests/kcalc.rs), ydodesk presses accessible buttons and reads the display back after each step. The test sees `2` → `2+` → `2+3` → `5`. It needs no screen capture, image model or calculator plugin.

| When you need to… | Use | Check the result with |
| --- | --- | --- |
| Find a button or an editable field | [AT-SPI roles, names and hints](docs/en/GUIDE.md) | `read`, `wait` or `expect` |
| Move a window or change workspace | [Window controls](docs/en/WINDOWS.md) | Actual geometry and active window ID |
| Make a series of decisions in one app | [Bounded JavaScript](docs/en/SESSIONS.md) | Return only the values the agent needs |
| Work with a custom canvas | [Guarded keyboard and pointer input](docs/en/AUTOMATION.md) | Document state or an authorized [pixel check](docs/en/BACKENDS.md) |

## Why choose ydodesk?

If you need to know whether a spreadsheet total is correct, ask for the cell value. A screenshot workflow sends the agent an image to interpret. A keyboard macro can enter the formula but needs a separate check. With ydodesk, the agent can read the result, compare it locally and return a single yes or no. This works best when the app exposes accessible controls.

### ydodesk vs. kwin-mcp

**The latest CLI agent completed all 12 tasks in 39 exchanges, using 25.3% fewer estimated payload tokens than the earlier kwin-mcp run.** Both could take screenshots. The CLI agent checked spreadsheet formulas through accessibility, inspected its drawing in Krita and confirmed that input was blocked after focus moved.

| Fresh agent | Passed | Task commands | Batch or client exchanges | Images / tokens ≈ | Total tokens ≈ | Seconds |
|---|---:|---:|---:|---:|---:|---:|
| kwin-mcp 0.12.0 | 11/12 | 163 | 48 | 4 / 4,196 | 20,008 | 531 |
| ydodesk CLI A (`--stats`) | 11/12 | 369 | 111+ | 0 / 0 | 66,432 | ≥909 |
| ydodesk CLI B | **12/12** | 247 | 42 | 5 / 3,120 | **15,087** | **433** |
| ydodesk CLI C | **12/12** | 190 | 53 | 7 / 3,343 | 18,315 | 481 |
| ydodesk CLI E | **12/12** | **161** | **39** | 5 / 4,494 | **14,952** | **388** |

Most savings came from startup and discovery (1,041 vs 5,488 tokens). Task traffic alone was 13,911 vs 14,520 tokens. The two-command lead is small. A sequence of chords counts as one `keys` command. The latest run used no nested scripts. Trial D stopped on session lock after nine verified tasks. See the [per-task comparison](docs/en/BENCHMARK.md#trial-e-after-cli-optimization) for the full accounting.

These are individual runs on isolated KWin desktops using a development build of ydodesk. The counts cover tool traffic and estimated image tokens, not model reasoning. See [all 12 tasks, limitations and the previous MCP comparison](docs/en/BENCHMARK.md).

## Getting started

### 1. Install ydodesk

Download the **DEB** or **RPM** from [GitHub Releases](https://github.com/Ferrociraptus/ydodesk/releases/latest) for x86-64 Linux. Compare its digest with the published `SHA256SUMS`. Packages are unsigned.

```sh
# Fedora
sudo dnf install ./ydodesk-0.1.1-1.x86_64.rpm

# Debian or Ubuntu
sudo apt install ./ydodesk_0.1.1-1_amd64.deb
```

<details>
<summary>Build from source with Rust</summary>

Install [rustup](https://rustup.rs/) and a system linker. The checkout pins the toolchain and dependencies.

```sh
git clone https://github.com/Ferrociraptus/ydodesk.git
cd ydodesk
cargo install --path . --locked
```

Cargo normally installs to `~/.cargo/bin`. See [portable builds and package verification](docs/en/PORTABILITY.md).

</details>

### 2. Add the agent skill

From the project where you use Codex, Claude Code, Cursor or another [supported agent](https://github.com/vercel-labs/skills), run **one** of these commands. Choose your agent in the installer.

```sh
# Current project
npx skills add Ferrociraptus/ydodesk --skill ydodesk

# All your projects
npx skills add Ferrociraptus/ydodesk --skill ydodesk -g
```

The [small discovery skill](skills/ydodesk/SKILL.md) teaches the agent when to use ydodesk. It loads the detailed instructions from `ydodesk --skill` on demand, so they match the installed binary. Node.js is only needed for the installer. No `package.json` or MCP configuration is required for CLI use.

### 3. Try a read-only task

Open a native app in your graphical session. Run these commands as the signed-in user from the same environment as your agent.

```sh
ydodesk status
ydodesk window-search --active --fields id,pid,app_id
ydodesk ui --active --interactive-only --fields role,name,hint --limit 12
```

Then ask your agent:

> Use ydodesk to list up to five controls in the active window. Which ones can I edit? Keep the window unchanged and use no screenshots.

If the list is empty, check `ydodesk capabilities` and `ydodesk diagnose PID` with the observed process ID. Some apps expose only part of their interface. [Troubleshoot missing controls](docs/en/GUIDE.md#5-errors-and-limits).

## Automate a workflow

**One check** — use a direct command. **Several actions** — keep references alive in one process. This example asks for two small observations and reports execution costs on stderr.

```sh
ydodesk batch --interactive --compact --stats
```

```jsonl
{"cmd":"window-search","active":true,"fields":["ref","pid","app_id"]}
{"cmd":"ui","active":true,"editable":true,"fields":["role","name"],"limit":5}
```

**Repeated decisions** — use `ydodesk --skill=js`. For example, replace the PID and accessible label below with ones you discovered.

```sh
ydodesk js --pid 1234 'desktop.getByRole("entry",{name:"Search"}).read().text'
```

In a persistent session, [name a script](docs/en/SESSIONS.md#repeated-workflows-and-recovery) once and pass fresh JSON arguments on each run. Each execution has a fresh JavaScript environment. The name stays bound to its original PID and write mode.

### Connect an MCP client

Use the absolute path from `command -v ydodesk` in your client's configuration.

```json
{"mcpServers":{"ydodesk":{"command":"/usr/bin/ydodesk","args":["serve"]}}}
```

The `desktop` tool accepts requests like `{"command":{"cmd":"capabilities"}}`. Batch and MCP start read-only. Add `--control` only for authorized changes. JavaScript writes also require `"write":true`. Read access can reveal private text.

## What works on my desktop?

AT-SPI depends on the application. Window management, keyboard, mouse and capture depend on the session. Check them separately with `ydodesk capabilities`.

- **KDE Plasma** — [KWin input and region capture](docs/en/BACKENDS.md) are separate options.
- **GNOME** — see [window integration](docs/en/WINDOWS.md) and [portal tests](docs/en/PORTAL_TESTS.md).
- **Sway and wlroots** — [native Wayland input](docs/en/AUTOMATION.md) and capture depend on advertised protocols.
- **X11 desktops** — see [backend support](docs/en/BACKENDS.md) for Xfce, LXQt and Cinnamon.

<details>
<summary>Session access, separate accounts and reducing permission prompts</summary>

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

</details>

<details>
<summary>Build, test and contribute</summary>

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

</details>
