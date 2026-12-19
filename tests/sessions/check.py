"""Opt-in headless compositor test. Run in a disposable container as an unprivileged user."""
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time

HERE = Path(__file__).resolve()
MODE = sys.argv[1]
TOOL = str(Path(sys.argv[2]).resolve())


def lock_fixture():
    import dbus.service
    from dbus.mainloop.glib import DBusGMainLoop
    from gi.repository import GLib

    DBusGMainLoop(set_as_default=True)

    class Screen(dbus.service.Object):
        @dbus.service.method("org.freedesktop.ScreenSaver", in_signature="", out_signature="b")
        def GetActive(self):
            return False

    service = dbus.service.BusName("org.freedesktop.ScreenSaver", dbus.SessionBus())
    screen = Screen(service, "/ScreenSaver")
    GLib.MainLoop().run()
    return screen


def session():
    home = Path(os.environ["HOME"])
    assert home.name.startswith("ydodesk-test-")
    assert home == Path(os.environ["XDG_RUNTIME_DIR"])
    assert "WAYLAND_DISPLAY" not in os.environ
    os.environ["DBUS_SYSTEM_BUS_ADDRESS"] = os.environ["DBUS_SESSION_BUS_ADDRESS"]
    jobs = []

    def start(*args):
        jobs.append(sp.Popen(args, stdin=sp.DEVNULL))
        return jobs[-1]

    def run(*args):
        reply = sp.run([TOOL, *args], capture_output=True, timeout=9)
        data = json.loads(reply.stdout)
        print(*args, data, flush=True)
        if reply.returncode and args[0] == "window-geometry":
            run("window-search", "--id", args[1])
        assert reply.returncode == 0, (args, data)
        return data

    try:
        # Only the disposable container session has this stand-in for a screen saver.
        start(sys.executable, HERE, MODE, TOOL, "lock")
        if MODE == "gnome":
            start(sys.executable, "-m", "dbusmock", "--session", "-t", "logind")
            time.sleep(.5)
            for schema, key, value in [
                ("shell", "enabled-extensions", "['ydodesk@local']"),
                ("mutter", "dynamic-workspaces", "false"),
                ("desktop.wm.preferences", "num-workspaces", "3"),
            ]:
                sp.run(["gsettings", "set", "org.gnome." + schema, key, value], check=True)
            wm = start("gnome-shell", "--headless", "--wayland", "--no-x11", "--virtual-monitor", "1024x768")
        elif MODE == "labwc":
            wm = start("labwc", "-c", HERE.with_name("labwc.xml"))
        else:
            assert MODE == "sway"
            wm = start("sway", "-c", "/dev/null")
        for _ in range(100):
            sockets = [p for p in home.glob("wayland-*") if p.is_socket()]
            if sockets:
                break
            assert wm.poll() is None
            time.sleep(.1)
        assert len(sockets) == 1
        os.environ["WAYLAND_DISPLAY"] = sockets[0].name
        if MODE == "sway":
            os.environ["SWAYSOCK"] = str(next(home.glob("sway-ipc.*.sock")))
        time.sleep(3 if MODE == "gnome" else .4)
        # Allow pixel-exact size checks instead of rounding to terminal cell multiples.
        start("foot", "-o", "resize-by-cells=no", "--app-id=ydodesk-test", "--title=Isolated", "sleep", "60")
        for _ in range(50):
            items = run("toplevels")["items"]
            if items:
                break
            time.sleep(.1)
        assert run("status")["locked"] is False
        spaces = run("workspaces")
        assert spaces["backend"] == ("wayland" if MODE == "labwc" else MODE)
        assert len(items) == 1 and "title" not in items[0]
        target = items[0]["id"]
        assert run("toplevels", "--titles")["items"][0]["title"]
        assert run("window-search", "ydodesk-test", "--field", "app_id")["items"][0]["id"] == target
        if MODE == "sway":
            sp.run(["swaymsg", "[app_id=ydodesk-test]", "floating", "enable"], check=True)
            assert run("window-geometry", target, "--x", "60", "--y", "75",
                       "--width", "50%", "--height", "50%")["verified"]
            for flag in ["--add", "--remove"]:
                assert run("window-state", target, flag, "fullscreen")["verified"]
        if MODE == "gnome":
            assert "x" in run("pointer")
            assert run("window-geometry", target, "--x", "60", "--y", "75")["verified"]
            for flag in ["--add", "--remove"]:
                assert run("window-state", target, flag, "above")["verified"]
        for action in ["focus", "fullscreen", "unfullscreen"]:
            assert run("window", target, action)["verified"]
        if MODE != "sway":
            for action in ["maximize", "unmaximize", "minimize", "restore"]:
                assert run("window", target, action)["verified"]
        for number in ["2", "1"]:
            if MODE != "labwc":
                assert run("window", target, "move", "--workspace", number)["verified"]
            assert run("workspace", number)["current"] == int(number)
        if MODE != "labwc":
            assert run("window", target, "close")["verified"]
        print("PASS", MODE, flush=True)
    finally:
        for job in reversed(jobs):
            job.terminate()
            try:
                job.wait(timeout=2)
            except sp.TimeoutExpired:
                job.kill()
                job.wait()


if __name__ == "__main__":
    if len(sys.argv) == 3:
        if os.getuid() == 0:
            raise SystemExit("Run as a non-root test user")
        with tempfile.TemporaryDirectory(prefix="ydodesk-test-") as home:
            sp.run(["dbus-run-session", "--", sys.executable, HERE, MODE, TOOL, "session"],
                   env=dict(PATH="/usr/bin:/bin", HOME=home, XDG_RUNTIME_DIR=home,
                            LC_ALL="C.UTF-8", XDG_SESSION_TYPE="wayland",
                            XDG_CURRENT_DESKTOP=MODE.upper(), WLR_BACKENDS="headless",
                            WLR_RENDERER="pixman", WLR_LIBINPUT_NO_DEVICES="1",
                            LIBGL_ALWAYS_SOFTWARE="1"), check=True)
    elif sys.argv[3] == "session":
        session()
    elif sys.argv[3] == "lock" and os.environ.get("HOME", "").startswith("/tmp/ydodesk-test-"):
        lock_fixture()
