# Working in a desktop session

[Русский](../ru/SESSIONS.md) · [Guide](GUIDE.md)

## Smaller requests and verified actions

Use one `ydodesk batch --interactive --compact --control` session for authorized actions. These examples are independent. Substitute live references and verify the intended destination before sending changes.

```jsonl
{"cmd":"window-search","diff":true}
{"cmd":"window-search","diff":true}
{"cmd":"keys","chords":"ctrl+a BackSpace","id":"@3","text":""}
{"cmd":"transfer","from":"@1","row":0,"column":1,"to":"@3","expect":"ready"}
{"cmd":"screenshot","region":"20,40,640,320","max_edge":320}
```

- The first complete diff reply sets `delta.reset=true`. Keep that inventory. Identical queries then return new and changed projected rows plus `delta.removed` keys. Removal means leaving the result set. A changed filter, field list or backend resets the baseline. Truncated results omit delta and preserve the previous complete baseline. Custom fields require ref or id. A standalone CLI invocation starts fresh.
- `keys` sends up to 128 space-separated chords to one focused surface. Pass id and text together to check exact AT-SPI text within 1.5 seconds. Check matched before continuing. On an uncertain outcome inspect the result without retrying. Use transaction to group known steps and stop at the first error. No rollback.
- `transfer` replaces an editable field with complete nonempty AT-SPI text up to 4096 characters and verifies it. Omit row and column for a text source. Cell coordinates start at zero. Optional expect checks the source before writing. No clipboard access. For a non-editable destination read and validate the value, then type into a bound application and verify separately.
- Native screenshot accepts max_edge from 32 to 4096. Only the reduced PNG is saved when scaling down. The reply then includes original_size in pixels before resizing. A preview is for inspection. Use original logical coordinates for input. Element and portal captures do not support resizing.

## Small replies and independent checks

For a first look use `ydodesk ui --compact --brief`. A top-level compact UI request without explicit fields or a token budget now projects id, role and name, plus window_rect when bounds are requested. Expect objects or packed rows with a columns header. The default 320-token estimate uses three bytes per token before packing. It limits the reply, not the traversal. Check partial and partial_reasons. Narrow the scope with within, roles or names. For the earlier detailed tuples set an explicit budget such as `--token-budget 4096`. Explicit fields, regions, JS calls and script steps keep their own projections.

MCP discovery lists command names. Ask `{"command":{"cmd":"schema","operation":"ui"}}` for fields and an example. Add `"full":true` inside command for the complete operation schema, equivalent to `ydodesk schema ui --full`. Clients that generate typed bindings need this second step. The server validates every request against the Rust command type.

Run `ydodesk schema app` for a launch example. The optional `bind` field takes an exact compositor app ID string. An existing window uses action `focus` (alias `activate`). Request `title` only with `titles:true`. JSON `fill` accepts either `value` or `text`. Supplying both fails validation.

Interactive batch returns a recovery hint on `wrong_app`, `target_lost` and `rebind_required`. Inspect the active window and binding before continuing. A script may already have changed the document. Never replay a failed edit automatically. For KWin, `unsupported_keymap` means the key plan failed validation before dispatch. Use AT-SPI fill for editable Unicode fields. Verify pasted values before sending more keys.

Use a persistent batch or MCP session. Replace example IDs, PID and player with observed values. Each line is a separate example.

```jsonl
{"cmd":"window-search","fields":["ref","pid","active","app_id"]}
{"cmd":"window-search","id":"@w1","fields":["geometry","client_geometry"]}
{"cmd":"binding"}
{"cmd":"diagnose","pid":123}
{"cmd":"observe","checks":[{"cell":{"id":"@3","row":0,"column":2}},{"cell":{"id":"@3","row":0,"column":3}}]}
{"cmd":"wait-player","player":"PLAYER","status":"paused","timeout_ms":1500}
```

- `window-search --fields id,pid,active` returns just the requested columns plus backend and truncation metadata. Other columns are ref, app_id, class, title (requires --titles), geometry, client_geometry, workspace and actions. Missing values are null. Omit fields for the existing full inventory. `--field` controls matching. Use id across processes and ref only in this session. With --compact read columns before indexing rows.
- `binding` checks the current target without changing it. `diagnose PID` samples /proc visibility, window count, accessibility registration and input status separately. Null indicates an unavailable probe. An accessible process can have multiple windows or none. Check input permissions separately.
- `app launch DESKTOP_ID --bind APP_ID` requires a known exact compositor app_id with no existing match. It waits for one active match with a PID and checks its identity again. The launcher cannot prove which process created the window. Verify the document. On launch_unverified or launch_ambiguous read state before explicit recovery. Never launch again automatically.
- Geometry accepts JSON integers, numeric strings and percentage strings. A final geometry_mismatch reports requested axes, actual frame, verified=false and retry_safe=false. A one-pixel difference still fails. Missing readback after a change remains uncertain. For invalid JSON commands check missing_field, field and expected where available. Type hints do not validate every range.
- UI partial_reasons can report folded tables, traversal limits, result limit, skipped objects or token_budget. Narrow the scope before concluding a control is absent. An active modal alert requires a verified parent. Cell checks take zero-based indices and share the 32-check limit. Wait for recalculation first.
- Discover supported controls via `players --actions`. Wait for playing, paused or stopped on the same MPRIS owner, with a 1–10000 ms timeout. An empty list does not rule out playback.

## KWin ScreenShot2

Avoid this provider on GPU-less virtual KWin 6.8.4. The compositor crashed in EGL in that [test configuration](PORTABILITY.md#packages).

```sh
YDODESK_CAPTURE=kwin ydodesk screenshot --region 20,20,64,32
YDODESK_CAPTURE=kwin ydodesk pixel 20 20 --screen
```

Select the provider before starting a controlled batch or MCP server. KWin decides access. No stream or portal is opened. Use --output NAME with multiple monitors. Coordinates are relative to that output in logical units. Areas cannot cross outputs. The maximum edge is 8192 and the raw limit is 192 MiB. Element screenshots request only the mapped rectangle. Native observe --screen samples one frame on a single output. Never use pixels for metadata-only tasks.

Virtual KWin 6.8.4 accepted an unregistered caller here. Where local policy requires an approved application, the [desktop entry template](../../bridges/kwin/ydodesk.desktop.in) describes the restricted interface for packaging. Replace @EXECUTABLE@ with the trusted absolute binary path. Registration can grant ongoing capture access to that executable. Nothing is installed automatically. Stop on permission_denied. The default portal remains available for explicitly approved use. A portal_timeout during stream open leaves no usable grant. A cancelled request reports permission_denied. Never automatically retry or switch providers.

## Choose the execution mode

First confirm the application and document. When a task branches on UI state in one process, start with `ydodesk --skill=js`. Replace the PID and observed name. This read-only script returns a boolean.

```sh
ydodesk js --pid 123 'const q=desktop.getByRole("entry",{name:"Search"}); q.waitFor({state:"focused"}).matched'
```

A script runs locally. Reacquire locators after a UI rebuild. Use a single command for a single action, `observe` for several readings, and `transaction` for a checked sequence crossing windows. JS can inspect the active window and send guarded input to a bound window. Read `ydodesk schema values`, `schema gesture` or `schema strokes` for exact JSON keys and selected examples. The batch and MCP equivalent is `{"cmd":"schema","operation":"values"}`. Schema discovery works offline. Commands exclusive to local startup are outside the JSON schema.

## Repeated workflows and recovery

Prefer a direct command for one known action. For repeated decisions, register a script in one batch or MCP session. Replace example IDs with current references. The first request stores the source and executes it. Later requests omit source. Supply fresh JSON data in args, never concatenate untrusted input into code.

```jsonl
{"cmd":"js","name":"equal","pid":123,"source":"desktop.element(args.id).read().text===args.want","args":{"id":"@3","want":"ok"}}
{"cmd":"js","name":"equal","pid":123,"args":{"id":"@7","want":"ready"}}
```

Each run starts a new isolated worker. Only the source and scope survive in process memory. A name uses 1–32 ASCII letters, digits, underscores or hyphens. Up to 16 immutable names are available per process. Always supply the same positive pid and write mode. A different scope gives js_scope_mismatch. A duplicate definition gives js_name_taken, and a missing name gives js_name_unknown. A failed execution may leave the name registered. Verify effects before deciding how to continue. The args object defaults to {} and accepts up to 8192 serialized bytes. Direct CLI supports `ydodesk js --args '{"n":21}' 'args.n * 2'`. A new CLI process has no existing names.

If the focused editor changes its accessible name during fill, the mandatory exact readback can return refreshed_id for the same owner, object path and role. This requires a showing, focused and editable text or entry control before and after the edit. Discard the old ID. After saving, check the file independently. No automatic write retry occurs.

In batch --interactive, stale_id and not_readable keep the session alive even in a write script. Check continuing, hint and retry_safe. Refresh UI references or inspect interfaces before new work. Script exceptions and argument or call-limit errors can also leave the session open. Earlier changes remain. An uncertain outcome still blocks changes pending explicit review. Plain batch stops on errors.

## Guarded input and dialogs

Use the following as separate examples. Replace the active PID, labels and references with observed values. `ui --names Apply,Cancel` matches up to 32 exact names before the limit (512 bytes each). For large trees use brief, within and fields, then snapshot-diff for the same query. Refresh IDs after layout changes.

```jsonl
{"cmd":"ui","active_dialog":true,"names":["Apply","Cancel"],"fields":["name","role"]}
{"cmd":"dialog","action":"accept","id":"@4","checks":[{"id":"@8","state":"enabled"}]}
{"cmd":"color","red":"@1","green":"@2","blue":"@3","expect":"#0088FF"}
{"cmd":"js","pid":123,"write":true,"source":"desktop.applyAndVerify('@4',()=>desktop.element('@8').waitFor({state:'enabled'}).matched)"}
```

Use `dialog accept ID` or `dialog cancel ID` with the full ID in CLI. The caller selects the button by its observed purpose. The action records intent. It cannot infer the meaning of arbitrary localized labels. The button must be showing inside the sole active dialog of the same process, with a unique press, click or activate action. The command checks closure and optional independent checks on existing same-process elements. The default verification budget is 1500 ms (1–4000). An uncertain result blocks further writes pending review. Check effect_verified before claiming an independent effect.

In JS use `desktop.dialog({action:"cancel",id:"@4"})` or `desktop.applyAndVerify("@4",probe)`. The latter accepts once, waits for closure, calls the synchronous probe and returns its boolean. Stop on false or error. For settings, reopen the control from the verified parent and read again. Use color with expect on the new references. If the previous color differs, matched is false and any requested set is skipped. The comparison and update are sequential, not atomic. A match before applying only proves staged values. See `ydodesk --skill=js`.

`desktop.window()` reports the active same-PID ID and geometry. With write access use `desktop.bind()` on the confirmed active window, then `desktop.key("ctrl+s")`, `desktop.click({button:"left",x:40,y:20})` or `desktop.strokes(options)` with client coordinates only. These calls use the same permission, focus and lock checks as CLI. Verify the destination as shortcuts can affect other apps. Use `desktop.transition("dialog")` and `desktop.transition("parent")` for physical input in a separate same-PID modal. For AT-SPI alone leave the parent bound. `desktop.refocus()` explicitly restores the binding. `desktop.waitMs(100)` permits 0–1000 ms per call. Prefer observable conditions.

With --stats each JSON record also contains delta. It identifies the command and reports elapsed_us, operations, errors, UI counts and estimated token deltas for that request, including nested work. A script counts once at the transport. The command name for malformed input is invalid. No parameter values are logged.

## Choose the application

Use `ydodesk --skill=quick` for the shortest offline introduction. `--skill` lists topics. Load `recipes` for common operations, `planning` for choosing an approach or `performance` for reducing output.

`apps` lists running accessible processes. `app list` and `app search` enumerate up to 256 visible applications from top-level .desktop files in the XDG data directories. Search ignores case. Launch uses an exact ID and the installed `gio launch` helper. It never accepts a shell command. A request can reuse an existing process. Confirm a unique compositor window with `app wait` or `app focus` using a PID, exact window ID or advertised app_id. An app_id can differ from a desktop file ID. Wait defaults to 3000 ms, maximum 60000. Out-of-range deadlines return `invalid_timeout`. Supply one positive PID or one identifier to avoid `invalid_target`. Substitute real identifiers in these examples.

```sh
ydodesk --skill=quick
ydodesk app search editor
ydodesk app list
ydodesk app launch org.example.Editor
ydodesk app wait --pid 1234 --timeout-ms 3000
ydodesk app focus --pid 1234
ydodesk ui --active
ydodesk batch --control
```

## Compact queries and checkpoints

Start `ydodesk batch --interactive --compact`. Add `--control` for authorized writes. Send individual lines and replace `@3` with a verified editable field in this process.

```jsonl
{"cmd":"ui","active":true,"interactive_only":true,"brief":true,"fields":["name","role","states"],"limit":12}
{"cmd":"snapshot-diff"}
{"cmd":"expect","checks":[{"id":"@3","state":"focused"},{"id":"@3","text":"example"}],"timeout_ms":1500}
{"cmd":"transaction","steps":[{"cmd":"text","id":"@3","value":"updated"},{"cmd":"expect","checks":[{"id":"@3","text":"updated"}]}]}
```

- `ui --interactive-only` filters by role and state before the limit. Omit it for labels and static text. `snapshot-diff` repeats the last successful UI query with the same scope and fields, then advances the baseline. A partial tree cannot prove removal. On `snapshot_required` query the intended window again.
- `--compact` packs uniform objects in `items` into rows with shared `columns` when smaller. Accept both formats. MCP also accepts `{"compact":true,"command":{"cmd":"apps"}}`. Script results keep their shape.
- `expect` checks 1–16 conditions concurrently. Each specifies one ID and one text, numeric value or state. All must match in one polling round within 1–4000 ms.
- `transaction` validates 1–32 ordered steps. Use `"as":"q"` and reference `"$q"` in later IDs, including checks. Nested transactions, scripts and JS are unsupported. Success returns the last result and `executed`. Errors or negative `matched` or `accepted` stop execution. The failing step starts at 1. Completed calls include returned mismatches. There is no rollback. Check the effect in the application before retrying, especially after unverified input.

## Compact maps and grouped observations

```jsonl
{"cmd":"ui","active":true,"regions":true,"token_budget":240}
{"cmd":"ui","active":true,"within":"@2","roles":["entry","button"],"interfaces":["Component"],"fields":["role","name"],"limit":8}
{"cmd":"observe","checks":[{"text":"@3"},{"value":"@5"},{"focused":"@3"}]}
```

Use observed IDs from this process. Region rows contain a stable reference, role and direct child count. Folded tables have a null count. Do not combine regions with fields or bounds. Use either role or roles. Multiple roles match any, interfaces require all (for example `--interfaces Text,EditableText`). Both lists allow 32 entries. `--token-budget` accepts 32–65536 and estimates three JSON bytes per token with space reserved for metadata. Narrow on partial. A diff uses the same query and budget. A truncated removal list leaves the baseline intact.

`observe` accepts 1–32 single-key checks. It returns ordered readings with up to 256 characters per text page. Independent accessibility reads use at most eight concurrent operations. This is not an atomic snapshot. For explicitly authorized pixels, supply `--source FILE` or `--screen` with control permission and either an open ScreenCast stream or one explicitly selected native output. All points use one decoded image or frame in source pixel coordinates. Do not request pixels in metadata-only work.

```sh
ydodesk observe '[{"pixel":[1,1]},{"pixel":[2,2]}]' --source test.png
```

## Checked edits, focus and timing

Start `ydodesk batch --interactive --control --compact --stats` for authorized changes. These are independent examples. Replace references after observing the actual controls and active windows.

```jsonl
{"cmd":"fill","id":"@3","value":"example","checks":[{"id":"@4","state":"enabled"}]}
{"cmd":"target","window":"@w1","recover":true}
{"cmd":"target","transition":"dialog","window":"@w2"}
{"cmd":"target","transition":"parent"}
```

- `fill ID VALUE` replaces up to 4096 characters and verifies exact readback. Add `--checks` with 1–15 independent AT-SPI checks and `--timeout-ms` in 1–4000 (default 1500). Inspect applied state after `fill_unverified`. An echo does not prove a setting was committed.
- `target --window ID --recover` allows the next write after focus loss only when the same active ID and PID return within a 350 ms check. No operation is replayed. Confirm earlier effects. For a known same-process dialog with its own ID, push it with `target --transition dialog --window ID` after opening. Return with `target --transition parent` once the original window is active. Up to eight levels. Confirm the relationship yourself. Embedded dialogs keep the current binding.
- With `--compact`, a script error identifies the failing step and completed count where available. Interactive batch can continue after selector, validation and condition errors. Check `continuing` on every error. After an uncertain write interactive mode permits inspection and cleanup while blocking further writes. Never resend a whole sequence after partial progress.
- `--operation-ms 3000` lowers each dispatch deadline (1–90000 ms), including individual script steps. Existing shorter limits still apply. Physical gestures check the deadline at input guards to allow release. A blocked provider or a single long wait may run longer. Lock acquisition, transport queues and script setup are outside this budget.
- `--stats` emits JSON to stderr for each batch line, regular direct command or MCP desktop request. It reports cumulative calls, budgeted operations, errors and estimated tokens (total bytes divided by three, rounded up), plus this request's elapsed milliseconds and byte counts. CLI input counts argument bytes, batch counts lines without terminators. MCP counts compact command JSON and structured output. Separate input and output estimates, cumulative request time in microseconds, UI query count and diff count are also reported. Concurrent request durations overlap. Help, skill output and special startup modes are excluded. Use a tokenizer for exact comparisons.

### Review an uncertain outcome

On `outcome_unknown` or `fill_unverified` stop sending changes. The device session is invalidated. In interactive batch or MCP, references and independent stream grants can survive. For a path group, completed counts finished paths, interrupted identifies the one-based interrupted path and last_verified gives the last confirmed endpoint or null. Script step counts are separate. A pointer receipt cannot verify document contents.

Read the target and inspect actual effects. Never retry automatically. Only after independent review send a standalone `{"cmd":"recover","window":"@w1","pid":123,"reviewed":true}` with the observed window and PID. The server verifies unlock and exact active identity, resets the binding and clears the write block. Review is the caller's assertion. A mismatch keeps writes blocked. Reauthorize devices as needed. Plain batch still exits on error.

Script and transaction accept `as` to name results, `$name` for unique IDs and `$name.window` for the window from an active UI query. Use either `if` or `if_not` with a prior result name. The negative branch requires an empty complete list or an explicit negative match or acceptance. A partial empty tree cannot prove absence. Use `wait` with `changed` or `window_active` for a specific transition. For `fill`, accepted means the AT-SPI edit returned successfully, matched checks exact readback, and effect_verified requires a successful extra condition on a different ID. Choose a meaningful condition. A pre-existing match alone cannot prove causality. JS locator fill is a text edit and requires an explicit effect check.

## Keep one session

In batch send each JSON object on a separate line. MCP uses the same objects as the `command` argument of `desktop`. Use `serve --control` only for authorized changes. Plain batch exits on error. Keep one process for device grants, references, targets and snapshots. Independent CLI invocations need full IDs.

`ui` defaults to the active application's PID. Rows are [reference, parent, role, name, optional details]. An empty parent denotes a root. Anonymous layout nodes may be collapsed. The tree spans the application, which may have several documents. Check the document before editing. Use `--within` for a subtree, `--all` to include hidden nodes, `--bounds` for window-relative rectangles and `--limit` for 1–512 rows (default 64). Each traversal visits at most 512 nodes. A partial response cannot establish absence.

```jsonl
{"cmd":"ui","active":true,"bounds":true}
{"cmd":"inspect","id":"@3"}
{"cmd":"act","id":"@3","action":"Press","expect_dialog":true}
{"cmd":"ui","active":true,"bounds":true}
```

Replace @3 with the actual control. Use `act ID` without an action only when exactly one exists. `--expect-dialog` observes a newly active top-level AT-SPI dialog in the same process, including when a modal window blocks the action reply. Verify the dialog contents. On `outcome_unknown` inspect the current state before proceeding.

Each process remembers up to 4096 short references. @w identifies a compositor window. AT-SPI references are revalidated against owner, path and role. A frame, window or dialog can change its title while retaining its ID. Other roles still check names. An object recreated with the same identifying properties may be indistinguishable. Refresh after structural changes. Use `--diff` with the same scope as the last snapshot for new or changed rows and removed references. Removals are omitted for partial scans.

```jsonl
{"cmd":"ui","pid":1234,"all":true}
{"cmd":"ui","pid":1234,"all":true,"diff":true}
```

## Observe and combine operations

By default `batch` stops at the first error. `line` and script validation `step` start at 1. For example, `{"cmd":"act"}` on line 1 returns `{"error":"invalid_command","line":1,"missing_field":"id"}`. Other decoding errors include a `reason`. Do not replay completed writes.

```sh
ydodesk wait --pid 1234 --dialog
ydodesk wait --pid 1234 --appeared --role button --name Create
ydodesk wait --changed ID --timeout-ms 2500
ydodesk wait --closed ID
ydodesk wait --window-active WINDOW_ID
ydodesk wait --pid 1234 --idle 300
```

These waits default to 1500 ms and allow up to 10000. Appearance checks current presence, including a control already present. Names are exact. Narrow queries before using the returned ID. Change compares inspected metadata and available numeric or text content (up to 4096 characters) from the start of the wait. Idle means a stable sampled tree of up to 50 entries. Check `partial`. AT-SPI signals wake the observer with periodic checks as a fallback. With the native Wayland provider, window waits follow toplevel events. The wlroots handle remains pinned across title changes during the wait. The ext catalog reports closure only. Other adapters poll a pinned provider. A closed element requires evidence from a complete scan. For existing text, numeric or state assertions use the original `wait ID` syntax.

```jsonl
{"cmd":"script","steps":[{"cmd":"find","pid":1234,"role":"button","name":"Save","exact":true,"as":"save"},{"cmd":"act","id":"$save","action":"Press","if":"$save"}]}
```

`script` also accepts a JSON array as a single CLI argument. Each of 1–32 steps accepts an optional `as` and either `if` or `if_not`. An empty result list or false matched flag skips a conditional step. Reference the ID of an earlier result with `$name` in id, within, window, changed, closed or window_active. A list must have one unambiguous entry. The response counts executed steps and returns the last result. Scripts run exclusively and stop at the first error. Completed steps remain in effect. Never retry a whole script blindly.

## JavaScript and AT-SPI

Replace the PID, name and reference with values from your session. CLI `js -` accepts source on stdin. For batch and MCP send the source string directly.

```sh
ydodesk --skill=js
ydodesk js --pid 1234 'desktop.getByRole("entry",{name:"Search"}).read().text'
ydodesk js --pid 1234 --write 'const q=desktop.getByRole("entry",{name:"Search"}); q.fill("map"); q.waitFor({text:"map"}); q.read().text'
```

```jsonl
{"cmd":"js","pid":1234,"source":"desktop.ui({limit:40}).items.map(row => row[2])"}
{"cmd":"js","pid":1234,"write":true,"source":"desktop.element('@3').focus()"}
```

The last expression becomes `result`, with `calls` counting desktop requests. Without a PID, the first request pins the active application. Use `desktop.find({role,name,state,within,limit})` for discovery. `getByRole` requires one match, an exact name if supplied and a complete search. Narrow the scope with `within` on `ambiguous_target`. An element exposes `id`, `inspect()`, `read({offset,limit})`, `waitFor({text})` (or one value or state), `focus()`, `fill(text)`, `setValue(number)`, `click()` and `act(action)`. Click invokes a single accessible action. Use `act` for an explicit choice.

Read-only by default. For changes use CLI `--write` or both `--control` and `write:true` in batch and MCP. Review the source. UI actions can send data or delete it. Never evaluate interface content. Errors stop the operation without undoing previous changes. Check the state before retrying.

Each invocation uses a fresh synchronous Boa process with seccomp. No shell, file, network or screenshot API. The broker restricts physical input to a verified binding. Limits are 32 KiB of source, 32 calls, 64 KiB per worker message including the result, 256 MiB address space, 3 CPU seconds and 15 seconds elapsed. Return small JSON values. On `js_sandbox` check Linux seccomp support. Use `script` for fixed command sequences. Nesting JS inside it is unsupported.

## Session recovery and element capture

When display variables are absent, ydodesk can discover a single owned Wayland socket and matching user bus in a private runtime directory. It skips SSH and existing X11 displays. Set `YDODESK_NO_DISCOVERY=1` to disable discovery. With `batch --interactive` only continue on `continuing:true`. A terminal failure closes the process.

Use `{"cmd":"screenshot","element":"@3"}` in the same process as `ui`, or `ydodesk screenshot --element ID` with a full ID. Native `YDODESK_CAPTURE=wayland` needs a supported output. The visible element must belong to the active window and map to one output via `client-map`. Other windows can obscure it. The crop has mode 0600. The portal requires one output and explicit `--allow-full-screen` (`allow_full_screen:true`). It saves a full screenshot before cropping. The original can remain even on error. Check `source_path` on success.

## Draw and check the result

Run `ydodesk client-map` for the active window. It returns the compositor window ID, local AT-SPI `size`, desktop `offset` and per-axis `scale`. Pass local coordinates directly to `move`, `drag` or `mouse` with `--space client`. For example, `ydodesk move 50% 50% --space client` targets the client center. In batch use `{"cmd":"client-map"}` and `{"cmd":"move","dx":100,"dy":200,"space":"client"}`. Pin the intended window first. The client includes toolbars and panels.

Each operation reads the active compositor window, looks up the active accessible top level by PID and rechecks the ID, PID and client rectangle. The client origin supplies the offset. Dividing logical client dimensions by accessible dimensions gives the two scale factors. Rounding can make them slightly different. Ambiguous targets, missing geometry and incompatible aspect ratios stop the operation. Keep the layout stable throughout a stroke. This uses metadata only. It needs KWin client geometry, a GNOME bridge with frame-to-client conversion or Sway IPC with window_rect.

Run `python3 tests/sessions/portals.py kde target/release/ydodesk --approve-test-dialogs --client` in the [private lab](PORTAL_TESTS.md). With Qt at 125%, Krita reported 819×578 and KWin reported 1024×722 at (0, 46). Four brush strokes were checked in the saved document. The scale is set only for the test application. GNOME and Sway were not tested with Krita.

`window_rect` is local. `element:ID` rejects zero screen origins and identical screen and local origins as ambiguous, even if correct. The optional manual override `--space client:SCALE,DX,DY` maps integer client points to logical desktop points by multiplying each axis by the same positive scale, adding the corresponding offset and rounding. For example, `client:0.996,0,28.1` maps (500, 0) to (498, 28). Verify this mapping independently and recalibrate after moving, resizing or changing scale. It does not constrain input to a window or determine canvas bounds.

```jsonl
{"cmd":"input-session","devices":"pointer"}
{"cmd":"target","window":"@w1"}
{"cmd":"move","dx":"50%","dy":"50%","space":"window:@w1"}
{"cmd":"mouse","kind":"arc","space":"window:@w1","center":"400,300","radius":"100,80","from":20,"to":160,"segments":30,"duration_ms":650,"button":"left"}
{"cmd":"target","clear":true}
{"cmd":"input-session","devices":"close"}
```

Obtain consent before binding the active window. Substitute the current window reference from `ui --active`. `target --pid` also pins the current window ID. Input checks focus before sending and during gestures. `target_lost` stops dispatch and attempts to release held inputs. A focus check cannot prevent every race or ensure a hit inside a document. Confirm the pointer location independently. End a binding before switching to an unrelated window. Always release the device grant.

```sh
ydodesk move 100 200 --space desktop
ydodesk move 50% 50% --space element:ID
ydodesk move 100 200 --space output:DP-1
ydodesk mouse path --points '[[100,100],[200,150],[300,100]]'
ydodesk mouse bezier --points '[[100,100],[140,250],[250,250],[300,100]]' --button left
ydodesk mouse ellipse --center 500,500 --radius 240,200 --button left
ydodesk analyze after.png --compare before.png --region 20,30,160,120
```

`--space` implies absolute motion. Desktop coordinates are signed logical units. The window, element and output spaces accept local coordinates, and move and drag in these spaces accept percentages including 100% for the final pixel. Element coordinates require reliable AT-SPI screen extents. Do not assume a toolkit supports global coordinates on Wayland. A missing mapping returns an error.

A path takes 2–61 points. A cubic Bézier takes four. Arc angles run clockwise from the right. Supply one radius or two separated by a comma. Curves use 2–60 segments (default 48). Duration distributes 0–4800 ms across segments, default 600. Input transport overhead adds time. Omitting the button moves without drawing. The start is absolute, followed by relative segments. Check endpoint verification where supported. Native Wayland cannot read back the global cursor.

`analyze` reads local PNG/JPEG data. It reports mean RGB, and with an equal-sized comparison image, the changed pixel count and enclosing bounds. Its region uses image pixels. This cannot establish the meaning of the change.

## Reproduce the Krita measurement

Use a fresh checkout path and the [virtual KDE dependencies](PORTAL_TESTS.md) with Krita, Pillow, Python and the musl target. This isolated runner permits prompts only in the private lab. The normal session never receives input.

```sh
git worktree add --detach /tmp/ydodesk-reference 6bc350d
cargo build --manifest-path /tmp/ydodesk-reference/Cargo.toml --release --locked --target x86_64-unknown-linux-musl
cargo build --release --locked --target x86_64-unknown-linux-musl
python3 -m venv --system-site-packages /tmp/ydodesk-meter
/tmp/ydodesk-meter/bin/pip install tiktoken==0.14.0
/tmp/ydodesk-meter/bin/python tests/sessions/measure.py /tmp/ydodesk-reference/target/x86_64-unknown-linux-musl/release/ydodesk target/x86_64-unknown-linux-musl/release/ydodesk --approve-test-dialogs
```

On the same machine the [runner](../../tests/sessions/drawing.py) used two fresh virtual KWin sessions and the real RemoteDesktop portal. It created a Krita document, selected the brush, drew an outline, eyes and smile with four strokes, saved a .kra file and checked image regions inside it. No drawing was imported.

| | 6bc350d | Updated |
|---|---:|---:|
| JSON Lines | 28 | 8 |
| Commands after expanding script | 28 | 22 |
| Request tokens | 2124 | 516 |
| Reply tokens | 1340 | 316 |
| Total JSON tokens | 3464 | 832 |
| --skill | 1517 | 358 |
| Lab time, s | 25.34 | 27.10 |

The [meter](../../tests/sessions/measure.py) sums o200k_base tokens for compact JSON requests and replies without line terminators from device acquisition to release. It excludes application startup, harness readiness and dialog probes, portal approval, artifact checks, MCP envelopes and model reasoning. The core prompt is counted separately. In this pair of runs calls fell by 71.4% and JSON tokens by 76.0%. Time includes lab startup and shutdown. This does not demonstrate a speedup. PIDs, paths, window IDs, timings and reply sizes may vary.

A repeat on the final build used 28 versus 8 calls and 3453 versus 833 JSON tokens. The two runs took 24.95 and 25.01 seconds respectively.
