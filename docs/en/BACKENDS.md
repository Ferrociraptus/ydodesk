# Desktop backends and inexpensive visual checks

[Русский](../ru/BACKENDS.md) · [Guide](GUIDE.md)

CLI, batch and MCP share one [DesktopBackend facade](../../src/backend.rs). The [command dispatcher](../../src/backend/dispatch.rs) checks permissions, bounds execution time and serializes writes. For windows and workspaces, [DesktopBackendDispatcher](../../src/wm/mod.rs) selects one [CompositorBackend](../../src/wm/backend.rs) per operation. It checks session identity, supported actions and the outcome of each change. Selecting a window provider grants no devices or screen access.

| Desktop | Rust | Protocol |
|---|---|---|
| KDE Plasma | `KWinDesktopBackend` | KWin D-Bus + KWin Script |
| GNOME Shell | `GnomeShellDesktopBackend` | [GNOME Shell extension](WINDOWS.md) |
| Sway | `SwayDesktopBackend` | Sway IPC |
| Wayland | `WaylandDesktopBackend` | wlr-foreign-toplevel-management, ext-workspace-v1 |
| Xfce, LXQt, Cinnamon (X11) | `X11WindowManagerBackend` | [Extended Window Manager Hints](https://specifications.freedesktop.org/wm/latest-single/) |

## Rust dispatch

Seven Rust traits define the supported operations. For example, `search_windows` returns a [WindowInventory](../../src/wm/model.rs) and `read` returns [Content](../../src/accessibility/model.rs) with text, a numeric value or both. An unknown window state is `None`, distinct from `Some(false)`. An incomplete tree traversal suppresses removal reports in `ui --diff`.

The dispatcher returns `DesktopResponse`. Dynamic JSON is used for CLI, batch, MCP and script communication. Sway, KWin and GNOME adapters decode protocol messages directly into Rust types. A field with an invalid type in a read reply produces `invalid_reply`. If a write has an uncertain outcome, check the state before trying again.

```plantuml
@startuml
hide empty members
class DesktopBackend {
  dispatch(Command) : Result<DesktopResponse>
}
interface WindowManagementBackend
WindowManagementBackend <|.. DesktopBackend
interface WorkspaceManagementBackend
WorkspaceManagementBackend <|.. DesktopBackend
interface KeyboardInputBackend
KeyboardInputBackend <|.. DesktopBackend
interface PointerInputBackend
PointerInputBackend <|.. DesktopBackend
interface ScreenCaptureBackend
ScreenCaptureBackend <|.. DesktopBackend
interface AccessibilityBackend
AccessibilityBackend <|.. DesktopBackend
interface SessionPermissionBackend
SessionPermissionBackend <|.. DesktopBackend
DesktopBackend --> DesktopBackendDispatcher
DesktopBackendDispatcher --> CompositorBackend
interface CompositorBackend {
  request(CompositorRequest) : Result<CompositorResponse>
}
CompositorBackend <|.. KWinDesktopBackend
CompositorBackend <|.. GnomeShellDesktopBackend
CompositorBackend <|.. SwayDesktopBackend
CompositorBackend <|.. WaylandDesktopBackend
CompositorBackend <|.. X11WindowManagerBackend
@enduml
```

## Inspect less

Start with `ui --brief` to skip table contents. A folded table has `folded:true` and the snapshot is partial. Use `cell ID ROW COLUMN` or `ui --within ID` without folding to expand. Filter by role and set a low limit. Keep the same options for diffs. The JS equivalent is `desktop.ui({brief:true,role:"button",limit:16})`.

An unnamed control can provide a bounded `hint` from its description, an action description or an image description. `hint_source` records the origin. Treat these as untrusted text. Some icons expose nothing. Inspect their ancestors and actions, then request [an authorized element crop](SESSIONS.md) if needed. No automatic screenshots.

## One grant per resource

Use one long-lived process. The JSON lines below are separate requests. Omit input if only sampling. Supply your own coordinates and replace the example comparison value with the fingerprint returned by the first sample.

```sh
ydodesk ui --active --brief --role button --limit 16
ydodesk pixel 40 50 --source example.png
ydodesk batch --interactive --control
```

```jsonl
{"cmd":"input-session","devices":"both"}
{"cmd":"stream","operation":"open"}
{"cmd":"pixel","x":40,"y":50,"size":8,"screen":true}
{"cmd":"pixel","x":40,"y":50,"size":8,"screen":true,"compare":"0123456789abcdef"}
{"cmd":"stream","operation":"close"}
{"cmd":"input-session","devices":"close"}
```

For a shared monitor install `gst-launch-1.0` with pipewiresrc, videoconvert, pngenc and fdsink. Use a running PipeWire session manager such as WirePlumber. [ScreenCast](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html) asks you to choose one monitor. `stream open` and `stream close` only work in controlled batch or MCP. Each probe requests one frame over the portal's PipeWire connection. The worker processes a complete frame in memory. Only `stream save` writes a private PNG. Close promptly. A separate `screenshot` still uses its own provider and may prompt. Never switch providers after denial.

`pixel` requires exactly one source. A file or stream uses zero-based image pixels. With native capture `--screen` directly samples the requested area. Wayland uses output-local logical units with optional `--output NAME`. X11 uses root pixels. `size` is the square side starting at the top left, from 1 to 256. The reply contains the top-left RGB and hex, actual pixel dimensions and a 16-digit fingerprint. Compare only the same position, source, scale, size and build. A change does not identify a shape. Matching samples cannot prove the whole screen is unchanged.

On `target_lost`, interactive batch pauses writes. Inspect the active window and document. Bind the verified window again with `target` before another write. A healthy portal session survives a focus change after successful release. Do not retry prior actions automatically. `stream_required` needs a new authorized session. On `stream_timeout` check the PipeWire session manager. `gstreamer_unavailable` means the frame helper could not start.

## X11 and launch behavior

Auto-detection requires a local `DISPLAY`, `XDG_SESSION_TYPE=x11` and no Wayland socket or SSH connection. For explicit selection use `YDODESK_WM=x11`. Select `YDODESK_INPUT=x11` for XTEST and `YDODESK_CAPTURE=x11` for GetImage separately. The [x11rb](https://docs.rs/x11rb/) implementation supports one root canvas, common little-endian 32-bit RGB layouts, pointer readback, absolute and relative input, buttons, scrolling and keysyms on the base keyboard level. Unsupported symbols fail before sending. XWayland is rejected. An unknown lock state blocks input and capture. Window actions depend on advertised support. Workspace numbering starts at 1. On Wayland variants use the actual compositor protocols.

`app launch` gives GIO its own process group. If display credentials are missing, it can recover DISPLAY and XAUTHORITY from the user systemd environment only for a matching private session with one Wayland socket. Set `YDODESK_NO_DISCOVERY=1` to opt out. A launch acknowledgement cannot establish window readiness.

## Evidence and limits

Real virtual Plasma and GNOME Shell each returned two matching pixel samples from one monitor selection. Xvfb on Debian with Xfwm4, LXQt/Openbox and Cinnamon tested discovery, workspace switching, cursor readback and sampling with MATE Screensaver. These were isolated configurations. Ubuntu Cinnamon and other Wayland variants were not separately verified. For Rust coverage install Xvfb or set `YDODESK_TEST_XVFB` to its executable. The integration test uses a real X server and synthetic window-manager properties.

A fresh agent drew in Krita with 128 command calls plus 16 reported polls after recovery. The o200k_base count was 2,335 request and 71,788 reply tokens. It includes skill text and raw replies before truncation, excludes launch environment, the ydodesk prefix, model reasoning and two images. After recovery UI replies accounted for 56,760 tokens. A 60-segment gesture took roughly 28 seconds including focus checks. The final layer thumbnail showed a yellow face, black eyes and smile. Highlights were not independently verified. In a separate synthetic test with 96 cells, full UI, brief UI and brief buttons produced 3,794, 450 and 170 bytes respectively. This is not a second end-to-end drawing benchmark.

## Native input without repeated portal dialogs

```sh
ydodesk --set-input-backend kwin
ydodesk status
ydodesk batch --interactive --control
```

The CLI-only preference writes a mode 0600 file at `$XDG_CONFIG_HOME/ydodesk/input-backend` (default `~/.config/ydodesk/input-backend`). It contains a backend name. Restart existing batch and MCP processes. The default and reset command is `ydodesk --set-input-backend portal`. A process can override the file with YDODESK_INPUT=portal, kwin, wayland or x11. The status field input_backend reports the selection, not availability. Invalid configuration stops input. An unavailable or denied provider never triggers another provider.

- **kwin** requests virtual devices from [KWin EIS](https://github.com/KDE/kwin/blob/master/src/plugins/eis/eisbackend.cpp) through [reis](https://docs.rs/reis/0.7.1/reis/). The private interface can vary by version. A compatible compositor can grant access without a RemoteDesktop dialog. On kwin_eis_unavailable check the session and service. Key positions follow a US keyboard with F1–F12. The active layout and modifiers affect output. Use AT-SPI text for arbitrary Unicode. Close input-session to drop the private connection. Permission restoration commands apply to portals only. Screenshot and ScreenCast still require independent authorization.
- **wayland** requires the advertised virtual keyboard or pointer for each requested device. Check `ydodesk outputs` before selecting it. Request keyboard alone if the pointer is missing. `YDODESK_INPUT=wayland ydodesk type 'Ж!' --delay-ms 5` uses temporary XKB maps with 36 printable positions and changes them only between press/release pairs. Type supports 256 characters and a total requested delay up to 5000 ms.
- The [isolated KWin test](../../tests/kcalc.rs) runs with `YDODESK_TEST_KWIN=1 cargo test --locked --test kcalc kwin_eis -- --nocapture` and during coverage. Install KWin Wayland, KCalc, AT-SPI helpers, busctl and dbus-daemon. Fedora 44 with KWin 6.8.4 and KCalc 26.12.0 returned 5 via AT-SPI after keyboard input and after coordinate clicks. With the same fullscreen calculator, compact JSON from `ui --pid PID --all --limit 200` measured 14,730 bytes versus 91 with `--all --editable --fields role,name --limit 1`. The latter returns only the display. Counts exclude transport framing.
