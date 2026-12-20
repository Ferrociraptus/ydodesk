# ydodesk project map

## Navigation

| Task | Entry point | Invariant |
|---|---|---|
| CLI, JSON Lines, MCP schema | [src/main.rs](src/main.rs) — `Cli`, `Command`, `Request`, `run`, `Server::desktop` | One typed command vocabulary. Only CLI starts a transport |
| Typed desktop facade | [src/backend.rs](src/backend.rs) — `DesktopBackend`, `DesktopResponse`, seven capability traits | Typed requests and replies. Dynamic JSON values stay in transport and script adapters |
| Concurrency, access policy | [src/backend/dispatch.rs](src/backend/dispatch.rs) — `DesktopBackend::dispatch` | Four concurrent reads per instance, one serialized writer. Reuse AT-SPI through OnceCell |
| Applications and windows | [src/accessibility.rs](src/accessibility.rs) — `app_roots`, `list` | PID from the accessibility bus. A top-level accessible object need not be a compositor window |
| Agent guidance | [quick](skills/quick.md), [planning](skills/planning.md), [performance](skills/performance.md), [recipes](skills/recipes.md) | Universal desktop operations. Examples validated in `tests/desktop.rs` |
| Session workflow | [src/agent.rs](src/agent.rs), [src/watch.rs](src/watch.rs), [topics](skills) | `ui`, `script`, `guard`, `watch`. Session references, snapshot-diff, exclusive scripts and transactions. `accessibility::expect` checks a group in one polling round. `main::pack` compacts homogeneous rows at the output boundary |
| Interactive write recovery | [src/recovery.rs](src/recovery.rs), [dispatch](src/backend/dispatch.rs), [paths](src/paths.rs) | Per-request path progress. The session write gate survives ordinary target rebinding and requires independent review. |
| Grouped observations | [src/observe.rs](src/observe.rs), [AT-SPI](src/accessibility.rs) | Bounded ordered reads with one optional frame. UI regions and projections share the tree walker. |
| Command discovery | [src/schema.rs](src/schema.rs), [main](src/main.rs) | Offline projection of the JSON command schema with deserialization tests for examples. |
| Private EIS peer | [tests/desktop/eis.rs](tests/desktop/eis.rs) | Simulated KWin D-Bus service and independent cursor fixture. The virtual KCalc test uses real KWin. |
| Verified edits and focus | [src/accessibility.rs](src/accessibility.rs), [src/agent.rs](src/agent.rs) | Fill verifies readback and optional checks. BoundWindow stores same-process parent IDs and the opt-in recovery policy. |
| Operation deadlines and accounting | [src/meter.rs](src/meter.rs), [dispatch](src/backend/dispatch.rs) | Per-dispatch Tokio deadline with cooperative gesture checks. Optional aggregate stderr statistics at the transport boundary. |
| Desktop applications | [src/apps.rs](src/apps.rs) | XDG catalog, GIO activation and unique compositor wait or focus |
| Drawing and coordinate spaces | [src/paths.rs](src/paths.rs), [drawing lab](tests/sessions/drawing.py), [meter](tests/sessions/measure.py) | `client_map` joins active compositor client geometry with AT-SPI `client_size`. `map_motion` and `trace` transform local points before input. Compare isolated Krita before and after without importing an image |
| Desktop inventory and media | [src/services.rs](src/services.rs) — `execute`, `player`, `player_info`, `player_actions` | Discover running services and exact MPRIS instances. Pin the owner and recheck each requested action. Snapshot reads top-level AT-SPI states through `list` |
| Compositor windows and workspaces | [src/wm/mod.rs](src/wm/mod.rs) — `DesktopBackendDispatcher::detect`, [CompositorBackend](src/wm/backend.rs), [domain types](src/wm/model.rs), `inventory`, `change`, `workspaces` | One provider per operation. Keep compositor IDs separate, validate actions and verify changes without redispatch |
| Detailed windows and cursor | [src/wm/tools.rs](src/wm/tools.rs) — `search`, `place`, `properties`, `pointer` | Check frame units and backend fields. Native kdotool pass-through is CLI-only in `run` |
| Native X11 | [display](src/x11.rs), [window manager](src/wm/x11.rs), [input](src/input/x11.rs), [test](tests/desktop/x11.rs) | Local X11, EWMH, XTEST and GetImage. Xvfb provides the private test server |
| Reusable screen selection | [stream](src/input/stream.rs), [pixel](src/pixel.rs) | Select one monitor, request frames only on demand. A sample returns RGB and a region fingerprint |
| Desktop bridges | [bridge.rs](src/wm/bridge.rs), [KWin](src/wm/kwin.js), [GNOME](bridges/gnome/ydodesk@local/extension.js) | Pin the D-Bus owner. Transient KWin script, opt-in GNOME Shell extension. Only fixed operations |
| wlroots and Sway | [protocol.rs](src/wm/protocol.rs), [sway.rs](src/wm/sway.rs) | Bind advertised Wayland interfaces. Sway IPC uses numeric IDs only. Reject duplicate Wayland fingerprints |
| Compositor verification | [Fixtures](tests/wm.rs), [Wayland server](tests/wm/wayland.rs), [Isolated sessions](tests/sessions/check.py) | Private sockets, disposable test profiles. See [matrix](docs/en/WINDOWS.md) for live versus simulated services |
| Search and identity | [src/accessibility.rs](src/accessibility.rs) — `find`, `find_once`, `cell`, `inspect`, `Node::id`, `resolve` | Breadth first, eight in flight, 512 unique nodes per pass, same owner only. Pin roots during timed searches. Resolve table cells by index. Revalidate before changes |
| Semantic control | [src/accessibility.rs](src/accessibility.rs) — `AccessibilityBackend::edit`, [domain types](src/accessibility/model.rs) | Resolve action by exact name. Skip password subtrees. Never automatically repeat a mutation |
| Targeted content | [src/accessibility.rs](src/accessibility.rs) — `describe`, `detail`, `read_content` | Inspect only selected objects. Resolve the ID and check unlock before reading Text or Value. Bound text in characters. Respect numeric and selection bounds |
| Outcome verification | [src/accessibility.rs](src/accessibility.rs) — `Condition::observed`, `wait_for`, [Wayland observe](src/wm/protocol.rs) | Check one exact condition locally with bounded backoff. Revalidate the same owner, ID and lock on each retry. Never repeat an action |
| Display capabilities | [src/display.rs](src/display.rs) — `outputs`, `Display` | Two registry round trips on a blocking worker, current mode and signed xdg-output logical layout when available |
| Permission and input | [src/input.rs](src/input.rs) — `SCREEN_SAVERS`, `status`, `locked`, `serve_locker`, `lock_screen`, `request`, `configure`, `Session`, `send` | Probe running lock providers. Subscribe before portal requests. Require an unlocked desktop, verify grants, release in reverse order |
| KWin EIS input | [src/input/kwin.rs](src/input/kwin.rs), [KCalc lab](tests/kcalc.rs) | User-selected private bus and reis sender. Run `YDODESK_TEST_KWIN=1 cargo test --test kcalc kwin_eis`. Coverage needs KWin, KCalc and AT-SPI helpers |
| Compact control | [no-screen](skills/no-screen.md), [agent](src/agent.rs), [accessibility](src/accessibility.rs), [paths](src/paths.rs) | Project UI fields, wait for a bound window, preflight numeric groups and strokes |
| Native keyboard and pointer | [src/input/native.rs](src/input/native.rs), [keyboard XML](protocols/virtual-keyboard-unstable-v1.xml), [tests](tests/desktop/native.rs) | Explicit `YDODESK_INPUT=wayland`, single seat, bounded XKB maps and logical output geometry. The compositor sync cannot verify cursor position |
| Keyboard and pointer gestures | [src/input/plan.rs](src/input/plan.rs) — `Plan::build`, `validate` | Compute required device bits and check balanced input before acquiring devices |
| Native screen capture | [src/capture.rs](src/capture.rs), [tests](tests/desktop/capture.rs) | `save`, `image`, `grab` select a single output and copy a frame or logical region via wlr-screencopy and wl_shm |
| Optional visual search | [src/vision.rs](src/vision.rs) — `Templates`, `PreparedTemplate`, `scan`, [exhaustive comparison](src/vision/matching_tests.rs), [tests](tests/desktop/vision.rs) | Read a specified image or explicitly request `input::screenshot`. Bound decoding and matching, verify mapping and uniqueness before input. See [automation](docs/en/AUTOMATION.md) |
| Help and agent prompt | [SKILL.md](SKILL.md), `Cli` | Embedded at build time. Keep CLI flags and MCP JSON aligned |
| Real input and capture | [tests/sessions/portals.py](tests/sessions/portals.py), [lab instructions](docs/en/PORTAL_TESTS.md) | Private bus, standalone headless Sway with swaylock, mixed fractional scales and native capture, KDE and GNOME portal backends and KCalc, independent AT-SPI checks for mouse and keyboard. Only use test configurations in a disposable container |
| Integration fixtures | [tests/desktop.rs](tests/desktop.rs), [tests/common](tests/common), [tests/desktop](tests/desktop) | A private D-Bus daemon without service activation, fake AT-SPI and portal objects, temporary Wayland socket |
| Real Qt verification | [tests/kcalc.rs](tests/kcalc.rs) | Opt-in private KWin and KCalc. Drop inherited session variables. Assert each intermediate display value via ydodesk |
| Build and gates | [Cargo.toml](Cargo.toml), [rust-toolchain.toml](rust-toolchain.toml), [.cargo/config.toml](.cargo/config.toml) | `cargo coverage` checks the whole binary and each source file |
| Usage and protocol references | [README.md](README.md), [Русский](docs/ru/README.md), [English](docs/en/README.md) | Keep the English entry point and both documentation trees in sync. GUIDE lists commands. PORTABILITY records measurements. ALTERNATIVES compares upstream projects and adopted techniques. RESEARCH, CONTROL and INTEGRATIONS distinguish proposals from live interfaces |
| Synchronous JS | [src/javascript.rs](src/javascript.rs), [JS skill](skills/js.md) | CLI, batch and MCP call a Rust broker. A disposable Boa worker runs behind seccompiler with bounded JSON messages and a single PID |
| Local session and permissions | [src/environment.rs](src/environment.rs), [src/input/grants.rs](src/input/grants.rs) | Local Wayland discovery and optional Secret Service storage of RemoteDesktop tokens |
| Element capture | [src/element.rs](src/element.rs) | Validate active client geometry and output before native capture or authorized portal cropping |

## Where to start

Run `codegraph sync`, then `codegraph files` or `codegraph query SYMBOL`. Before edits use `codegraph impact dispatch --file src/backend/dispatch.rs` or narrow to the actual definition. The graph cannot infer typed JSON clients, external D-Bus peers or every macro-generated call. Check the command schema, integration fixtures and both guides for those dependencies.

The three entry paths converge on `DesktopBackend::execute_json` and call `DesktopBackend::dispatch` for each desktop operation. Direct CLI commands permit explicitly requested changes. Batch and MCP need `--control`. A CLI process owns one session. JS additionally requires explicit write access. Only opt-in portal restoration saves a token. There is no daemon, background capture or event archive.
