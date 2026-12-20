# Linux desktop automation tools and MCP servers

[ScreenCast](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html) supports a reusable monitor selection. [Extended Window Manager Hints](https://specifications.freedesktop.org/wm/latest-single/) provides a common protocol for X11 window managers. See [implemented adapters](BACKENDS.md).

[Playwright locators](https://playwright.dev/docs/locators) inspired strict role and name matching. ydodesk resolves an AT-SPI ID immediately. Repeat the lookup after a rebuild of the interface. [Boa](https://docs.rs/boa_engine/0.22.0/boa_engine/) evaluates synchronous expressions in a separate process with a [seccompiler](https://docs.rs/seccompiler/0.5.0/seccompiler/) syscall filter. [RemoteDesktop v2](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) can restore an authorized device set at the portal's discretion.

The [Playwright CLI skill](https://github.com/microsoft/playwright-cli/blob/main/skills/playwright-cli/SKILL.md) and [code guide](https://github.com/microsoft/playwright-cli/blob/main/skills/playwright-cli/references/running-code.md) informed the quick start and separate recipes. ydodesk shows JS immediately. Its sandbox is synchronous and scoped to one PID. Window transitions use transaction.

[Русский](../ru/ALTERNATIVES.md) · [Guide](GUIDE.md) · [Window controls](WINDOWS.md) · [Input and image search](AUTOMATION.md)

**Use `find --timeout-ms` when a dialog has no ID yet.** Once it appears, use `wait ID` to verify its state. If only one value matters, `cell` can skip a large accessibility tree.

This comparison is based on upstream code and documentation. It compares techniques and makes no performance ranking. The [portal lab](PORTAL_TESTS.md) tests ydodesk itself.

## What other tools do

| Project | Useful technique | Constraint for ydodesk |
|---|---|---|
| MCP · [linux-desktop-mcp](https://github.com/lotnikov/linux-desktop-mcp#tools) | Short references such as `e1`, subtree searches and direct access to cells or rectangular table regions | References expire with the widget or server process. A large grid can exhaust a tree walk before the desired row |
| MCP · [kwin-mcp](https://github.com/isac322/kwin-mcp) | `wait_for_element` polls by query and expected states. A virtual KWin session isolates graphical tests | Its input path relies on a private KWin interface. The wait pattern is portable wherever applications expose AT-SPI |
| MCP · [wayland-mcp](https://github.com/alex-oleshkevich/wayland-mcp) | `doctor` checks support without prompting. A `shot_id` ties pixel coordinates to a capture and lets the server reject a changed layout | The ID expires across separate CLI calls. Even a valid layout cannot prove that the same widget still occupies a point |
| Python · [dogtail](https://github.com/vhumpa/dogtail/blob/master/dogtail/tree.py) | A descendant search can combine role, name and associated label. Ancestor queries add context | Labels depend on the toolkit and locale. Require a unique match within the chosen scope |
| CLI · [kdotool](https://github.com/jinliu/kdotool) | Window queries produce a stack for subsequent KWin commands | Several windows can match. Keep compositor IDs separate from widget references |
| CLI · [wdotool](https://github.com/cushycush/wdotool/blob/main/README.md) | Uses portal-backed libei input alongside separate window adapters. Also supports Wayland virtual input protocols | Input follows focus. A successful window lookup cannot guarantee where the next key will land |
| CLI · [wtype](https://github.com/atx/wtype/blob/master/main.c) | Checks the Wayland registry for `zwp_virtual_keyboard_manager_v1` before typing | Support depends on what the compositor advertises to the client |
| Rust · [RustAutoGUI](https://github.com/DavorMar/rustautogui/blob/main/README.md) | Limits template matching to a region and offers segmented and FFT search | Its Linux backend uses X11. Reuse the search strategy only with explicit capture permission and a verified coordinate mapping |

## What changed in ydodesk

The optional KWin provider uses [ScreenShot2 CaptureArea](https://github.com/KDE/kwin/blob/master/src/plugins/screenshot/screenshotdbusinterface2.cpp) and validates [QImage formats](https://doc.qt.io/qt-6/qimage.html#Format-enum) before decoding. It requests a logical rectangle directly and leaves authorization to the compositor. See [session setup](SESSIONS.md#kwin-screenshot2). Playback waits use [MPRIS PlaybackStatus](https://specifications.freedesktop.org/mpris/latest/Player_Interface.html#Property:PlaybackStatus) on the same player owner.

`client-map` pairs [AT-SPI extents](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/method.Component.get_extents.html) with the client rectangle from [KWin](https://github.com/KDE/kwin/blob/master/src/window.h), [Mutter](https://mutter.gnome.org/meta/class.Window.html) where conversion is available, or [Sway IPC](https://github.com/swaywm/sway/blob/master/sway/sway-ipc.7.scd). [Session examples](SESSIONS.md) cover automatic input and the isolated drawing test.

1. **Wait for the target.** Following kwin-mcp, `find PID --timeout-ms 1500` observes an existing application for a new element. The root must remain the same. Each attempt has the normal traversal limits. Check for multiple matches, skipped nodes and truncation. A new dialog can be a sibling of the old window, so search the application in that case.
2. **Read less.** Inspired by linux-desktop-mcp, `cell TABLE_ID 99 2` uses [AT-SPI Table](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/method.Table.get_accessible_at.html) to resolve row 100, column 3 directly. `find --compact` omits extra interface lookups. Add `--bounds` to fetch available rectangles for several controls at once. Full IDs still work across CLI calls.
3. **Separate discovery, consent and effect.** Like wayland-mcp's diagnostics, `status` checks portal versions without opening an input session. Borrowing the separation of input and window control from wdotool, `input-session both` lets a controlled client negotiate before it focuses a target. Verify the effect in the application via AT-SPI.

4. **Compact trees.** [Playwright snapshots](https://playwright.dev/docs/aria-snapshots) inspired a role-based view. [Session commands](SESSIONS.md) add short references, deltas and local scripts. [AT-SPI subscriptions](https://docs.rs/atspi-connection/latest/atspi_connection/struct.AccessibilityConnection.html) wake observers. Application discovery follows [Desktop Entry](https://specifications.freedesktop.org/desktop-entry/latest/).

## Remaining trade-offs

Short aliases require a bounded cache and revalidation across requests. Full IDs preserve independent CLI use. A screenshot reference cannot guarantee that the widget at a point has stayed the same. We keep image matching opt-in. The [RemoteDesktop protocol](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) distinguishes advertised devices from grants. Version 2 offers EIS. A client that connects to EIS must use it for all subsequent input in that session. ydodesk uses the [Notify methods](RESEARCH.md) and never mixes these paths.

## Native input and prepared templates

[rdotool](https://codeberg.org/413x1nkp/rdotool/src/branch/main/src/main.rs) delegates to [Enigo with Wayland enabled](https://codeberg.org/413x1nkp/rdotool/src/branch/main/Cargo.toml). Its source flags absolute motion issues on Hyprland. ydodesk accepts modifier aliases including lctrl, rctrl, meta and command. Keep one session for streamed commands and pair all press/release events in a gesture. [wtype](https://github.com/atx/wtype/blob/master/main.c) inspired the bounded printable XKB maps and optional delay. The compositor must advertise the protocol. Our virtual devices stay scoped to the authorized desktop. [Linux uinput](https://docs.kernel.org/input/uinput.html) creates system input devices and needs device access. ydodesk does not open it.

[RustAutoGUI's segmented matcher](https://github.com/DavorMar/rustautogui/blob/main/src/core/template_match/segmented_ncc.rs) prepares a template and filters candidates before detailed comparison. Its [Linux implementation](https://github.com/DavorMar/rustautogui/tree/main/src/core/screen/linux) uses X11. ydodesk keeps its native adapters and RGB score. Cached templates include the location of a high-contrast pixel relative to the first pixel. Exact search checks that pixel first. Approximate search tightens the error bound to the worst retained candidate in each row. Ties and the extra hit used for ambiguity detection remain intact. No additional capture is performed.

```sh
RAYON_NUM_THREADS=4 cargo test --release --locked --bin ydodesk scan_cost -- --ignored --nocapture
```

On a Fedora 44 x86_64 workstation, the [synthetic benchmark](../../src/vision/matching_tests.rs) took 26,656 µs before and 518 µs after (median of 11 scans with four Rayon workers). The 1280×720 black frame and 40×40 template each have one colored pixel near the bottom of the match. This favors early rejection. Results exclude capture, decoding and template preparation. Other images and thresholds can behave differently.
