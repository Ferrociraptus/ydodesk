# ydodesk architecture

[Русский](../ru/DESIGN.md) · [User guide](GUIDE.md) · [Research](RESEARCH.md)

## Choosing a data source

| Task | Version 0.1 implementation | Outside the current scope |
|---|---|---|
| Find an application and window | AT-SPI registry, connection owner's PID, application root children | Complete compositor window list and frame geometry |
| Control playback | MPRIS | Applications without media services |
| [Control windows and workspaces](WINDOWS.md) | KWin, GNOME Shell bridge, Sway IPC and optional Wayland protocols | Guaranteed placement or identical capabilities on every compositor |
| Press a button, focus a control, replace a field | AT-SPI Action, Component, EditableText | Widgets without semantics and confirmation of final outcomes |
| Read and verify a single element | AT-SPI Text, Value, state queries and bounded local `wait` polling | Event history and atomic check-and-act guarantees |
| Inspect displays | Wayland registry, `wl_output`, current mode | Frames, pointer coordinates and fractional scale |
| Send a shortcut or motion | RemoteDesktop `Notify*` or explicitly enabled native Wayland input | Touch, screen recording and background input interception |
| [Locate a template](AUTOMATION.md) | Portal captures, in-memory Wayland frames or files, bounded parallel RGB comparison | Continuous video and GPU acceleration |

A regular Wayland client has no unified tree of other clients' windows and widgets. The core therefore has no KWin dependency. Geometry and absolute pointer targets require a capable adapter. The latter use a measured delta and a second cursor read. Matching on title alone is unreliable. See the [research notes](RESEARCH.md) for limitations and protocol references.

## Request flow

```plantuml
@startuml
hide footbox
actor "User or agent" as Client
participant "ydodesk" as Y
participant "AT-SPI" as A
participant "Application" as App
participant "RemoteDesktop" as P
participant "Wayland" as W
Client -> Y : find PID
Y -> A : GetChildren + GetConnectionUnixProcessID
loop Up to 512 nodes, 8 at a time
  Y -> App : GetRole + GetState
  opt Available non-password node
    Y -> App : Name + GetChildren
  end
end
Y --> Client : id, role, states, actions
alt Element action available
  Client -> Y : act ID ACTION
  Y -> App : Verify ID and actions
  Y -> App : DoAction(index)
else Native Wayland selected and unlocked
  Client -> Y : key ctrl+s
  Y -> W : virtual keyboard keymap, keys and modifiers
  W --> Y : sync
else Portal selected
  Client -> Y : key ctrl+s
  Y -> P : CreateSession / SelectDevices / Start
  P --> Y : Request.Response
  opt Granted and unlocked
    Y -> P : NotifyKeyboardKeysym
  end
end
Client -> Y : find PID
@enduml
```

CLI and JSON Lines share one command type. The single MCP tool `desktop` accepts a `command` wrapper, publishes a schema and returns a structured result. Only the local `kde-compat` command forwards unrestricted arguments. It is absent from both transports. See the [MCP tools specification](https://modelcontextprotocol.io/specification/latest/server/tools) and [Rust SDK](https://github.com/modelcontextprotocol/rust-sdk).

## Latency and concurrency

- Each Tokio process admits four simultaneous read requests. A separate asynchronous mutex serializes changes. Reads can see intermediate state. Await the preceding response before sending a dependent command. Independent processes do not share the mutex. See [Tokio shared state](https://tokio.rs/tokio/tutorial/shared-state).
- AT-SPI opens lazily and reuses a connection. Automatic per-application peer connections are disabled. Bus calls use bounded concurrency through [StreamExt::buffered](https://docs.rs/futures-util/latest/futures_util/stream/trait.StreamExt.html#method.buffered) to retain traversal order.
- Breadth-first traversal deduplicates nodes and stays with the same D-Bus owner. Individual application or node polls have a 450 ms internal deadline. Output caps element names at 120 characters and actions at 16 names. A single application's `GetChildren` reply can exceed the remaining traversal budget.
- [Blocking Wayland work](https://docs.rs/tokio/latest/tokio/task/fn.spawn_blocking.html) runs outside Tokio's async workers. Monitor discovery takes two synchronization round trips. An expired await timeout cannot stop an already running blocking task.
- Batches execute sequentially. A gesture reuses an open grant when all required devices were requested. `input-session both` covers either device. A different explicit selection starts a new session. Separate CLI calls start separate processes. Do not rely on grants carrying across processes.

## Authority and correctness

IDs contain a PID, a fingerprint of the object, role and complete name (except dynamic window, frame and dialog titles), and an AT-SPI path. These references are revalidated on use. They are neither secrets nor proof of authority. A recreated object with identical metadata and address may appear identical. Validation and action are separate operations. Verify both the target and the result of consequential changes.

Changes require an unlocked desktop confirmed through a supported ScreenSaver interface or, if none reports state, the optional GNOME Shell bridge in user mode. A managed swaylock session can provide the lock state on wlroots. Portal input requires a separate grant. Direct Wayland input requires explicit selection and compositor support. A failed dispatch triggers an attempt to release keys in reverse order. A disconnect may leave the outcome unknown. There is no elevated-privilege backend.

## Verification and extensions

The [real input and capture lab](PORTAL_TESTS.md) separately checks the effects of mouse and keyboard events on an application and decodes a fresh capture.

Tests run the real executable with a local Wayland compositor and an isolated D-Bus without system service activation. Fixtures supply AT-SPI applications and a portal. They check responses, password omission, stale references, denied writes, cancellation, key order and MCP stdio. The [README](../../README.md) lists commands. The line threshold applies overall and to every production source file. Coverage cannot establish compatibility with every application.

Evaluate future extensions on a common workload. Compare median and p95 latency, D-Bus calls, JSON size and success rate. Options for large trees include [Collection.GetMatches](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Collection.html), [Cache.GetItems](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Cache.html) and event-based updates. Retain bounded traversal for incomplete toolkit implementations. [Sessions](SESSIONS.md) cache the most recent UI snapshot and subscribe to accessibility signals on demand.
