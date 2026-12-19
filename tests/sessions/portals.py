"""Opt-in real portal lab for a fresh virtual desktop. See docs/en/PORTAL_TESTS.md."""

import json
import os
import re
from pathlib import Path
import select
import shutil
import subprocess as sp
import sys
import tempfile
import time

from PIL import Image

desktops = {"kde": "KDE", "gnome": "GNOME", "sway": "sway"}
if (
    len(sys.argv) != 4
    or sys.argv[1] not in desktops
    or sys.argv[3] != "--approve-test-dialogs"
    or not __debug__
    or os.getuid() == 0
):
    sys.exit("Run unprivileged: portals.py kde|gnome|sway /path/to/ydodesk --approve-test-dialogs")
wm = sys.argv[1]
tool = str(Path(sys.argv[2]).resolve(strict=True))
if wm != "kde" and not Path("/run/.containerenv").is_file():
    sys.exit("GNOME and Sway tests require a disposable Podman container.")
procs = []


def run(*a, timeout=10):
    return sp.check_output(a, text=True, timeout=timeout)


def yd(*a):
    return json.loads(run(tool, *a))


def start(*a, **kw):
    p = sp.Popen(a, **kw)
    procs.append(p)
    return p


def wait(check, seconds=10):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        v = check()
        if v:
            return v
        time.sleep(0.15)
    raise RuntimeError("wait timeout")


def helper(name):
    for d in ["/usr/libexec", "/usr/lib/at-spi2-core", "/usr/lib/xdg-desktop-portal", "/usr/lib"]:
        file = Path(d) / name
        if file.is_file():
            return str(file)
    raise RuntimeError(name)


def launch():
    (home / "Pictures").mkdir()
    (home / "Pictures" / "Screenshots").mkdir()
    start("pipewire")
    if wm == "kde":
        start(
            "kwin_wayland",
            "--virtual",
            "--no-global-shortcuts",
            "--no-kactivities",
            "--socket",
            "wayland-0",
        )
    if wm == "gnome":
        run("gsettings", "set", "org.gnome.shell", "enabled-extensions", "['ydodesk@local']")
        run("gsettings", "set", "org.gnome.desktop.interface", "toolkit-accessibility", "true")
        run("gsettings", "set", "org.gnome.desktop.interface", "enable-animations", "false")
        start("gnome-shell", "--headless", "--wayland", "--no-x11", "--virtual-monitor", "1024x768")
    if wm == "sway":
        assert not any(shutil.which(exe) for exe in ("kwin_wayland", "gnome-shell"))
        start("sway", "-c", "/dev/null")
        wait(lambda: list(home.glob("sway-ipc*.sock")))
        os.environ["SWAYSOCK"] = str(next(home.glob("sway-ipc*.sock")))
        os.environ["WAYLAND_DISPLAY"] = wait(
            lambda: next((s.name for s in home.glob("wayland-*") if s.is_socket()), None)
        )
        run("dbus-update-activation-environment", "WAYLAND_DISPLAY", "SWAYSOCK")
        os.environ["YDODESK_LOCKER"] = "swaylock"
        start(tool, "swaylock-service")
        os.environ["YDODESK_INPUT"] = "wayland"
        start(helper("xdg-desktop-portal-wlr"), "-l", "ERROR")
    wait(lambda: (home / os.environ["WAYLAND_DISPLAY"]).is_socket())
    start(helper("at-spi-bus-launcher"), "--launch-immediately", "--a11y=1")
    time.sleep(0.6)
    start(helper("at-spi2-registryd"))
    if wm == "kde":
        start(helper("xdg-desktop-portal-kde"))
    if wm == "gnome":
        time.sleep(2)
        start(helper("xdg-desktop-portal-gnome"))
    time.sleep(1)
    if wm == "sway":
        start(helper("xdg-desktop-portal"), "--replace")
    elif "org.freedesktop.portal.Desktop " not in run("busctl", "--user", "list", "--acquired"):
        start(helper("xdg-desktop-portal"))
    time.sleep(2)


def client_connected(pid):
    lines = run("busctl", "--user", "list", "--unique", "--no-pager", "--no-legend").splitlines()
    return any(s.split()[1] == str(pid) for s in lines)


def test_dialog(command):
    """Only on the private bus. Never select a persistent grant."""
    name = "xdg-desktop-portal-" + wm
    pids = [str(a["pid"]) for a in yd("apps")["items"] if a["name"] == name]
    if not pids:
        return
    (pid,) = pids
    objects = yd("find", pid, "--limit", "50", "--state", "showing")["items"]
    names = {c["name"] for c in objects}
    if wm == "gnome" and command == "input-session" and "Remote Desktop" in names:
        (share,) = [c for c in objects if c["name"] == "Share" and c["role"] == "button"]
        if "sensitive" in share["states"]:
            control = share
        else:
            (control,) = [
                c
                for c in objects
                if c["name"] == "Allow Remote Interaction"
                and c["role"] == "check box"
                and c["actions"]
                and "checked" not in c["states"]
            ]
        assert yd("act", control["id"], control["actions"][0])["accepted"]
        time.sleep(0.6)
    if wm == "kde":
        title = {"input-session": "Remote Control Requested", "screenshot": "Screenshot Requested"}[
            command
        ]
        if title not in names:
            return
        assert not any(
            c["role"] == "check box"
            and "asking next time" in c["name"]
            and "checked" in c["states"]
            for c in objects
        )
        for label in ("Allow", "Take Screenshot"):
            matches = [
                c
                for c in objects
                if c["role"] == "button" and c["name"] == label and "enabled" in c["states"]
            ]
            if matches:
                (control,) = matches
                assert yd("act", control["id"], "Press")["accepted"]
                time.sleep(0.5)
                break


def request(cmd, **options):
    print(json.dumps({"cmd": cmd, **options}), file=batch.stdin, flush=True)
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        if select.select([batch.stdout], [], [], 0.3)[0]:
            data = json.loads(batch.stdout.readline())
            assert "error" not in data, (cmd, data)
            return data
        if wm != "sway" and (
            cmd == "screenshot" or (cmd == "input-session" and options["devices"] != "close")
        ):
            assert client_connected(batch.pid)
            test_dialog(cmd)
    raise RuntimeError("portal timeout: " + cmd)


def calculate(mode):
    app = start("kcalc")
    pid = str(app.pid)
    windows = wait(lambda: yd("window-search", "--pid", pid)["items"])
    (window,) = windows
    wid = window["id"]
    assert yd("window", wid, "fullscreen")["verified"]
    time.sleep(0.5)
    (field,) = yd(
        "find", pid, "--role", "text", "--state", "editable", "--timeout-ms", "2000", "--compact"
    )["items"]
    display = field["id"]
    assert yd("read", display)["text"] == ""
    assert yd("window", wid, "focus")["verified"]
    time.sleep(0.6)
    if wm == "gnome":
        assert yd("focus", display)["accepted"]
    if mode == "mouse":
        args = ("find", pid, "--role", "button", "--state", "showing", "--limit", "50")
        full = run(tool, *args)
        compact = run(tool, *args, "--compact")
        buttons = yd(*args, "--compact", "--bounds")["items"]
        assert [x["id"] for x in json.loads(full)["items"]] == [
            x["id"] for x in json.loads(compact)["items"]
        ]
        print(
            "Button search",
            len(buttons),
            "full bytes",
            len(full.encode()),
            "compact bytes",
            len(compact.encode()),
        )
    for name, key, expected in zip(
        ("Two", "Add", "Three", "Equals"), ("2", "plus", "3", "enter"), ("2", "2+", "2+3", "5")
    ):
        (target,) = yd("window-search", "--pid", pid)["items"]
        assert target["id"] == wid and target["active"] and target["fullscreen"]
        if mode == "mouse":
            # The lab has a single, unscaled output and a fullscreen surface.
            geom = target["geometry"]
            assert geom["x"] == geom["y"] == 0 and geom == target["screen"]
            (button,) = [b for b in buttons if b["name"] == name]
            x, y, w, h = button["window_rect"]
            x += w // 2
            y += h // 2
            assert 0 < x < geom["width"] and 0 < y < geom["height"]
            move = request("move", absolute=True, dx=x, dy=y)
            assert move["verified"] == (wm != "sway")
            time.sleep(0.15)
            assert request("click", button="left")["sent"]
        else:
            assert request("key", chord=key)["sent"]
        assert yd("wait", display, "--text", expected, "--timeout-ms", "2000")["matched"]
        result = yd("read", display)
        assert not result["truncated"] and result["text"] == expected, result
        print("RESULT", mode, expected, flush=True)
    return app


def capture():
    before = time.time()
    if wm == "kde":
        img = request("screenshot")
    else:
        # Keep the original grant open to operate the virtual selection UI.
        cap = start(tool, "screenshot", stdout=sp.PIPE, text=True)
        time.sleep(1.4)
        assert cap.poll() is None and client_connected(cap.pid)
        if wm == "gnome":
            request("key", chord="c")  # Full screen in the GNOME 48 capture UI.
            request("key", chord="enter")
        else:
            run("pgrep", "-x", "slurp")
            request("move", dx=8, dy=8, absolute=True)
            # slurp includes both endpoints in the selected rectangle.
            request("drag", dx=807, dy=607, absolute=True)
        img = json.loads(cap.communicate(timeout=10)[0])
        assert cap.returncode == 0, img
    path = Path(img["path"]).resolve()
    assert path.is_relative_to(home) or (wm == "sway" and path == Path("/tmp/out.png"))
    assert path.stat().st_mtime >= before - 1
    with Image.open(path) as shot:
        assert shot.format == "PNG" and min(shot.size) > 100
        if wm == "gnome":
            assert shot.size == (1024, 768)
        if wm == "sway":
            assert shot.size == (800, 600), shot.size
        assert any(lo != hi for lo, hi in shot.convert("RGB").getextrema())
        print("SHOT", shot.size, flush=True)


def native_probe():
    with tempfile.TemporaryFile() as output:
        client = start("stdbuf", "-oL", "wev", stdout=output)
        time.sleep(0.6)
        (window,) = yd("window-search", "--pid", str(client.pid))["items"]
        assert yd("window", window["id"], "fullscreen")["verified"]
        time.sleep(0.3)
        assert yd("move", "103", "207", "--absolute")["backend"] == "wayland"
        time.sleep(0.1)
        request("move", dx=10, dy=-4)
        time.sleep(0.1)
        request("move", absolute=True, dx=703, dy=411)
        time.sleep(0.1)
        request("scroll", steps=2)
        request("key", chord="ctrl+a")
        request("type", value="Ж!")
        time.sleep(0.3)
        client.terminate()
        client.wait(3)
        output.seek(0)
        events = output.read().decode()
        moves = re.findall(r"motion: .*?x, y: ([\d.]+), ([\d.]+)", events)
        pixels = [(int(float(x)), int(float(y))) for x, y in moves]
        assert pixels[-3:] == [(103, 207), (113, 203), (703, 411)], pixels
        assert all(
            s in events
            for s in ("discrete: 2", "00000004: Control", "sym: a ", "utf8: 'Ж'", "utf8: '!'")
        )
        print("CHECK wev", moves[-3:], "scroll, Ctrl+A, Unicode", flush=True)


def test():
    global batch
    launch()
    status = yd("status")
    print("STATUS", status, flush=True)
    assert status["locked"] is False and status["portal_versions"]["screenshot"]
    if wm == "sway":
        assert not status["portal_versions"]["remote_desktop"]
        advertised = yd("outputs")["wayland_input"]
        assert all(advertised[k] for k in ("virtual_pointer", "virtual_keyboard", "xdg_output"))
        print("CHECK protocols", advertised, flush=True)
    else:
        assert status["portal_device_mask"] & 3 == 3
    batch = start(tool, "batch", "--control", stdin=sp.PIPE, stdout=sp.PIPE, text=True)
    grant = request("input-session", devices="both")
    assert grant["open"] and grant["granted"] & 3 == 3
    if wm == "sway":
        assert grant["backend"] == "wayland"
        native_probe()
    if wm == "gnome":
        # Bring up Mutter's virtual input devices before the Qt client connects.
        request("move", dx=8, dy=8)
        request("key", chord="esc")
        time.sleep(1)
    first = calculate("mouse")
    first.terminate()
    first.wait(3)
    calculate("keyboard")
    capture()
    assert request("input-session", devices="close")["open"] is False
    if wm == "sway":
        assert yd("swaylock")["locked"]
        assert yd("status")["locked"] is True
        for args in (("key", "2"), ("click", "left"), ("screenshot",)):
            blocked = sp.run([tool, *args], capture_output=True, timeout=4)
            assert blocked.returncode == 1 and json.loads(blocked.stdout)["error"] == "locked"
        print("CHECK swaylock confirmed, keyboard, mouse and capture blocked", flush=True)
    print("PASS", wm, flush=True)


with tempfile.TemporaryDirectory(prefix="ydodesk-portals-", dir="/tmp") as tmp:
    home = Path(tmp)
    os.chdir(home)
    os.environ.clear()
    os.environ.update(
        PATH="/usr/local/bin:/usr/bin:/bin",
        XDG_CURRENT_DESKTOP=desktops[wm],
        HOME=tmp,
        XDG_RUNTIME_DIR=tmp,
        XDG_SESSION_TYPE="wayland",
        LANG="C.UTF-8",
        LC_ALL="C.UTF-8",
        QT_LINUX_ACCESSIBILITY_ALWAYS_ON="1",
        QT_QPA_PLATFORM="wayland",
        GDK_BACKEND="wayland",
        LIBGL_ALWAYS_SOFTWARE="1",
        NO_AT_BRIDGE="0",
        XDG_SESSION_DESKTOP=wm,
        DBUS_SYSTEM_BUS_ADDRESS="unix:path=" + tmp + "/private-only",
        WAYLAND_DISPLAY="wayland-0",
        WLR_BACKENDS="headless",
        WLR_LIBINPUT_NO_DEVICES="1",
        WLR_RENDERER="pixman",
    )
    if wm == "kde":
        os.environ["KDE_SESSION_VERSION"] = "6"
    else:
        os.environ["DBUS_SYSTEM_BUS_ADDRESS"] = "unix:path=/run/dbus/system_bus_socket"
    try:
        # Create our own bus every time. Never use an inherited session address.
        bus = start(
            "dbus-daemon", "--session", "--nofork", "--print-address=1", stdout=sp.PIPE, text=True
        )
        addr = bus.stdout.readline().strip()
        assert addr.startswith("unix:")
        os.environ["DBUS_SESSION_BUS_ADDRESS"] = addr
        test()
    finally:
        for proc in reversed(procs):
            if proc.poll() is None:
                proc.terminate()
        for proc in procs:
            try:
                proc.wait(2)
            except sp.TimeoutExpired:
                proc.kill()
                proc.wait()
        os.chdir("/tmp")
