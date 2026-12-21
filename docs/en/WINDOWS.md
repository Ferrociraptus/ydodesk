# Windows and virtual workspaces

[Russian](../ru/WINDOWS.md) · [Guide](GUIDE.md) · [Portability](PORTABILITY.md)

## Switch and pin input

Start `ydodesk batch --interactive --control --compact`. Choose the exact row from the first reply. Replace both example values before sending the second line.

```jsonl
{"cmd":"window-search","fields":["ref","pid","active","app_id"]}
{"cmd":"switch","window":"@w1","pid":123}
```

Wait for `bound:true` before input. The session checks identity before and after activation and replaces the previous binding only on success. A positive PID is required. This works in controlled batch and MCP sessions. A standalone invocation cannot retain a binding. After `target_lost` check `binding` and use `refocus` for the original target. Never repeat an uncertain change.

## Choose the right ID

`windows` lists top-level AT-SPI objects. Use their IDs to explore accessible controls. `toplevels` lists compositor windows. Use these IDs with `window`, `window-geometry`, `window-state` and `window-search --id`. See [placement, search and properties](AUTOMATION.md). An application can have several windows. A PID or title alone may be ambiguous.

```sh
ydodesk status
ydodesk workspaces
ydodesk toplevels
ydodesk toplevels --titles
```

Look at `backend`, `items`, the target's `actions` and `truncated`. The limit is 256 windows. Titles are opt-in and limited to 160 characters or fewer. Some protocols deliver titles to the client even when they are omitted from the result. Available fields depend on the protocol. Missing state is unknown. Use `--titles` only when needed. A changed ID requires rediscovery.

Replace `ID` below with the entire compositor ID. Each command changes the desktop. Switch to a workspace with `workspace`. Move a window there with `window ID move`.

```sh
ydodesk window ID focus
ydodesk window ID maximize
ydodesk window ID unmaximize
ydodesk window ID minimize
ydodesk window ID restore
ydodesk window ID fullscreen
ydodesk window ID unfullscreen
ydodesk window ID move --workspace 2
ydodesk workspace 2
```

`restore` reverses minimization. `close` requests window closure and may prompt to save work. Confirm the user's intent first. Check for `verified:true` on window operations or the new workspace in `current` or `active`. On `outcome_unknown` inspect the current state before doing anything else. A request may have succeeded. Changes are never retried automatically.

The MCP tool is `desktop`. For batch mode pass the inner object on a line by itself. Writes require `serve --control` or `batch --control`.

```jsonl
{"command":{"cmd":"toplevels","titles":false}}
{"command":{"cmd":"window","id":"ID","action":"move","workspace":2}}
{"command":{"cmd":"workspaces"}}
{"command":{"cmd":"workspace","number":2}}
```

## How the provider is chosen

```plantuml
@startuml
start
if (Explicit YDODESK_WM?) then (yes)
  :Use the requested provider only;
elseif (Local X11 session?) then (yes)
  :X11 window manager;
elseif (SWAYSOCK set?) then (yes)
  :Sway IPC;
elseif (KWin owns its bus name?) then (yes)
  :KWin 6;
elseif (GNOME Shell owns its bus name?) then (yes)
  :GNOME Shell extension;
else (no)
  :Bind advertised Wayland protocols;
endif
:Check the target and operation;
if (Change requested?) then (yes)
  :Dispatch once and observe the result;
endif
stop
@enduml
```

The default is `YDODESK_WM=auto`. Values `x11`, `kwin`, `gnome`, `sway` and `wayland` select one provider. In a nested session verify the socket and bus environment before acting. A stale `SWAYSOCK` can still point to the parent session. A denied or failed operation never triggers a write through another provider.

| Provider | Window operations | Workspaces |
|---|---|---|
| [X11](BACKENDS.md) | Xfwm4, Openbox, Cinnamon and compatible window managers. Focus, fullscreen, move and close when advertised | Numbered desktops starting at 1 |
| KDE Plasma 6 | A [fixed KWin script](../../src/wm/kwin.js) uses the [scripting API](https://develop.kde.org/docs/plasma/kwin/api/). It runs transiently for each request and is unloaded. No permanent plugin is installed | Native D-Bus count and switching by existing number starting at 1 |
| GNOME Shell | The optional [extension](../../bridges/gnome/ydodesk@local/extension.js) uses [Meta.Window](https://mutter.gnome.org/meta/class.Window.html). Inspect `actions` for the individual window | Existing numbers starting at 1. Dynamic workspaces can disappear or be renumbered after a move |
| Sway | [IPC](https://github.com/swaywm/sway/blob/master/sway/sway-ipc.7.scd) includes tiled and floating windows. Focus, fullscreen, move and close use a numeric container ID | Positive Sway numbers. Gaps are valid. A missing number can create a workspace. Named workspaces without a positive number appear as `null` |
| Other compositors including labwc | [wlr-foreign-toplevel-management](https://wayland.app/protocols/wlr-foreign-toplevel-management-unstable-v1) supports focus with one seat, minimize, maximize and fullscreen from v2. The compositor may ignore a request. Without stable IDs, ydodesk rejects duplicate app/title fingerprints and omits close and move | [ext-workspace-v1](https://wayland.app/protocols/ext-workspace-v1) exposes independent activation flags. Numbers are 1-based positions sorted by coordinates and name. Check `can_activate` and `active`. Multiple active workspaces give `current:null`. Ambiguous targets are rejected |
| List-only Wayland | [ext-foreign-toplevel-list-v1](https://wayland.app/protocols/ext-foreign-toplevel-list-v1) provides identifiers and application metadata, with empty `actions` | Independent of window support |

`actions` reports requests the provider can attempt. Confirming the result requires a separate observation. For window actions the client checks the ID and action, sends one request, then checks the result locally. Some operations can take longer than the observation period. Wayland fingerprints can become stale when titles change. Identical replacement windows cannot always be distinguished.

## GNOME setup

Install this [Shell extension](https://gjs.guide/extensions/development/creating.html) only in a trusted local session. Enabling it exposes fixed window and workspace operations to clients allowed to contact the Shell over the session bus. The CLI's `--control` setting applies to its own MCP and batch clients. It does not restrict unrelated D-Bus clients. The extension refuses actions in lock and greeter modes. It has no arbitrary code or command endpoint.

For a new installation, run from the project root. If the destination already exists, review it before upgrading.

```sh
mkdir -p ~/.local/share/gnome-shell/extensions
cp -R bridges/gnome/ydodesk@local ~/.local/share/gnome-shell/extensions/
```

Log out and back in on Wayland, then run

```sh
gnome-extensions enable ydodesk@local
ydodesk workspaces
ydodesk toplevels
```

Disable access with `gnome-extensions disable ydodesk@local`. The manifest lists versions 45–50. The isolated test used Shell 48.7. Other versions remain unverified.

## Standalone Sway and swaylock

Run Sway directly on wlroots. It needs no KWin or GNOME Shell. The [isolated lab](PORTAL_TESTS.md) uses the virtual headless backend. For a regular desktop, keep the normal Sway output configuration. Use `YDODESK_CAPTURE=wayland` for output or region capture. For [native input](AUTOMATION.md), set `YDODESK_INPUT=wayland` for the intended process. This path requires no RemoteDesktop provider.

**Use this optional mode only when you own the complete lock lifecycle.** Start in a fresh, unlocked session. Route every lock request, including idle and pre-suspend hooks, through `ydodesk swaylock`. Independent lockers are invisible to the supervisor. Keep your existing lock setup if you cannot ensure this. The service does not handle suspend, wake or idle timers. Never start or restart it to clear a lock error.

Set the environment before launching Sway. The second block belongs in the Sway config. Adapt the binding to your setup. Both commands are local CLI operations outside MCP and batch.

```sh
export YDODESK_LOCKER=swaylock
exec sway
```

```text
exec ydodesk swaylock-service
bindsym $mod+Shift+l exec ydodesk swaylock
```

Use a trusted swaylock with [ready-fd](https://github.com/swaywm/swaylock/blob/v1.8.2/main.c). The service runs it in the foreground with an empty config to avoid daemonization. It blocks access before spawning, confirms readiness and only restores access after a confirmed locker exits successfully. A failed launch or crash leaves control blocked. A missing service produces unknown state. `lock_unconfirmed` does **not** establish that the screen is protected. Check the physical session immediately. The service is scoped to the current Wayland socket and has no unlock command.

## Troubleshooting

- `gnome_extension_required` means the bridge is absent. `script_unavailable` means KWin could not load its temporary script. Check local policy and the installed compositor version.
- `backend_unavailable`, `windows_unavailable` and `workspaces_unavailable` indicate missing services, sockets or protocols. Check the session and selected provider. `invalid_backend` indicates an invalid override.
- `stale_id`, `ambiguous_window`, `ambiguous_workspace` and `unsupported_action` require a new observation or a different supported operation. Never substitute a similar title.
- All changes need an unlocked session confirmed through the configured swaylock service, a supported ScreenSaver service or, when no saver reports state, the GNOME extension in user mode. See the [real portal lab](PORTAL_TESTS.md). Minimal wlroots sessions may lack one. In that case `lock_state_unknown` blocks writes. The test fixture below is for disposable sessions only.

## Reproduce the isolated tests

KDE uses a private D-Bus, virtual KWin and a temporary home. The test moves, minimizes, restores, focuses, maximizes, toggles fullscreen, switches workspaces, verifies the calculator result through AT-SPI and closes the test window.

```sh
cargo test --locked --release --test kcalc -- --ignored --nocapture
```

For the other providers, build the [static binary](PORTABILITY.md) first. Use a disposable Debian 13 container with no host display or session bus mounted. The following commands create a dedicated container and install packages only there.

```sh
podman run -d --name ydodesk-lab docker.io/library/debian:trixie-slim sleep 3600
podman exec ydodesk-lab apt-get update
podman exec -e DEBIAN_FRONTEND=noninteractive ydodesk-lab apt-get install -y --no-install-recommends gnome-shell gnome-session-bin dbus-daemon dbus-x11 libgl1-mesa-dri sway labwc libglib2.0-bin foot fonts-dejavu-core python3-gi python3-dbus python3-dbusmock
podman exec ydodesk-lab useradd --create-home tester
podman cp bridges/gnome ydodesk-lab:/usr/share/gnome-shell/extensions
podman cp tests/sessions/. ydodesk-lab:/opt/
podman cp target/x86_64-unknown-linux-musl/release/ydodesk ydodesk-lab:/ydodesk
podman exec -u tester ydodesk-lab python3 /opt/check.py gnome /ydodesk
podman exec -u tester ydodesk-lab python3 /opt/check.py sway /ydodesk
podman exec -u tester ydodesk-lab python3 /opt/check.py labwc /ydodesk
podman rm -f ydodesk-lab
```

The [runner](../../tests/sessions/check.py) starts each real compositor and a test window on its own virtual output. It supplies a test ScreenSaver on the private bus and a simulated logind for GNOME. This checks window behavior without a login manager or actual lock screen. GNOME 48.7 and Sway 1.10.1 passed focus, fullscreen, moves, switches and close. GNOME and labwc 0.8.3 also passed minimize, restore and maximize. labwc switched workspaces 1 → 2 → 1 through ext-workspace. The real KWin 6.8.4 test ran on Fedora 44.
