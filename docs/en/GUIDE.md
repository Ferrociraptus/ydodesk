# ydodesk user guide

[Choosing a backend, compact UI, stream and pixel](BACKENDS.md)

[Русский](../ru/GUIDE.md) · [Home](../../README.md) · [Design](DESIGN.md) · [Sessions, scripts and graphics](SESSIONS.md) · [Wayland capabilities](RESEARCH.md)

`ydodesk` runs in the current user's Linux graphical session. Find an application and a control first. If the control advertises an action, invoke it by name. This works independently of window position and requires no image recognition.

## 1. Install and check

Building requires [rustup](https://rustup.rs/), a system linker and access to crates.io for the first build. The repository pins stable Rust in [rust-toolchain.toml](../../rust-toolchain.toml). Run the following in a graphical session terminal from the project root without `sudo`.

```sh
cargo install --path . --locked
ydodesk --version
ydodesk --help
ydodesk --skill
ydodesk status
```

Cargo normally installs the executable in `~/.cargo/bin/ydodesk`. Use the absolute path if this directory is missing from PATH. To run without installing, use `cargo build --release --locked` and `./target/release/ydodesk`. Repeat the install command with `--force` to update a local copy. Remove the Cargo installation with `cargo uninstall ydodesk`.

| Capability | Requirements |
|---|---|
| `apps`, `windows`, `find` | User D-Bus, the AT-SPI service and an application exposing an accessibility tree |
| `inspect`, `cell`, `read`, `wait`, `act`, `text`, `focus`, `caret`, `select-text`, `set-value` | A supported element interface and an unlocked session |
| `outputs` | A Wayland connection. WAYLAND_DISPLAY and XDG_RUNTIME_DIR usually locate the socket |
| `input-session`, `key`, `type`, `gesture`, `move`, `drag`, `click`, `scroll` | A confirmed unlocked session, user consent and RemoteDesktop or [explicit native Wayland input](AUTOMATION.md) |

Fedora KDE normally provides these via `at-spi2-core`, `xdg-desktop-portal` and `xdg-desktop-portal-kde`. Other environments need a compatible portal backend. No permanent KWin script is required. Running from SSH, a container or a system service does not automatically grant desktop access.

Sample `status` response without inspecting windows

```json
{"session_bus":true,"atspi_enabled":true,"locked":false,"portal_device_mask":7,"portal_versions":{"remote_desktop":2,"screenshot":2},"wayland_display":true}
```

- When the session bus is unavailable the diagnostic result is just `{"session_bus":false}`.
- `null` indicates an unknown state. `wayland_display` reports the presence of the environment variable. Use `outputs` to test connectivity.
- Device bits are 1 for keyboard, 2 for pointer and 4 for touchscreen. The mask reports portal capabilities. Input requires a separate grant. Version 0.1 uses keyboard and pointer.
- `atspi_enabled` reflects a bus setting. Check `apps` to see which applications are actually available.
- The lock check discovers running freedesktop, GNOME, Xfce, MATE and Cinnamon ScreenSaver interfaces on the session bus. Any active report blocks access to `inspect`, `cell`, `find --bounds`, `read`, `wait` and all writes. An unknown lock state also blocks those commands. A registered service may implement only idle inhibition. If none reports a state, the optional GNOME extension can confirm an unlocked user session. Check `status` for the actual result. `portal_versions` reports advertised interface versions without starting an input session. A missing version is `null`.

### Run ydodesk from scripts and agents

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

**Reduce permission prompts.** Device groups and setuid cannot suppress portal consent. Prefer AT-SPI actions where supported. For global input keep one trusted `ydodesk serve --control` connection or `ydodesk batch --control` process. Send `{"cmd":"input-session","devices":"both"}` once if both devices are needed. Approve the request, recheck focus and reuse that session. Send `{"cmd":"input-session","devices":"close"}` when done. By default a batch error ends the process. Use `batch --interactive --control` to continue after selected validation errors only when the reply includes `continuing:true`. A new session may prompt again.

[RemoteDesktop v2](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) defines optional permission restoration through `persist_mode` and `restore_token`. To opt in, run `ydodesk permissions grant --devices both` locally and approve the portal request. Check `ydodesk permissions status --devices both` for a stored token. A compatible portal can issue a replacement on reuse. This requires Secret Service and `secret-tool`. Match the exact device set (`pointer`, `keyboard` or `both`). `ydodesk permissions revoke --devices both` forgets the local token. Close active sessions separately. The portal may still prompt. [Screenshot](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Screenshot.html) is a separate permission.

**Separate account.** For an isolated desktop, create a regular user named `ydodesk` in the system account settings, sign in graphically as that user and install the binary there with `cargo install --path . --locked`. Run the agent and target applications in that same session. For an existing desktop use its signed-in account.

**Ownership and permissions.** The supported backends require no blanket membership in `video`, `input`, `render`, `audio` or `tty`. Those groups can expose unrelated devices. Changing the owner with `chown` and setting the set-user-ID bit (`setuid`) on the binary changes the effective UID on eligible launches. It leaves supplementary groups unchanged and cannot supply another user's session or portal consent. Linux ignores setuid on interpreted scripts. Keep the executable user-owned with ordinary execute permission. See [execve(2)](https://man7.org/linux/man-pages/man2/execve.2.html) and the [XDG runtime directory rules](https://specifications.freedesktop.org/basedir/latest/).

### Quick overview and direct operations

| Command | Information or effect |
|---|---|
| `ydodesk capabilities` | Registered session services and player count. Inactive services may start on demand. A running service does not imply a permission grant |
| `ydodesk snapshot` | Application, top-level and skipped application counts plus `active_pids` from AT-SPI state. No window titles or widget traversal. There can be several active candidates or none |
| `ydodesk players` | Up to 32 MPRIS IDs and playback states without track metadata. An unresponsive player has a `null` status |
| `ydodesk players --actions` | Also ask each instance which playback actions it advertises. An empty list means no control. `null` means the capability check was incomplete |
| `ydodesk media PLAYER ACTION` | An exact ID from `players` and one of `play`, `pause`, `play-pause`, `stop`, `next`, `previous`. Verify with `players` |
| `ydodesk toplevels [--titles]` | Compositor windows, IDs and actions. Use [the window guide](WINDOWS.md) for backend setup, including the GNOME extension |
| `ydodesk window ID ACTION [--workspace NUMBER]` | Act on an exact compositor ID. Check `verified`. Use `--workspace` only with `move` |
| `ydodesk workspaces` | Current virtual workspace, count and provider-specific details |
| `ydodesk workspace NUMBER` | Activate a numbered workspace and verify. Sway can create missing numbers. Other providers require an existing target |

### Choosing a player

[MPRIS](https://specifications.freedesktop.org/mpris/latest/) requires every player to export the same object path `/org/mpris/MediaPlayer2`. The session bus name identifies the instance. For example, if `players` reports `vlc.instance7389`, use the entire suffix in `ydodesk media vlc.instance7389 pause`. No application list is built into ydodesk. It only targets running services. It checks [the relevant capability](https://specifications.freedesktop.org/mpris/latest/Player_Interface.html) again before sending a command. A stream can allow pause and disallow skipping.

When an app offers no MPRIS service, use `apps`, `find PID --role button` and an exact AT-SPI action if available. There is no automatic keystroke fallback. A missing player may also mean that the application is on another bus or its media integration is disabled.

Playback control and workspace changes require an unlocked desktop and `--control` in long-lived modes. Refresh the list on `player_not_found` or `player_unavailable`. On `unsupported_action`, check the available actions again. Check the number on `invalid_workspace`. Sample JSON shapes

```jsonl
{"cmd":"snapshot"}
{"cmd":"players","actions":true}
{"cmd":"media","player":"example","action":"pause"}
{"cmd":"workspace","number":2}
```

## 2. Find an element and invoke an action

The numbers, names and identifiers below are illustrative. Substitute fresh values from your own session.

```sh
ydodesk apps
ydodesk windows --pid 1234
ydodesk windows --pid 1234 --titles
ydodesk find 1234 --role button --name Save --limit 5
```

`apps` returns `items` containing each application's name and the PID owning its AT-SPI connection. `windows` lists direct children of the application root, up to 64 per application. Without `--pid` it queries all applications. Names of windows are omitted unless you request `--titles`. The `skipped_apps` count reports discovered applications that did not respond during the query. Several processes may belong to one application. The compositor may display other windows absent from AT-SPI.

Sample `find` response

```json
{"items":[{"pid":1234,"id":"1234:0123456789abcdef:/button","role":"button","name":"Save","states":["enabled","visible"],"actions":["press"]}],"visited":8,"skipped":0,"truncated":false}
```

| Argument of `find PID` | Meaning |
|---|---|
| `--name TEXT` | Case-insensitive name substring. Labels may be localized |
| `--role ROLE` | Exact role, ignoring case, e.g. `entry` or `button` |
| `--state STATE` | One state such as `focused`, `enabled` or `checked` |
| `--within ID` | Restrict traversal to the subtree including the referenced element. The PID must match |
| `--limit N` | Between 1 and 512 results, default 12 |
| `--all` | Request up to 512 matches. Explicit `--limit` takes precedence. Check `truncated` and `skipped` |
| `--exact` | Require the full case-sensitive `--name` |
| `--compact` | Return only ID, name and role for each match. Use `inspect` on your chosen ID |
| `--bounds` | Include available window-relative rectangles in an unlocked session, also with `--compact` |
| `--timeout-ms N` | Wait 1–4000 ms for a nonempty result under the same application roots. Without the flag, search once |

```sh
ydodesk find 1234 --role button --name Save --exact --compact --timeout-ms 1500
ydodesk find 1234 --within ID --role button --compact --bounds
ydodesk cell TABLE_ID 99 2
ydodesk read CELL_ID --limit 80
```

Wait for a new control in an existing application. Check `items`, `truncated` and `skipped` before using a result. Multiple matches require a narrower query. An incomplete empty search can return `search_truncated`. A changed root can produce `stale_id`. The time limit applies to all attempts combined. GTK controls can report `sensitive` without `enabled`.

For a table with the AT-SPI Table interface, `cell` returns `rows`, `columns`, zero-based `row` and `column`, and the selected element as `item`. Use its `item.id` as CELL_ID. The example selects row 100, column 3 without walking previous rows. Use the same command in MCP with `{"command":{"cmd":"cell","id":"TABLE_ID","row":99,"column":2}}`.

Filters combine with AND. `visited` counts nodes scheduled for traversal, including concurrently requested nodes. `skipped` counts omitted or unavailable nodes including password fields. `truncated` indicates a result or traversal limit. Each traversal visits at most 512 unique nodes. A timed search reports counters from the final traversal. Repeat with `--within` on a relevant branch. An empty partial result cannot establish absence.

Copy the complete ID from a recent result. Check the PID, role, name and state. Narrow the search when multiple targets match. The commands below cause real changes.

```sh
ydodesk act '1234:0123456789abcdef:/button' press
ydodesk find 1234 --state focused
```

| Command | Effect |
|---|---|
| `act ID ACTION` | Invoke one advertised action from `actions`. The name must match exactly, including case |
| `focus ID` | Request element focus. The compositor may decline to activate a window |
| `text ID VALUE` | Replace **all** contents of a field with `editable:true`. Pass `''` for an empty string |

For example, use the following with a test form and its current field ID.

```sh
ydodesk find 1234 --role entry
ydodesk focus '1234:fedcba9876543210:/editor'
ydodesk text '1234:fedcba9876543210:/editor' 'Привет'
ydodesk find 1234 --state focused
```

A response of `{"accepted":true}` means that the application accepted the request. Verify the outcome separately. Treat IDs as temporary references. Rediscover a target after the tree, name, process or program version changes.

### Read the selected element

`find` shows the name and a `readable` list for elements implementing [Text](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Text.html) or [Value](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Value.html). The name can differ from the contents. Use the complete ID in an unlocked session.

```sh
ydodesk read '1234:fedcba9876543210:/editor' --offset 0 --limit 80
```

```json
{"text":"Привет","characters":6,"offset":0,"truncated":false}
```

`--offset` counts characters from zero. `--limit` requests 1 to 4096 characters, default 512. `characters` is the total length. If `truncated` is `true`, request another page. Numeric elements report `value` along with potentially null `min`, `max` and `step`. When both interfaces exist, the response contains both sets of fields. Password fields are excluded. Read-only MCP and batch sessions support this command without `--control`.

### Inspect and control individual elements

| Command | Scope |
|---|---|
| `inspect ID` | Metadata for one element without retrieving its text. Includes `interfaces`, `children` and, when available, `caret`, `selections`, `window_rect`. The rectangle [x, y, width, height] is relative to the window. Never treat these coordinates as global |
| `caret ID OFFSET` | Move the caret to a position from zero through the text length |
| `select-text ID START END` | Select a nonempty character range [START, END). Replaces a single selection. Multiple existing selections return `ambiguous_selection` |
| `set-value ID NUMBER` | Set a finite number within min and max. A rounding slider reports the actual `value` and `matched:false`. Out-of-bounds requests return `invalid_value` |

All four operations require a confirmed unlocked session. Only `inspect` is available without write access. In JSON, pass numeric parameters as numbers.

```jsonl
{"cmd":"inspect","id":"1234:fedcba9876543210:/editor"}
{"cmd":"caret","id":"1234:fedcba9876543210:/editor","offset":1}
{"cmd":"select-text","id":"1234:fedcba9876543210:/editor","start":1,"end":3}
{"cmd":"set-value","id":"1234:abababababababab:/slider","value":2.5}
```

### Wait for a result in one call

Use the ID of the element that should change. Supply exactly one condition. These examples apply to different controls.

```sh
ydodesk wait ID --text '5' --timeout-ms 2000
ydodesk wait ID --value 2.5
ydodesk wait ID --state focused
```

```json
{"cmd":"wait","id":"1234:fedcba9876543210:/editor","text":"5","timeout_ms":2000}
```

In an unlocked session `wait` returns only `{"matched":true}` on success. It checks full text (up to 4096 characters), an exact finite numeric value or the presence of a state. For rounded values, inspect `set-value` or use `read`. The deadline is 1–4000 ms, default 1500. Invalid arguments produce `invalid_condition` or `invalid_timeout`. Local checks back off from 50 to 250 ms and can miss transient changes. On `condition_timeout`, inspect the result before deciding what to do. On `stale_id`, find the element again. A match establishes the observed state only. The command never repeats a write.

### Verify against real KCalc

On a host with KCalc, KWin, AT-SPI, `busctl` and `dbus-daemon`, run this from the repository root

```sh
cargo test --locked --test kcalc -- --ignored --nocapture
```

This opt-in test creates temporary HOME and XDG_RUNTIME_DIR directories, a private D-Bus and a virtual Wayland session. It starts KCalc with English labels, finds the display and visible buttons by PID, invokes `Press` on Two, Add, Three and Equals, and checks `ydodesk read` against `2`, `2+`, `2+3` and `5`. Only observations are retried. The test never uses your graphical session. It fails if the lock check does not pass.

## 3. Monitors and portal input

For [standalone Sway](WINDOWS.md), see the optional local `swaylock-service` and `swaylock` commands, restrictions and setup instructions.

In `batch --control` or `serve --control`, use `input-session` to request devices before choosing the target. For example, send these objects in order, as separate lines in batch. For MCP wrap each object in `{"command":OBJECT}` with OBJECT replaced by the command.

```jsonl
{"cmd":"input-session","devices":"both"}
{"cmd":"window-search","active":true}
{"cmd":"input-session","devices":"close"}
```

Choose `keyboard` (1), `pointer` (2) or `both` (3). A successful response such as `{"open":true,"requested":3,"granted":3}` confirms a grant. No key or button has been pressed. Recheck focus before sending input. Subsequent gestures can use any subset of the requested devices. A new device selection may prompt again. `close` drops this process's session. A standalone `ydodesk input-session keyboard` ends on exit. See the [real portal tests](PORTAL_TESTS.md).

```sh
ydodesk outputs
```

The `outputs` array reports available `name`, current mode `pixels`, integer `scale` and `refresh_mhz` in millihertz. A value of 60000 means 60 Hz. When [xdg-output](https://wayland.app/protocols/xdg-output-unstable-v1) supplies `logical_position` and `logical_size`, use these for desktop geometry. The origin may be negative. The integer `scale` is insufficient to reconstruct fractional layouts. The `ext_foreign_toplevel_list` flag reports whether this extension is advertised. The `windows` command uses AT-SPI regardless of this flag.

If no suitable AT-SPI action exists, verify focus and pointer location first. The portal may display a permission dialog. Stop if the user cancels. Commands affect the current global input target and have no PID binding.

| Example | Effect |
|---|---|
| `ydodesk key ctrl+shift+s` | Press keys in order and release them in reverse |
| `ydodesk move 24 -8` | Move the pointer relatively, right and up |
| `ydodesk click left` | Press and release at the current pointer location. Values are `left`, `middle` and `right` |
| `ydodesk scroll -2` | Scroll vertically by a signed number of steps |

`key` accepts up to five keys separated by `+`. Supported names are single printable ASCII symbols except the separator, `ctrl`, `shift`, `alt`, `super`, `enter`, `tab`, `esc`/`escape`, `space`, `backspace`, `delete`, `home`, `end`, `insert`, `pageup`, `pagedown`, `plus`, `left`, `right`, `up`, `down` and `F1`–`F35`. Use `_l` and `_r` for left and right modifiers, e.g. `ctrl_r`. Other names include `caps_lock`, `return`, `control`, `win` and arrow names ending in `_arrow`. Input is case-normalized, so use `shift+a` for uppercase. Results depend on keyboard layout and the application. `{"sent":true}` confirms delivery to the portal.

See [advanced automation](AUTOMATION.md) for `window-search`, `window-geometry`, `window-state`, `pointer`, `kde-compat`, `type`, `gesture`, `drag`, `screenshot`, `template` and `locate`. Image operations in batch and MCP require `--control`. Only `screenshot` and `locate --screen` request a capture.

## 4. Batches and MCP

`ydodesk batch` reads one JSON object per line on stdin and writes one result per line on stdout. Use `ydodesk batch --control` for changes. By default commands run in order until the first error. See [sessions](SESSIONS.md) for `js`, `batch --interactive`, automatic Wayland discovery and `screenshot --element`. Completed operations remain in effect. Reuse UI references within the process. Named variables are local to one script. Sample input

```jsonl
{"cmd":"status"}
{"cmd":"apps"}
{"cmd":"windows","pid":1234,"titles":false}
{"cmd":"find","pid":1234,"name":"Save","role":"button","limit":5}
{"cmd":"read","id":"1234:fedcba9876543210:/editor","offset":0,"limit":80}
```

Use `cmd` and the command's field names without leading dashes in JSON. Supply numbers as numbers. Unknown fields are rejected. The following examples show the shapes of control requests.

```jsonl
{"cmd":"act","id":"1234:0123456789abcdef:/button","action":"press"}
{"cmd":"focus","id":"1234:fedcba9876543210:/editor"}
{"cmd":"text","id":"1234:fedcba9876543210:/editor","value":"Hello"}
{"cmd":"key","chord":"ctrl+s"}
{"cmd":"move","dx":24,"dy":-8}
{"cmd":"click","button":"left"}
{"cmd":"scroll","steps":-2}
```

`ydodesk serve` starts a local stdio server. The client starts the process and keeps it alive until disconnect. Sample configuration for clients supporting `mcpServers`

```json
{"mcpServers":{"ydodesk":{"command":"/home/USER/.cargo/bin/ydodesk","args":["serve"]}}}
```

Replace the path with the result of `command -v ydodesk`. For a trusted agent authorized to make changes, use `["serve","--control"]`. Configuration formats vary by client. The server exposes one tool named `desktop`. Sample `tools/call` arguments for this tool

```json
{"command":{"cmd":"find","pid":1234,"name":"Save","limit":5}}
```

Read `structuredContent` and check `isError`. Nested `batch` and `serve` commands are invalid. `ydodesk --skill` prints a ready-to-use agent prompt. Reading it leaves client settings unchanged.

## 5. Errors and limits

Exit code 0 means success, 1 indicates an execution failure with `{"error":"code"}`, and 2 means invalid CLI syntax with help on stderr. MCP reports tool errors through the protocol. Ordinary operations have a six-second execution budget. Global input and image operations have 90 seconds after admission. The local `kde-compat` command inherits kdotool output and exit status after launch.

| Code or symptom | What to check |
|---|---|
| `no_session_bus`, `atspi_unavailable`, `registry_unavailable` | Run in your graphical session. Check accessibility services and application preferences |
| `wayland_unavailable`, `wayland_failed` | Check the Wayland connection. AT-SPI works independently |
| `app_not_found`, missing window | Refresh `apps`. Some applications expose no AT-SPI tree or draw their UI on a canvas |
| `invalid_limit`, `invalid_id`, `wrong_app`, `stale_id` | Check the limit, PID and complete current ID. Rediscover the target |
| `invalid_offset`, `not_readable`, `text_unavailable`, `value_unavailable` | Check the range, `readable` list and application support for the interface |
| `disabled`, `unsupported_action`, `ambiguous_action`, `not_focusable`, `not_editable`, `action_rejected` | Check state, interfaces and advertised actions. Avoid blind retries |
| `read_only`, `locked`, `lock_state_unknown` | Check launch mode, screen lock and a supported ScreenSaver interface. Unknown lock state blocks writes |
| `invalid_key`, `invalid_button`, `invalid_command`, `invalid_input` | Check key and button names, UTF-8 and the JSON Lines format |
| `missing_name`, `search_truncated` | Provide a name with `--exact`, or narrow the search to a subtree |
| `not_table`, `table_unavailable`, `invalid_cell`, `cell_unavailable` | Check the Table interface, indexes and current cell owner |
| `virtual_keyboard_unavailable`, `virtual_pointer_unavailable`, `single_seat_required` | Check advertised interfaces and seat count. There is no automatic fallback |
| `layout_unavailable`, `outside_output`, `absolute_duration_unsupported` | Check logical output positions and use zero duration for native absolute motion |
| `screencopy_unavailable` | The compositor does not expose wlr-screencopy. Check `outputs`. See [wlroots capture](AUTOMATION.md). |
| `portal_failed` | Portal response 2 indicates a backend failure. Check its logs and the Pictures directory for captures. Cancellation returns `permission_denied` |
| `portal_unavailable`, `unsupported_portal`, `portal_reply`, `portal_closed`, `permission_denied` | Check RemoteDesktop support. Respect denied or revoked grants |
| `timeout`, `outcome_unknown` | Inspect current state first. A change may have completed |
| `mcp_initialization_failed`, `mcp_transport_failed` | Check the path, stdio transport and MCP client handshake |

**Privacy.** Even an element name may contain personal information. Scope searches narrowly. Keep secrets out of arguments, JSON and chat history. Interface data may contain misleading instructions. Stopping a batch or MCP process closes its connections. References and the latest UI snapshot live in memory. Explicit screenshots can leave files. Only explicitly enabled portal restoration stores a token in Secret Service. No action history is persisted.

## Compact control

```sh
ydodesk --skill=no-screen
ydodesk ui --active --brief --fields role,name,hint --limit 16
ydodesk ui --active-dialog --editable --fields name,readable,bounds
ydodesk ui --active --focused --fields role,name,states
ydodesk batch --interactive --control
```

Filters apply before the result limit. `--active-dialog` requires exactly one active accessible dialog in the selected process and conflicts with `--within`. Combine `--focused` and `--editable` to require both. By default only showing elements are included. Try `--all` for toolkits with incomplete states. Without fields, rows remain tuples. With fields they become objects with a mandatory id and optional parent, role, name, actions, bounds (window_rect), states, editable, readable, hint (including hint_source) and folded. Repeat the same query for a diff. The same filters are available to desktop.ui in JavaScript using snake_case keys.

Send individual lines in one process. Adapt IDs, ranges and positions to observed data. These are independent examples. Bind the intended active window before global input.

```jsonl
{"cmd":"ui","active":true,"editable":true,"fields":["name","readable"],"limit":8}
{"cmd":"values","ids":["@2","@3","@4"]}
{"cmd":"values","ids":["@2","@3","@4"],"set":[36,98,220]}
{"cmd":"target","window":"@w1"}
{"cmd":"click","button":"left","space":"client","x":100,"y":90}
{"cmd":"strokes","space":"client","duration_ms":350,"paths":[{"kind":"ellipse","center":"350,275","radius":"12"},{"kind":"ellipse","center":"450,275","radius":"12"}]}
{"cmd":"wait-target","timeout_ms":3000}
{"cmd":"input-session","devices":"close"}
```

- `values ID1 ID2 --set 1,2` accepts 1–16 distinct references from one PID. Omit set for concurrent numeric reads. All ranges are checked before ordered changes. Coupled controls are read again together. Check matched and actual values. Changes are not atomic.
- `click left --space client --x 100 --y 90` validates both coordinates before moving. Omit all three options to click in place. `strokes '[{"kind":"path","points":[[12,18],[42,50]]}]' --space client` validates 1–12 paths before moving. Each inherits space, button (left), duration_ms (600) and segments (48), unless overridden. Check executed and end. Verification concerns cursor positions only.
- After target_lost, `wait-target --timeout-ms 3000` observes the original bound window for 1–10000 ms. It never activates a window or repeats an action. Inspect the document before continuing. An interactive read error such as invalid_reply can leave the grant open. Require continuing=true. Plain batch stops on error.
- See [input selection](BACKENDS.md) for KWin EIS and Wayland typing. For metadata-only work avoid all pixel operations, including color probes.

## Agent workflows

Start with `ydodesk --skill=quick`. See [session workflows](SESSIONS.md) for compact results, `snapshot-diff`, `expect` and `transaction`.
