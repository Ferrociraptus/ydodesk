# Window queries, gestures and optional image matching

[Русский](../ru/AUTOMATION.md) · [Guide](GUIDE.md) · [Window providers](WINDOWS.md)

Start with `snapshot`, `find`, `inspect`, `read` and `wait`. Use the compositor for window placement, the input portal for global gestures and visual search only for content you are authorized to inspect. Direct CLI commands run immediately. Batch and MCP require `--control` for changes and all image commands. For MCP wrap each JSON example in a `command` field.

## Find a window and inspect its frame

```sh
ydodesk window-search --active
ydodesk window-search --pid 1234 --workspace 2
ydodesk window-search '^editor' --field class,app_id --limit 4
ydodesk window-search --id ID --titles
ydodesk pointer
```

Replace 1234 and ID with observed values. Each search returns up to 32 rows by default, configurable from 1 to 256. Check `truncated`. Search combines all metadata filters and an optional [Rust regular expression](https://docs.rs/regex/latest/regex/) across `title`, `class`, `class_name`, `app_id` and `role`. Use `--field` to select fields, `--all` to require every selected field and `--case-sensitive` to preserve case. A title can be matched without returning it. Providers limit titles to 160 characters or fewer. Missing fields cannot match. A window on all workspaces matches any workspace number.

Use `window-search` when you need PID, class, ID, role, frame, output geometry or `properties`. The lighter `toplevels` omits detailed fields. `pointer` returns compositor coordinates, monitor and an optional window ID. GNOME estimates the hit from visible frame rectangles. For pixel modes and integer scale use `outputs`.

## Position and change one verified target

```sh
ydodesk window ID raise
ydodesk window-geometry ID --x 25% --y 20 --width 50%
ydodesk window-geometry ID --relative --x -40
ydodesk window-state ID --add above --remove below
ydodesk window-state ID --toggle fullscreen
```

Coordinates describe the outer frame in logical units. An omitted axis is preserved. Percentages use the current output dimensions and, for absolute positions, its origin. `--relative` offsets X and Y only. Specify dimensions as positive values. JSON geometry arguments are strings. Field and property lists are arrays.

```jsonl
{"cmd":"window-search","pattern":"editor","field":["class","app_id"],"active":true}
{"cmd":"window-geometry","id":"ID","width":"50%","y":"20"}
{"cmd":"window-state","id":"ID","add":["above"],"remove":["below"]}
```

| Provider | Supported detail |
|---|---|
| KWin 6 | Pointer, raise, geometry and advertised flags including `above`, `below`, `skip_taskbar`, `skip_pager`, `fullscreen`, `minimized`, `demands_attention`, `no_border`, `maximized`, `maximized_vert`, `maximized_horz`, `all_workspaces` and `shaded` only if exposed |
| GNOME Shell with the [extension](WINDOWS.md) | Pointer, frame, raise where available, `above`, `minimized`, `fullscreen`, `maximized`, `all_workspaces` |
| Sway IPC | Geometry with output percentages and [decoration correction](https://github.com/swaywm/sway/blob/1.10.1/sway/ipc-json.c), `fullscreen`. Prefer floating windows for exact placement |
| Generic Wayland | Search the fields exposed by the compositor. Use the advertised `window` actions. No general pointer or placement interface |

Use only reported properties. Avoid conflicting flags. Changes are checked by reading the same ID again. Tiling, size increments and application constraints may change the result. If you see `outcome_unknown`, inspect the frame and properties before another action. A group of property changes can partially succeed.

### kdotool compatibility

[Upstream kdotool](https://github.com/jinliu/kdotool) uses KWin scripts. Search and getters map to `window-search` and `pointer`. Activation, raise, minimize, close and moving to another desktop use `window ID ACTION`. Use `workspaces` for current number and count, `workspace N` to switch, and `all_workspaces` to pin a window. For exact upstream syntax, window stacks, saved selections, shortcuts and trusted scripts use the optional local adapter in Plasma 6.

```sh
cargo install kdotool --version 0.3.0 --locked
ydodesk kde-compat -- getactivewindow getwindowpid
```

The CLI checks the lock and executes the installed binary from PATH. Its output and exit status follow kdotool. It can execute native scripts. Never pass untrusted arguments. Batch and MCP exclude this command. Ordinary ydodesk operations need no kdotool installation.

## Keyboard and pointer

```sh
ydodesk type 'Hello'
ydodesk key ctrl+shift+s
ydodesk click left --count 2
ydodesk scroll -2 --horizontal
ydodesk move 40 -10 --duration-ms 250
ydodesk move 600 400 --absolute
ydodesk drag 80 15 --button left --duration-ms 350
ydodesk gesture '[{"down":"shift"},{"key":"right"},{"up":"shift"}]'
```

```jsonl
{"cmd":"gesture","sequence":[{"down":"ctrl"},{"button-down":"left"},{"move":[32,4]},{"wait":80},{"button-up":"left"},{"up":"ctrl"}]}
{"cmd":"drag","dx":-40,"dy":15,"duration_ms":200}
{"cmd":"scroll","steps":2,"horizontal":true}
```

- [RemoteDesktop](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) grants keyboard and pointer independently. Request `input-session both` in a controlled batch or MCP process before targeting a window when you will use both devices. Recheck focus after consent. End access with `input-session close` in that process. `type` sends 1–256 characters as keysyms. Layout and Unicode support vary. Prefer `text ID VALUE` for an editable field and keep secrets out of arguments.
- A gesture has up to 128 steps. Pair every `down` with `up` and every `button-down` with `button-up` within the same request. Use `key` for a complete chord, `move` for relative offsets and `wait` for milliseconds. Total waits are limited to 5000 ms. Invalid sequences fail before input. On a dispatch failure the client attempts reverse release.
- Click 1–4 times with `left`, `middle` or `right`. Positive scroll goes down or right, negative goes up or left. Move and drag duration is 0–5000 ms. Travel uses smooth acceleration and deceleration. With `--absolute`, X and Y are a destination. In portal mode the client measures the cursor, sends relative motion and checks the final position. This needs KWin or the GNOME bridge. Acceleration or constraints can prevent an exact result. `sent` alone confirms portal delivery. Verify application effects separately.

### Direct Wayland input on wlroots

The default is `YDODESK_INPUT=portal`. Only choose `wayland` for a trusted client in your own unlocked session. Direct input has no portal prompt. The environment is selected at launch, outside the MCP schema. There is no automatic switch on denial or failure. Each example below is a separate invocation. Verify focus before sending global events.

```sh
ydodesk outputs
ydodesk status
YDODESK_INPUT=wayland ydodesk move 103 207 --absolute
YDODESK_INPUT=wayland ydodesk drag 703 411 --absolute
YDODESK_INPUT=wayland ydodesk batch --control
YDODESK_INPUT=wayland ydodesk serve --control
```

Check `outputs.wayland_input`. Zero means the compositor does not advertise that interface. A single seat is required. Keyboard input uses [virtual-keyboard-v1](https://wayland.app/protocols/virtual-keyboard-unstable-v1) with an XKB map built from numeric keysyms. Mouse input uses [wlr-virtual-pointer-v1](https://wayland.app/protocols/wlr-virtual-pointer-unstable-v1) for relative and absolute moves, clicks, drags and scrolling. In batch or MCP, `input-session both` opens both devices. For this backend `granted` identifies bound devices. It conveys no portal permission.

Absolute coordinates identify the center of a logical pixel. The client queries [xdg-output](https://wayland.app/protocols/xdg-output-unstable-v1) for positions and sizes and rejects gaps and off-screen points. Use zero duration for absolute moves and drags. Timed relative motion is supported. `{"backend":"wayland","sent":true,"verified":false}` means the request was synchronized with the compositor. The protocol provides no global cursor readback. Confirm effects via AT-SPI. See the [Sway checks](PORTAL_TESTS.md).

## Optional image search

[RustAutoGUI](https://github.com/DavorMar/rustautogui) supplies useful patterns for reusable templates, regions, repeated searches, timed movement and dragging. Its [Linux implementation](https://docs.rs/crate/rustautogui/2.5.0/source/src/) depends on X11. ydodesk implements these operations with Wayland services and CPU matching. It does not expose OpenCL devices, FFT selection or the library's debug controls.

### Search a local image

```sh
ydodesk locate icon.png --source frame.png
ydodesk locate icon.png --source frame.png --region 20,40,640,480 --threshold 0.98 --limit 3
ydodesk locate icon.png --source frame.png --timeout-ms 1500
```

Use a PNG or JPEG file, or a `data:image/png;base64,...` or `data:image/jpeg;base64,...` string. Files and base64 payloads have a 32 MiB cap. Template sides are limited to 1024 pixels and source sides to 8192. `--region` takes X,Y,width,height within the source. A changing file can be polled after a miss for up to 5000 ms with `--timeout-ms`. Use complete frames. A missing or malformed file stops the search.

### Direct capture on wlroots

Check `status` and `outputs`. In an unlocked session with nonzero `wayland_capture.screencopy`, explicitly select [wlr-screencopy](https://wayland.app/protocols/wlr-screencopy-unstable-v1). Replace HEADLESS-1 with your exact output name. Multiple outputs require a name. The last command reads the sample JSON from stdin. MCP accepts the same fields in the `desktop` tool with `serve --control`.

```sh
ydodesk outputs
YDODESK_CAPTURE=wayland ydodesk screenshot
YDODESK_CAPTURE=wayland ydodesk screenshot --output HEADLESS-1 --region 121,213,509,351
YDODESK_CAPTURE=wayland ydodesk locate icon.png --screen --output HEADLESS-1
YDODESK_CAPTURE=wayland ydodesk batch --control
```

```jsonl
{"cmd":"screenshot","output":"HEADLESS-1","region":"121,213,509,351"}
```

`screenshot` requests one output without the cursor. With `--region X,Y,WIDTH,HEIGHT` the compositor sends only that rectangle. Coordinates are logical units from the output’s top left. This requires the logical size from xdg-output. Out-of-bounds requests return `invalid_region`. The response contains `backend`, `path` and the actual pixel `width` and `height`, which may differ under scaling. Remove the private PNG (0600) from `$XDG_RUNTIME_DIR` after use.

`locate --screen` reads the whole output into memory and returns `paths: []`. Its `--region` limits matching in image pixels. If permission covers only a region, take a regional `screenshot` and use the resulting file with `locate --source`.

Direct mode has no prompt and needs no portal, PipeWire, grim or slurp. It is independent of `YDODESK_INPUT`. The default is `YDODESK_CAPTURE=portal`. There is no automatic fallback. The client binds protocol versions 1–2 and accepts 32-bit wl_shm XRGB, ARGB, XBGR and ABGR. Limits are 8192 pixels per side, 192 MiB including row padding and eight seconds to acquire a frame.

### Monitors with different scales

Inspect the layout with `outputs` first. In the [Sway test](PORTAL_TESTS.md), HEADLESS-1 starts at (−1024, 64) at 125% and HEADLESS-2 at (0, −32) at 150%. Both moves below target local point (121, 213) on the respective monitor. Add `logical_position` for `move --absolute`. Keep the local coordinates for `screenshot --region`. Check the rectangle against `logical_size`.

```sh
ydodesk outputs
YDODESK_INPUT=wayland ydodesk move -903 277 --absolute
YDODESK_CAPTURE=wayland ydodesk screenshot --output HEADLESS-1 --region 121,213,109,71
YDODESK_INPUT=wayland ydodesk move 121 181 --absolute
YDODESK_CAPTURE=wayland ydodesk screenshot --output HEADLESS-2 --region 121,213,109,71
```

Both outputs report integer `scale=2` here. On wlroots 0.18.2 the same 109 × 71 logical rectangle yields PNGs of 136 × 88 and 163 × 106 pixels respectively. The compositor truncates each scaled coordinate and dimension independently. Use the actual dimensions in the response. Substitute your own names and positions.

### Request a portal capture

```sh
ydodesk screenshot
ydodesk locate icon.png --screen
ydodesk locate icon.png --screen --captures 2
```

The [Screenshot portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Screenshot.html) receives an interactive request in an unlocked session. The portal may retain files. The response includes `path` for a screenshot or `paths` for a successful screen search. Only local file URIs are accepted. A region limits matching after capture. It does not crop the stored image. One capture is the default. Set `--captures` to 1–3 to stop at the first match or the stated limit. Cancellation stops immediately. The 90-second budget includes prompts.

### Reuse templates and interpret matches

Send these lines to `ydodesk batch --control` or issue each command on the same controlled MCP connection.

```jsonl
{"cmd":"template","name":"icon","path":"icon.png"}
{"cmd":"locate","template":"@icon","source":"frame.png","region":"20,40,640,480"}
{"cmd":"locate","template":"@icon","screen":true,"captures":1}
```

Store up to eight named templates per process. Names use 1–64 ASCII letters, digits, underscores or hyphens. Reusing the name replaces its image. A separate CLI invocation starts empty.

Matching compares RGB channels at the original scale and ignores alpha. The score is one minus mean absolute channel error divided by 255. The default threshold 1 requires an exact match. Each scan compares rows in parallel with a three-second budget. `search_budget_exceeded` means the scan was incomplete. Narrow the region. Results contain template dimensions and up to 8 matches by default, adjustable from 1 to 32. Each has top-left `x` and `y`, a pixel `center` and a `score`. Best score comes first, then top to bottom and left to right. Overlaps count. Check `truncated`.

### Move only with a known mapping

```sh
ydodesk locate icon.png --source frame.png --move-to --origin-x -1600 --origin-y 0 --scale 2
```

Use this example only when the image represents an unrotated output with logical origin (−1600, 0) and two pixels per logical unit. Supply the actual origin and scale (0.1–16). ydodesk divides the match center by scale, rounds and adds the origin. Zero or multiple matches return `unique_match_required` even with `--limit 1`. No click follows. Never reuse a stale frame or infer a single scale for a mixed-DPI screen.

## Verify edits and saves

Use the focused editor in the intended document. Queries for editable or focused controls prioritize document content over menus. If the result is partial, narrow it with `--within`. Replacing text requires a showing or focused editable element. On `element_not_showing`, locate the editor again. A successful field readback only verifies that control.

```sh
ydodesk ui --active --editable --focused --fields name,role,states
ydodesk verify-file /tmp/example.txt --text example --allow-final-newline
ydodesk verify-file /tmp/copy.dat --same-as /tmp/source.dat
```

After saving once, choose exactly one check. `--text` compares exact UTF-8 bytes. Only `--allow-final-newline` accepts an extra LF or CRLF. `--same-as` compares two distinct files byte for byte and rejects hard links to the same inode. `--nonempty` checks size alone. An existing match cannot prove a new save. Use a fresh path or a known different initial value. For structured documents check the actual content separately.

Use authorized local regular files. Final symlinks are rejected. Content comparisons read at most 16 MiB per file plus one overflow byte. Polling defaults to 500 ms, with `--timeout-ms 0` for one sample and a maximum of 4000 ms. Inspect `matched`, `bytes` and `status` (verified, empty, missing, different or file_changed). A mismatch stops a transaction. Batch and MCP require `--control` even for this read. Keep paths and expected text outside JS and avoid secrets in command arguments.

## RGB and focus

```jsonl
{"cmd":"ui","active_dialog":true,"brief":true,"roles":["label","spin button"],"fields":["name","role","bounds"]}
{"cmd":"color","red":"@1","green":"@2","blue":"@3","set":"#0088FF"}
{"cmd":"color","red":"@1","green":"@2","blue":"@3"}
```

Replace the example IDs with three different AT-SPI Value controls in one process. Confirm channel assignments from labels and bounds. Each must expose integer values in the 0–255 range with those exact endpoints. Omit set to read. A write requires control, updates channels in order and returns the final hex and matched. For dependent actions in one process use `desktop.color({red:"@1",green:"@2",blue:"@3",set:"#0088FF"})` in a single JS request with write enabled. Check the applied effect independently after accepting the dialog.

After target_lost, inspect binding. Wait passively with wait-target or send `{"cmd":"refocus"}` in the same controlled batch or MCP session. The original window ID and PID must match before and after activation. Recheck the document. Refocus never retries input or clears an uncertain write.

For unknown_field, suggestion may name a unique candidate. Confirm it using `{"cmd":"schema","operation":"key"}`. Use chord for key and value for type. Inspect step and executed on a failed plan. No field is silently rewritten.

## Verification

The [real portal tests](PORTAL_TESTS.md) use the keyboard and pointer in KCalc, verify each result through AT-SPI and check a separate PNG.

The [isolated tests](WINDOWS.md) exercise real compositors. The Sway test enables floating and disables terminal cell rounding for the test window. The [input](../../tests/desktop/input.rs) and [image](../../tests/desktop/vision.rs) tests use private D-Bus fixtures and synthetic PNGs. They verify portal messages, failed input cleanup, repeated captures, matching, mapping and ambiguity. They do not establish that a specific desktop portal will present a prompt or deliver every keysym.
