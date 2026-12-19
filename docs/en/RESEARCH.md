# What a local MCP server can access on Wayland

The [guide](GUIDE.md) covers MPRIS. See [window management](WINDOWS.md) for the implemented KDE, GNOME, Sway and Wayland operations and [measurements](PORTABILITY.md) for test environments.

**This document explores the capabilities of Wayland and related interfaces.** The current version of `ydodesk` supports the following metadata and input interfaces. It reads UI elements through [AT-SPI](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Accessible.html), retrieves monitor information through [`wl_output`](https://wayland.freedesktop.org/docs/html/apa.html), and sends input through the portal’s [`RemoteDesktop.Notify*` methods](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html). It works without KWin or screenshots.

On Plasma 6, ydodesk loads a transient KWin script for window operations. Compatible D-Bus actions can address applications directly. Input and screen capture are separate capabilities. Only [explicit capture commands](AUTOMATION.md) request individual images. Continuous streaming is outside the current implementation.

The findings below come from project specifications and source code. Check interface availability, versions, and client permissions in the target session. An installed package or desktop environment name alone cannot establish what the client can use.

## What a regular Wayland client can see

A client connects to the compositor, discovers available global objects and interface versions through `wl_registry`, subscribes to events, and maintains a local view of the state. The registry announces objects as they appear and disappear. These can include monitors (`wl_output`) and groups of input devices (`wl_seat`). The core protocol provides no list of other clients’ windows, widget tree, or command to send input to an arbitrary window. Coordinates in `wl_pointer.motion` are relative to the surface with pointer focus. See the [Wayland protocol model](https://wayland.freedesktop.org/docs/book/Protocol.html) and [core interface specification](https://wayland.freedesktop.org/docs/html/apa.html).

| Interface | Available data and operations | Limitations |
|---|---|---|
| [xdg-shell](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/stable/xdg-shell/xdg-shell.xml) | A client sets the title and `app_id` of its own window | Multiple windows may share an `app_id`. An application may change it after the window is mapped |
| [xdg-activation-v1](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/staging/xdg-activation/xdg-activation-v1.xml) | A client passes a token to the application that requests activation of its own surface | The compositor may decline the request |
| [ext-foreign-toplevel-list-v1 XML](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/staging/ext-foreign-toplevel-list/ext-foreign-toplevel-list-v1.xml) and [event descriptions](https://wayland.app/protocols/ext-foreign-toplevel-list-v1) | Announces mapped windows and their `identifier`, `title`, and `app_id`. Apply updates together on `done` and discard the handle on `closed` | The identifier expires when the window is unmapped. The protocol provides no focus state, PID, geometry, or actions. XWayland coverage depends on the compositor |
| [wlr-foreign-toplevel-management-unstable-v1](https://github.com/swaywm/wlr-protocols/blob/master/unstable/wlr-foreign-toplevel-management-unstable-v1.xml) | Where available, this extension reports titles, app IDs, outputs, and states. It accepts requests to activate, minimize, maximize, or close a window | Verify results through events. `set_rectangle` provides a hint for animations, such as a button’s position on a panel. It does not return the window’s coordinates |

## Window management across desktops

### KDE Plasma 6

For persistent integration, the user installs and enables a trusted [KWin script](https://develop.kde.org/docs/plasma/kwin/). The script can access windows exposed by the window manager’s scripting API. Some internal KWin surfaces are outside its scope.

* **Initial state.** In JavaScript, [`workspace.windowList()`](https://github.com/KDE/kwin/blob/master/src/scripting/workspace_wrapper.h) returns windows. [`workspace` and `Window`](https://develop.kde.org/docs/plasma/kwin/api/) expose `activeWindow`, the `internalId` UUID, `caption`, `resourceClass`, `desktopFileName`, `pid`, `output`, `desktops`, `minimized`, `frameGeometry`, and `clientGeometry`. An empty `desktops` list means the window is on all desktops. The window’s center determines its `output`.
* **Updates.** Subscribe to `windowAdded`, `windowRemoved`, `windowActivated`, `screensChanged`, and signals from individual windows, including `captionChanged`, `frameGeometryChanged`, `clientGeometryChanged`, and `minimizedChanged`. The script can forward updates asynchronously to a local service through `callDBus`. The script initiates this outgoing call. See [KWin signals and functions](https://develop.kde.org/docs/plasma/kwin/api/).
* **Control.** The script can assign `workspace.activeWindow`, change `minimized`, `desktops`, or `frameGeometry`, and call `closeWindow()`. Check window capabilities before making a request and verify the resulting state afterward. See [KWin properties and methods](https://develop.kde.org/docs/plasma/kwin/api/) and the [`Window` definition](https://github.com/KDE/kwin/blob/master/src/window.h).

KDE describes [`org_kde_plasma_window_management`](https://github.com/KDE/plasma-wayland-protocols/blob/master/src/protocols/plasma-window-management.xml) as an internal desktop protocol and explicitly rules out use by regular clients. Although it provides UUID, PID, and geometry events, an MCP server should avoid depending on it. [KWin filters this interface for sandboxed clients](https://github.com/KDE/kwin/blob/master/src/wayland_server.cpp).

### GNOME and wlroots

| Environment | Window discovery and control |
|---|---|
| GNOME Shell / Mutter | A user-enabled [Shell extension](https://gjs.guide/extensions/overview/architecture.html) can access windows, focus, and window creation events through [`Meta.Display`](https://mutter.gnome.org/meta/class.Display.html). [`Meta.Window`](https://mutter.gnome.org/meta/class.Window.html) exposes the title, PID when available, geometry, activation, and resizing. [Shell checks the sender of Introspect requests](https://github.com/GNOME/gnome-shell/blob/main/js/misc/introspect.js), so an arbitrary process cannot assume D-Bus access |
| Compositors based on wlroots | Check which extensions appear in `wl_registry`. Sway has its own [IPC](https://github.com/swaywm/sway/blob/master/sway/sway-ipc.7.scd) with `GET_TREE`, `SUBSCRIBE`, and `RUN_COMMAND`. The tree includes `rect`, `focused`, `app_id`, and `pid`. Where supported, `foreign_toplevel_identifier` links a node to `ext-foreign-toplevel-list-v1`. The client needs access to the IPC socket for the target Sway session |

## UI elements and application commands

AT-SPI uses a separate accessibility bus over D-Bus. The client needs access to that bus, and the application must register and expose objects. See [application registration](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Socket.html) and the [AT-SPI cache](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Cache.html). Tree coverage depends on how widgets implement accessibility in [Qt](https://doc.qt.io/qt-6/accessible-qwidget.html) and [GTK](https://docs.gtk.org/gtk4/section-accessibility.html). A custom drawing area may have no accessible children.

| Task | What to check on the selected node |
|---|---|
| Find an element | [Accessible](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Accessible.html) exposes the name, role, states, relations, children, and `GetInterfaces`. Query only supported interfaces |
| Press a button or request focus | [Action](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Action.html) lists actions through `GetActions` and invokes the chosen action by index through `DoAction`. [Component](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/iface.Component.html) provides focus requests, scrolling, and bounds |
| Read or replace text | [Text](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/iface.Text.html) exposes text ranges, selection, and caret position. Inserting or replacing text requires [EditableText](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/iface.EditableText.html) |
| Select an item or adjust a number | [Selection](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/iface.Selection.html) handles child selection. [Value](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/iface.Value.html) exposes the current value, limits, and a method to change the value |

Useful [AT-SPI events](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/method.EventListener.register.html) include `object:state-changed`, `object:children-changed`, `object:property-change:accessible-name`, and `window:activate`. Refresh the affected branch after an event. Wayland does not support the legacy [DeviceEventListener](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.DeviceEventListener.html).

**Matching a window.** An AT-SPI reference consists of a bus name and an object path. The application supplies [AccessibleId](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/method.Accessible.get_accessible_id.html). These values have no guaranteed mapping to a KWin UUID. If a process has two windows, use PID, title, role, and focus together to identify the target. If several candidates remain, return them and skip the action. Resolve references again after a window closes or an application restarts.

**Direct commands.** Applications that implement [`org.freedesktop.Application`](https://specifications.freedesktop.org/desktop-entry/latest/dbus.html) expose `Activate`, `Open`, and `ActivateAction`. Media players can use [MPRIS](https://specifications.freedesktop.org/mpris/latest/Player_Interface.html) to report `PlaybackStatus`, `Metadata`, and `CanPause`, and to accept `Pause`. An MCP server should expose a specific command and verify the expected result. A sandboxed client may have [limited access to the session bus](https://docs.flatpak.org/en/latest/sandbox-permissions.html).

## Permissions for input and screen capture

[Fedora packages xdg-desktop-portal-kde](https://packages.fedoraproject.org/pkgs/xdg-desktop-portal-kde/xdg-desktop-portal-kde/). The [KDE backend](https://github.com/KDE/xdg-desktop-portal-kde/blob/master/data/kde.portal) advertises RemoteDesktop and ScreenCast, and its [RemoteDesktop implementation](https://github.com/KDE/xdg-desktop-portal-kde/blob/master/src/remotedesktop.cpp) supports EIS. For comparison, [xdg-desktop-portal-wlr](https://github.com/emersion/xdg-desktop-portal-wlr) implements only Screenshot and ScreenCast. Screen capture support does not imply input support.

1. **Input.** Check the [RemoteDesktop](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) version and `AvailableDeviceTypes`. Call `CreateSession`, request only the necessary devices through `SelectDevices`, then call `Start`. Wait for a successful [`Request.Response`](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Request.html) at each step. The portal handles user consent. Use only devices granted in the `devices` bitmask returned by `Start`.
2. **Optional video.** Check `AvailableSourceTypes` on [ScreenCast](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html). For a combined session, call `ScreenCast.SelectSources` before `RemoteDesktop.Start` with the same session handle. For standalone capture, use ScreenCast’s own `CreateSession` and `Start`. Once the user grants access, `OpenPipeWireRemote` provides access to the selected PipeWire streams.
3. **Input delivery.** After startup, [`ConnectToEIS`](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) can be called once to obtain a file descriptor for a [libei](https://libinput.pages.freedesktop.org/libei/) sender. Once connected to EIS, the session disallows `Notify*` methods. Sessions without EIS can use the portal’s supported `Notify*` methods. Stop if the user declines access or the portal emits [`Session.Closed`](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Session.html).

## Avoiding clicks on the wrong target

* [AT-SPI Component](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Component.html) supports coordinates relative to the parent, window, or screen. Store the coordinate system with the rectangle. Applications running on Wayland may lack global position information, as [documented for GTK](https://docs.gtk.org/gtk3/method.Window.get_position.html).
* In [KWin](https://develop.kde.org/docs/plasma/kwin/api/), distinguish the outer frame `frameGeometry` from the client area `clientGeometry`. Verify the origin and scale before converting coordinates. Where available, Mutter’s [`get_client_content_rect()`](https://mutter.gnome.org/meta/method.Window.get_client_content_rect.html) identifies the reference rectangle for AT-SPI.
* [`NotifyPointerMotionAbsolute`](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) takes coordinates relative to the specified stream. Its logical size may differ from the frame size. [ScreenCast](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html) offers `position` only for monitor streams, where it is optional. For EIS, `mapping_id`, when available, links a stream to a device region.

Prefer an action exposed by the element. If a click is the only option, recheck the target window, focus, geometry, and stream mapping. Skip the click if the coordinate conversion is ambiguous.

**Data minimization.** Roles, states, and short labels usually suffice for search. Field contents, full titles, and frames may disclose personal information. Request them separately and keep them out of diagnostic logs. For fields with the [`ATSPI_ROLE_PASSWORD_TEXT`](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/enum.Role.html) role, exclude value reads and prevent events from forwarding the contents.
