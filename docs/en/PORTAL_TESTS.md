# Input and capture checks on virtual desktops

[Русский](../ru/PORTAL_TESTS.md) · [Guide](GUIDE.md) · [Runner](../../tests/sessions/portals.py)

**The keyboard and mouse each produced 5 in a fresh KCalc on all three systems.** The runner uses the built ydodesk CLI and a persistent controlled batch. Sway uses direct Wayland virtual devices. KDE and GNOME use [RemoteDesktop](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html). The runner checks `2`, `2+`, `2+3` and `5` via both `wait` and `read` on the editable AT-SPI Text object. It never uses an image to find buttons or read results. On KDE and GNOME a separate [Screenshot](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Screenshot.html) request must produce a fresh, decodable, nonuniform PNG. This checks still capture. Continuous ScreenCast streaming was outside this test.

| Session | Input and capture | Mouse / keyboard | PNG | Full / compact JSON bytes |
|---|---|---|---|---|
| Fedora 44, virtual KWin 6.8.4, KCalc 26.12.0 | xdg-desktop-portal 1.22.1, KDE 6.8.4 | 5 / 5 | 1024 × 768 | 4747 / 2327 |
| Debian 13, headless GNOME Shell 48.7, KCalc 25.04.0 | xdg-desktop-portal 1.20.3, GNOME 48.0 | 5 / 5 | 1024 × 768 | 4659 / 2283 |
| Debian 13, Sway 1.10.1 on headless wlroots 0.18.2, KCalc 25.04.0 | Wayland, wlr-screencopy v3 without portals | 5 / 5 | 1280 × 720 and 509 × 351 region | 4615 / 2261 |

**How to interpret these results.** KDE and GNOME advertised mask 7 and granted both requested bits. On Sway the runner requires both portal interfaces to be absent. The runner compared the same 22 IDs for `find PID --role button --state showing --limit 50` with and without `--compact`. It counted UTF-8 bytes including the newline. PID length can change the totals. The reduction of about 51% describes this response only.

**Isolation and access.** Run only as a regular user with trusted binaries. The explicit test flag allows the runner to operate the virtual portal dialogs, including via AT-SPI. The runner creates a private home, Wayland socket, runtime directory and D-Bus session. It clears inherited variables and checks the requesting process before dialog actions. These tests use real accessibility, lock and portal services. The [separate window tests](WINDOWS.md) use a lock fixture. Never point test clients at a live user session or install these portal configurations on the host.

- The KCalc test uses one unscaled output and a fullscreen window at the origin. It checks active PID, window ID and geometry before using centers from `find --compact --bounds`. KDE and GNOME verify absolute motion. On Sway, wev checks the logical pixels (103, 207) and (703, 411), a relative move, wheel events, Ctrl+A and Unicode input. These coordinates cannot be reused on another layout.
- GNOME uses the project's extension inside the container for window state and user mode when no saver reports lock state. It initializes virtual devices before starting Qt. The capture UI uses [GNOME 48 shortcuts](https://github.com/GNOME/gnome-shell/blob/gnome-48/js/ui/screenshot.js) for full screen and confirmation.
- Sway exposes [wlr-screencopy](https://wayland.app/protocols/wlr-screencopy-unstable-v1). The container excludes KWin, GNOME Shell, grim and slurp. The runner compares every regional pixel against the full frame crop, checks mode 0600 and matches a 32 × 32 template in memory without a new PNG. The wev client verifies absolute dragging. After swaylock confirms a lock, keyboard, mouse and capture must fail.
- After the KCalc check, the same Sway session adds a second virtual output. The first runs at 1280 × 720 and 125%, logically 1024 × 576 at (−1024, 64). The second runs at 1440 × 900 and 150%, logically 960 × 600 at (0, −32). The existing input session picks up the new layout. On each output fullscreen wev checks five points within 0.01 logical units of the pixel center, including a seam crossing. Then swaybg displays a test pattern. Three regional captures per output must match the corresponding full frame crops byte for byte. Negative checks cover a gap, ambiguous output selection and a rectangle beyond the edge. See [coordinate examples](AUTOMATION.md).

## Fedora KDE

From the repository root, install the normal build prerequisites, KWin, KCalc, AT-SPI, PipeWire, D-Bus, busctl, both the XDG and KDE portals, Python 3 and Pillow. Use the English test locale supplied by the runner.

```sh
cargo build --release --locked
python3 tests/sessions/portals.py kde target/release/ydodesk --approve-test-dialogs
```

## GNOME in rootless Podman

Use a fresh container with no host mounts, display or bus forwarding. Install the [musl target](PORTABILITY.md) first. Use a separate container for Sway. The GNOME configuration is [gnome-portals.conf](../../tests/sessions/gnome-portals.conf).

```sh
cargo build --release --locked --target x86_64-unknown-linux-musl
box="ydodesk-portals-$$"
podman run -d --name "$box" docker.io/library/debian:trixie-slim sleep 10800
podman exec "$box" apt-get update
podman exec -e DEBIAN_FRONTEND=noninteractive "$box" apt-get install -y --no-install-recommends \
  gnome-shell gnome-session-bin dbus-daemon dbus-x11 dbus-user-session \
  systemd systemd-sysv libpam-systemd libgl1-mesa-dri libglib2.0-bin \
  fonts-dejavu-core python3-pil at-spi2-core kcalc qt6-wayland pipewire wireplumber \
  xdg-desktop-portal xdg-desktop-portal-gnome xdg-desktop-portal-gtk \
  pkg-config cmake ninja-build g++ libsdbus-c++-dev libxkbcommon-dev libwayland-dev wayland-protocols
podman exec "$box" useradd -m tester
podman exec "$box" mkdir -p /run/dbus /etc/xdg/xdg-desktop-portal /usr/share/gnome-shell/extensions
podman exec "$box" dbus-uuidgen --ensure=/etc/machine-id
podman exec "$box" dbus-daemon --system --fork --nopidfile
podman exec -d "$box" /usr/lib/systemd/systemd-logind
podman cp target/x86_64-unknown-linux-musl/release/ydodesk "$box":/ydodesk
podman cp tests/sessions/portals.py "$box":/opt/portals.py
podman cp bridges/gnome/ydodesk@local "$box":/usr/share/gnome-shell/extensions/ydodesk@local
podman cp tests/sessions/gnome-portals.conf "$box":/etc/xdg/xdg-desktop-portal/
podman exec -u tester "$box" python3 /opt/portals.py gnome /ydodesk --approve-test-dialogs
```

## Standalone Sway in a fresh container

Use [musl](PORTABILITY.md) and rootless Podman. KCalc is only the test client. The compositor uses the headless backend with software rendering. No host socket or parent compositor is involved. If you also ran GNOME, remove that test container before reusing the variable.

```sh
cargo build --release --locked --target x86_64-unknown-linux-musl
box="ydodesk-sway-$$"
podman run -d --name "$box" docker.io/library/debian:trixie-slim sleep 5400
podman exec "$box" apt-get update
podman exec -e DEBIAN_FRONTEND=noninteractive "$box" apt-get install -y --no-install-recommends \
  sway swaylock dbus-daemon dbus-x11 dbus-system-bus-common systemd libgl1-mesa-dri \
  libglib2.0-bin fonts-dejavu-core python3-pil at-spi2-core kcalc qt6-wayland procps wev swaybg
podman exec "$box" useradd -m tester
podman exec "$box" mkdir -p /run/dbus
podman exec "$box" dbus-uuidgen --ensure=/etc/machine-id
podman exec "$box" dbus-daemon --system --fork --nopidfile
podman cp target/x86_64-unknown-linux-musl/release/ydodesk "$box":/ydodesk
podman cp tests/sessions/portals.py "$box":/opt/portals.py
podman exec -u tester "$box" python3 /opt/portals.py sway /ydodesk --approve-test-dialogs
```

## Results and cleanup

Check for `JS RESULT mouse 5` and `JS RESULT keyboard 5`. The JS worker reads the display using its AT-SPI ID. The separate element screenshot check on KDE and Sway resolves a button reference from `ui` and verifies crop dimensions and private file permissions. GNOME skips element cropping. With gst-launch-1.0, the KDE and GNOME labs also check two pixel samples from a single ScreenCast selection. Install PipeWire, WirePlumber and the GStreamer PipeWire, base and good plugins. The lab does not establish that a portal will restore grants across sessions.

Expect eight `RESULT` lines, one `SHOT` and a final `PASS` for each desktop. A prompt timeout can mean changed dialog labels or an unavailable backend. Check the private session logs, the active window and the accessibility tree. For portal capture failures check Pictures, PipeWire and the selected backend. A successful send alone cannot verify input. Do not retry a mutation after an uncertain outcome.

The temporary profile is removed on exit. The wlr backend can leave `/tmp/out.png` in the container. Discard the test container after inspection.

```sh
podman rm -f "$box"
```
