# Portability and measured cost

[Russian](../ru/PORTABILITY.md) · [Guide](GUIDE.md) · [Architecture](DESIGN.md) · [Protocol survey](RESEARCH.md)

<a id="packages"></a>
## Linux packages

The test container has its own system bus. It removes the Fedora KWin executable's realtime scheduling capability inside that container only. The KCalc test keeps real KWin EIS input and AT-SPI checks on GPU-less runners. ScreenShot2 uses a private D-Bus peer with synthetic frames there. The real virtual KWin capture check runs with a render node. Avoid requesting ScreenShot2 from KWin 6.8.4 in a virtual session without a render device. That configuration crashed in the compositor's EGL path during testing.

[GitHub Actions](../../.github/workflows/linux.yml) runs on push, pull request and manual dispatch. The Fedora 44 container runs formatting, Clippy, tests, virtual KWin with KCalc, Xvfb, the 90% line coverage gate per file and overall, a GNU release build and embedded skill checks as a regular user. After success an Ubuntu job packages one static x86-64 executable twice, compares payloads and installs both packages in fresh offline containers.

Download the ydodesk-linux-x86_64-COMMIT_SHA artifact from a successful run and extract it in an empty directory. Retention is 14 days. Check the source of the archive and run `sha256sum -c SHA256SUMS` before installing. Checksums detect corruption. Packages are unsigned. On Debian or Ubuntu use `sudo apt install ./ydodesk_0.1.2-1_amd64.deb`. On Fedora use `sudo dnf install ./ydodesk-0.1.2-1.x86_64.rpm`. Substitute the actual filename. Run `/usr/bin/ydodesk --version` and check `command -v ydodesk` if you previously installed via Cargo. Remove with `sudo apt remove ydodesk` or `sudo dnf remove ydodesk`.

Local builds need Make, Bash, Rust with musl, binutils, jq, dpkg-deb, rpmbuild, rpm2cpio, cpio, tar and coreutils. On Debian also install musl-tools. From the repository root run

```sh
rustup target add x86_64-unknown-linux-musl
make -f packaging/Makefile
cd target/packages
sha256sum -c SHA256SUMS
```

Version comes from Cargo.toml. Packages contain the executable with embedded skills and README. They register no KWin permissions, devices, services or extensions. The project has no declared license. The RPM uses LicenseRef-Unspecified and the DEB uses a local maintainer address. Confirm licensing and contact information before external distribution. No release is published.

## Choose the smallest useful request

Use the single MCP tool `desktop` or the matching CLI commands. Identify a provider by its protocol and a target by its current ID. Application names, localized labels, distribution versions and desktop environment variables cannot establish that an operation is available.

| Question | Start here | What to check next |
|---|---|---|
| Which services are running? | `capabilities` lists selected service flags and the player count | `status` checks lock and portal state. An inactive service may be activatable. A registered one may deny a request |
| Which app is active? | `snapshot` reports counts and candidate PIDs without titles | `apps`, then `windows --pid PID` when needed. A missing AT-SPI window can still be visible |
| Can I control this widget? | `find PID --role ROLE --limit 5`, then `inspect ID` | Choose one advertised action. Narrow with `--within ID`. A partial result cannot prove absence |
| Did the change happen? | `wait ID --text TEXT`, `--value NUMBER` or `--state STATE` | When the answer is unknown, use `read ID --limit 80`. Never rerun a change just because its effect was slow |
| What if the widget has no semantics? | Check for a shared service such as [MPRIS](https://specifications.freedesktop.org/mpris/latest/) | If the target and focus are known, consider user-approved [RemoteDesktop](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) input. Stop if the target or permission remains uncertain |

`players` discovers owners of `org.mpris.MediaPlayer2.*` on the session bus. The common path `/org/mpris/MediaPlayer2` is part of the protocol. Preserve the full instance suffix. `players --actions` asks for additional flags only on request. Before a change, ydodesk resolves the owner again and checks the requested operation on that connection. A restarted application can reuse a well-known name between commands. Refresh discovery after a restart. No track metadata is requested.

## Compatibility boundaries

- **Linux session.** AT-SPI and MPRIS can operate independently of the compositor. Applications, accessibility bridges and sandboxes determine what is visible. A [Wayland registry](https://wayland.freedesktop.org/docs/html/apa.html) describes globals available to this client. It cannot provide a universal tree of other clients' widgets.
- **Screen state.** When no saver provides a state, the optional GNOME Shell bridge can report an unlocked user session. The client asks registered ScreenSaver services for `GetActive` using the freedesktop and GNOME paths and the published interfaces of [Xfce](https://github.com/xfce-mirror/xfce4-screensaver/blob/master/src/gs-listener-dbus.c), [MATE](https://github.com/mate-desktop/mate-screensaver/blob/master/src/gs-listener-dbus.c) and [Cinnamon](https://github.com/linuxmint/cinnamon-screensaver/blob/master/src/constants.py). A positive report blocks protected commands. When no supported provider confirms inactivity, `read`, `inspect`, `wait` and changes fail closed. A screen saver can be active without a password lock.
- **Workspaces.** The [window guide](WINDOWS.md) documents KDE, GNOME, Sway and protocol-based providers. Window listing, focus and workspace activation are independent capabilities. Missing interfaces leave general AT-SPI operations available.
- **Portals.** Backend support, permission prompts and device grants vary independently. Never infer control from screen sharing support. [Explicit captures](AUTOMATION.md) default to the Screenshot portal. No operation requires root or raw devices.

## Build for another machine

Build natively on the destination when possible. For compatible x86-64 machines, the optional [Rust musl target](https://doc.rust-lang.org/rustc/platform-support.html) avoids a dependency on the destination's glibc version.

```sh
rustup target add x86_64-unknown-linux-musl
cargo build --release --locked --target x86_64-unknown-linux-musl
./target/x86_64-unknown-linux-musl/release/ydodesk --version
```

The resulting static PIE still needs the target session's services. A static binary cannot supply a missing accessibility tree, portal backend or a permission grant. Run the following in a terminal in the target session.

```sh
ydodesk capabilities
ydodesk status
ydodesk outputs
ydodesk snapshot
ydodesk players --actions
```

## Verification matrix

These observations apply to the tested x86-64 builds. They are separate checks of deployment, protocols and real applications.

| Environment | Verified | Remaining limits |
|---|---|---|
| Fedora 44, Plasma, KWin 6.8.4 | Read-only checks of AT-SPI, Wayland output, portal capabilities, workspace count and two MPRIS players reporting four and five actions | No changes or global input on the live desktop |
| Fedora 44, virtual KWin, KCalc 26.12.0, GNU and musl builds | Real Qt buttons, intermediate text and result `5` via `act`, `wait`, `read` on a private session bus | One application's accessibility implementation |
| Fedora 42 and 43, Debian 13, Ubuntu 24.04.4 containers | Both binaries started. Version, help, skill and offline `status` and `capabilities` checks passed | No graphical session or network |
| Alpine 3.23 container | Same checks for the static musl binary | No graphical session or GNU test |
| [Virtual KDE, GNOME and Sway](PORTAL_TESTS.md) | Real RemoteDesktop keyboard and mouse, KCalc Text and Screenshot PNG | Sway uses native Wayland input and capture with its own swaylock supervisor. Sway tested with two virtual outputs at 125% and 150% |
| Isolated D-Bus and Wayland test doubles | Five ScreenSaver interfaces, conflicting lock states, absent services, simultaneous player instances, AT-SPI, portal and compositor responses | Full desktop logins remain unverified. Separate [headless tests](WINDOWS.md) exercise real KWin, GNOME Shell, Sway and labwc |

## Reproduce the measurements

Run on a machine with the dependencies in the [guide](GUIDE.md). The [test](../../tests/kcalc.rs) creates a private home, runtime directory, D-Bus, virtual compositor and calculator. It presses each button once, waits locally, then reads each value independently.

```sh
YDODESK_MEASURE=1 cargo test --locked --release --test kcalc -- --ignored --nocapture
```

One Fedora 44 GNU release run with Rust 1.100.1 produced the following results. Each row uses 21 separate CLI invocations after the calculation. Times include process startup and JSON parsing. The median and p95 are the 11th and 20th sorted observations. Size is compact result JSON in bytes, excluding transport framing. These are local samples, not token counts or latency guarantees.

| Request | Bytes | Median ms | p95 ms |
|---|---:|---:|---:|
| `apps` | 89 | 2.072 | 2.334 |
| `find PID --role button --state showing --limit 50` | 4746 | 14.542 | 15.862 |
| `find PID --role text --state editable` | 300 | 11.858 | 14.437 |
| `read ID` | 56 | 2.712 | 3.254 |
| `wait ID --text 5` with an existing match | 16 | 2.973 | 3.519 |

Reuse a fresh ID for verification. A known result can be checked in 16 bytes. An unknown result requires a content read. An actual wait includes application latency and polling delays. Longer-lived modes can reuse the AT-SPI connection. This run did not measure MCP latency. [Control research](CONTROL.md) and [service research](INTEGRATIONS.md) discuss event-based checks and other shared protocols.
