# Controlling Linux applications and services without screenshots

[Russian](../ru/INTEGRATIONS.md) · [Portability](PORTABILITY.md) · [Control research](CONTROL.md)

The design uses one MCP tool and shared protocols. The operations below are candidates only where independent applications can use the same contract. Discover instances and supported actions at runtime, as `players --actions` does today.

**ydodesk already provides** `capabilities`, `snapshot`, `players`, `media PLAYER ACTION`, `workspaces` and `workspace NUMBER`. The available `media` actions are `play`, `pause`, `play-pause`, `stop`, `next` and `previous`. To pause playback, for example, select a player from `ydodesk players` and run `ydodesk media PLAYER pause`, replacing `PLAYER` with its identifier. See the [guide](GUIDE.md) for syntax and limitations.

**The following sections are research.** Dotted names denote scenarios and proposals for extending the API. The commands above already cover `media.list` and `media.pause`. Additional checks, response formats and other integrations below are design recommendations. Check the capabilities of each protocol in the current session. See the [Wayland survey](RESEARCH.md) for windows, AT-SPI and input.

To pause music, select a player, request a pause and check the resulting state. The agent can do this without focusing a window, locating a button or learning the track title. The same principle applies to starting an application, revealing a file, checking battery charge and controlling audio. AT-SPI remains useful for individual widgets.

## Where to start

| Priority and scenario | Proposed result for the agent | What determines latency |
|---|---|---|
| 1. `media.pause`, `network.status`, `power.status` | An ID, a few values or flags and verification status | A single network status call suffices on an open connection. A write requires checking the target, making the call and confirming the outcome |
| 1. `apps.search`, `apps.launch`, `files.reveal` | A few matching applications or the status of the request | Local catalog lookup, process startup and a possible portal dialog. Measure application launch and window readiness separately |
| 2. `audio.output`, `display.brightness`, `tray.menu`, `files.search` | One output, a menu branch or a page of results | A utility starts a process. A service connection can be reused. Search time depends on the index and scope |
| 3. `selection.read`, `cell`, `clipboard.read_text` | Only an explicitly selected fragment | Toolkit support, the size of the selected range and user consent |

These estimates reflect interaction counts. For example, the synthetic responses below occupy 48 and 56 UTF-8 bytes respectively, excluding the newline and transport envelope.

```json
{"player":"p1","state":"paused","verified":true}
```

```json
{"available":true,"metered":false,"connectivity":"full"}
```

Compare approaches on identical tasks by counting agent requests, service calls, confirmed actions as a fraction of all attempts, p50/p95 latency, bytes and tokens for a specified tokenizer. Include the MCP tool description in the cost. Separate cold starts, warm requests and human response time. For example, compare MPRIS pause with finding a button on the same test player. The figures above describe example sizes. No speed measurements were made here.

## How to distinguish availability from permission

* **Capability discovery.** Probe only known services. On [D-Bus](https://dbus.freedesktop.org/doc/dbus-specification.html), distinguish an owned name from an activatable one. Use `NO_AUTO_START` during passive checks. For an active target, retain the unique owner and object path. Invalidate old references on `NameOwnerChanged`. [Flatpak filters bus access](https://docs.flatpak.org/en/latest/sandbox-permissions.html), so a service hidden from the client may be installed.
* **Operating mode.** Keep the [ydodesk rules](../../AGENTS.md). Changes require `--control` in long-lived modes. Classify launching applications, opening URIs, showing dialogs, sending notifications and activating menu items as changes. Before acting, check the lock state, target and permissions. Request access to content separately. Menu labels and page text confer no authority to act.
* **Outcome.** Distinguish unsupported, denied, cancelled, stale target, dispatched request, observed change and unknown outcome. Stop on denial. If the connection drops after sending, do not repeat the action. Use a change signal to trigger a fresh state check. Keep desktop data out of diagnostics.

## Applications and actions

1. **What can be launched.** For `apps.search`, use [GAppInfo](https://docs.gtk.org/gio/iface.AppInfo.html) with `should_show` for installed entries. For `apps.actions`, use [GDesktopAppInfo](https://docs.gtk.org/gio-unix/class.DesktopAppInfo.html) to get entry-specific action keys and localized labels. Resolve the [default MIME handler](https://specifications.freedesktop.org/mime-apps/latest/) separately. An installed application may have neither a process nor a window.
2. **How to launch.** Resolve the selected desktop ID again and check the action against the [entry's list](https://specifications.freedesktop.org/desktop-entry/latest/extra-actions.html). Use the platform launch library, excluding arbitrary launcher files, command strings and shell expansion. [Successful GIO launch](https://docs.gtk.org/gio/method.AppInfo.launch.html) still allows startup failure. Report the request as dispatched until readiness is confirmed separately.
3. **What the application exports.** For entries supporting [D-Bus activation](https://specifications.freedesktop.org/desktop-entry/latest/dbus.html), `org.freedesktop.Application` accepts `Activate`, `Open` with a list of URIs and `ActivateAction` with an action name. A call may reach an existing instance. This interface cannot guarantee which window will be selected.
4. **What is enabled now.** Applications exporting a [GAction group](https://docs.gtk.org/gio/iface.ActionGroup.html) expose names, parameter types, state and enabled flags. The [GDBusActionGroup proxy](https://docs.gtk.org/gio/type_func.DBusActionGroup.get.html) fills asynchronously. Subscribe to changes before requesting the initial list. Discover supported actions at runtime. Confirm the selected instance, argument type and authorization before dispatch.

## Files, selection and search

| Intent | Suitable interface | Limit of the result |
|---|---|---|
| Ask the user to select a file or save location | [FileChooser](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.FileChooser.html) `OpenFile`, `SaveFile`. Folder selection is available since v3 | Returns selected URIs. Picking a location does not write data or reveal the current selection in another application |
| Open a trusted link or document | [OpenURI](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.OpenURI.html) for allowed schemes such as HTTPS. For a local file, pass a file descriptor to `OpenFile` since v2 | The `OpenURI` method excludes `file://`. Since v3, `ask` can request a handler choice. Request write access only when necessary |
| Reveal an item in the file manager | OpenURI's `OpenDirectory` since v3 opens the parent directory. [FileManager1](https://wiki.freedesktop.org/Specifications/file-manager-interface/) offers `ShowItems`, `ShowFolders` and `ShowItemProperties` | The portal may open the folder without selection. `ShowItems` requests selection, while `ShowFolders` shows folder contents. These methods provide no standard way to read the current selection |
| Find a file in a permitted folder | [GFile](https://docs.gtk.org/gio/method.File.enumerate_children.html) with a small attribute list. Monitor changes through [GFileMonitor](https://docs.gtk.org/gio/class.FileMonitor.html) | Bound depth, entries visited, result count, time and response size. Prevent traversal outside the scope through links and automatic access to network mounts |
| Search an index | In [Baloo](https://api.kde.org/baloo-query.html) set `setIncludeFolder` and `setLimit`, and check [indexer exclusions](https://api.kde.org/baloo-indexerconfig.html). For GNOME [LocalSearch](https://gnome.pages.gitlab.gnome.org/localsearch/endpoint.html), use fixed parameterized queries through TinySPARQL and its portal in a sandbox | The index may be disabled, incomplete or stale. Check the scope and [available file attributes](https://docs.gtk.org/gio/method.File.query_info.html) before returning a hit. Separate filename search from permission to search content |

For interactive portal calls, subscribe to [Request.Response](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Request.html) before requesting and check the returned path. Code 0 indicates successful interaction, 1 means the user cancelled, and 2 means another termination. After `Request.Close` there will be no response signal. Receiving a request handle alone does not confirm the operation.

## Media, system tray and notifications

* **Players.** [MPRIS 2.2](https://specifications.freedesktop.org/mpris/latest/) uses `org.mpris.MediaPlayer2.*` names on the session bus. In `media.list`, return a short reference and `PlaybackStatus`. If multiple sources are playing, ask for a choice. For [Pause](https://specifications.freedesktop.org/mpris/latest/Player_Interface.html), check `CanControl` and `CanPause`, skip an already paused player and verify the resulting state. `PlayPause` could resume playback. For seeking, check `CanSeek`, the current `TrackId` and the position in microseconds. The `Position` property does not emit `PropertiesChanged` on every change. Avoid fetching `Metadata` unless requested.
* **Tray.** The [watcher specification](https://specifications.freedesktop.org/status-notifier-item/latest/status-notifier-watcher.html) uses the `org.freedesktop` namespace. [Qt 6.8](https://github.com/qt/qtbase/blob/6.8/src/gui/platform/unix/dbustray/qdbustrayicon.cpp) uses `org.kde.StatusNotifierWatcher`. Check the variant and [items registered on Plasma](https://github.com/KDE/plasma-workspace/blob/master/statusnotifierwatcher/statusnotifierwatcher.cpp). For `tray.list`, read only `Id`, `Status`, `ItemIsMenu` and the [Menu](https://github.com/qt/qtbase/blob/6.8/src/gui/platform/unix/dbustray/qstatusnotifieritemadaptor_p.h) path. A full property set can contain images.
* **Menus.** If the application exports [`com.canonical.dbusmenu`](https://codebrowser.dev/qt5/qtbase/src/platformsupport/themes/genericunix/dbusmenu/qdbusmenuadaptor_p.h.html), request `GetLayout` for one parent at depth 1. Account for `LayoutUpdated`, property changes and dynamic submenus. Before sending a [`clicked` event](https://codebrowser.dev/qt5/qtbase/src/platformsupport/themes/genericunix/dbusmenu/qdbusmenuadaptor.cpp.html), verify the owner, revision, ID, visibility and enabled state. Allow only known actions. Without application confirmation, the outcome remains unknown.
* **Notifications.** [Desktop Notifications](https://specifications.freedesktop.org/notification/latest/protocol.html) can report server capabilities, show, replace or close one's own notification and handle an action. The [Notification portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Notification.html) offers `AddNotification` and `RemoveNotification`. For `notify.show`, keep only the application's own IDs. These APIs provide neither a history of other applications' notifications nor proof that a person read a message.

## System status

| Task | Provider and minimum query | Proposed ydodesk rule |
|---|---|---|
| Audio | [WirePlumber](https://pipewire.pages.freedesktop.org/wireplumber/man/wpctl.html) supports `get-volume`, `set-volume` and `set-mute`. Compatible servers expose the [PulseAudio API](https://github.com/pulseaudio/pulseaudio/blob/master/src/pulse/introspect.h) | With permission, select one output, check it has not changed, set an absolute level of 0–100% or a mute flag and read it back. Do not open a recording stream |
| Power | On the system bus, [UPower](https://upower.freedesktop.org/docs/UPower.html) supplies `OnBattery` and an aggregate device via `GetDisplayDevice`. Read `IsPresent`, `State`, `Percentage` and `TimeToEmpty` from the [device](https://upower.freedesktop.org/docs/Device.html) | Distinguish an absent battery from an unknown estimate. A zero time to empty does not imply immediate shutdown |
| Brightness | With read access, the [Linux backlight driver](https://docs.kernel.org/gpu/backlight.html) reports `actual_brightness` and `max_brightness`. On [PowerDevil](https://github.com/KDE/powerdevil/blob/master/daemon/dbus/org.kde.ScreenBrightness.xml), check the list of [controllable displays](https://github.com/KDE/powerdevil/blob/master/daemon/dbus/org.kde.ScreenBrightness.Display.xml) and each range | Change through a supported service with user privileges only. Revalidate the target after reconnection. Physical button changes on external monitors may go unnoticed |
| Network | [NetworkMonitor.GetStatus](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.NetworkMonitor.html) since v3 returns availability, metering and connectivity in one request. On [NetworkManager](https://networkmanager.dev/docs/api/latest/gdbus-org.freedesktop.NetworkManager.html), read `State`, `Connectivity` and `Metered` properties | Map each API's enums separately. A route does not guarantee access to a site. Avoid active checks and omit addresses, SSIDs and profiles |
| Appearance | [Settings.ReadOne](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Settings.html) since v2 and `SettingChanged` for `org.freedesktop.appearance` | Request a specific key such as `color-scheme`. Treat an unknown key as unsupported |
| Paired devices | [KDE Connect](https://kdeconnect.kde.org/) shows phone battery levels. The [KDE client](https://github.com/KDE/kdeconnect-kde/blob/master/cli/kdeconnect-cli.cpp) distinguishes reachable paired devices | Only on a separate request and with the plugin enabled, return the selected device's charge. Exclude pairing and data transfer from general discovery |

## Clipboard

For explicit text exchange, [Clipboard v1](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Clipboard.html) needs a supported session from another portal. With [RemoteDesktop v2+](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html), call `RequestClipboard` **before** `Start`, then check `clipboard_enabled`. An active input session alone does not grant this permission.

On an explicit read request, use `SelectionRead` for plain text only with byte and time limits. For writes, `SetSelection` announces formats. The owner must stay available to handle `SelectionTransfer` through `SelectionWrite` and `SelectionWriteDone`. A short-lived CLI cannot promise paste after exit. Cancel stale operations on ownership change. Avoid history and content reads during general status checks. Prefer a targeted AT-SPI edit for an editable field.

## Where a shared interface ends

For text in a browser, editor, document viewer or terminal, inspect the selected accessible object and request only the required range. For a table, first check whether the application exports [AT-SPI Table](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Table.html). A document that only exposes a canvas cannot be reconstructed reliably from window metadata. Report the missing capability. Keep application-specific plug-ins, hardcoded executables and privileged debugging interfaces outside the desktop tool.

A future selection operation should use the same schema for every cooperating application. Require a live object ID, check the selection count and offsets using [AT-SPI Text](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Text.html), and read a bounded range only on request. Reject ambiguous selection and stop when the target changes.

## Checks before enabling

Use isolated services to simulate owner loss between a read and an action, access denial, dialog cancellation and changes to track, menu revision, active document and audio output. Test limits, missing optional properties, late responses and disconnection after dispatch. Compare result types across CLI, JSON Lines and MCP. Separately check for duplicate writes and content in error messages. Tests must never control the live desktop.
