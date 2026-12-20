"""Isolated Krita comparison. Imported only by the private desktop runner."""

import base64
import io
import json
import math
import os
import time
import zipfile
from PIL import Image


def draw(version, request, start, wait, yd, home, wm):
    old = version == "--before"
    auto = version == "--client"
    transcript = []

    def call(cmd, **kwargs):
        out = request(cmd, **kwargs)
        transcript.append([{"cmd": cmd, **kwargs}, out])
        print("STEP", cmd, str(out)[:100], flush=True)
        return out

    def key(chord):
        return {"cmd": "key", "chord": chord}

    def group(steps):
        if old:
            for step in steps:
                call(**step)
        else:
            assert call("script", steps=steps)["executed"] == len(steps)

    # Startup, readiness checks and independent verification belong to the harness.
    env = dict(os.environ, QT_SCALE_FACTOR="1.25") if auto else None
    app = start("krita", "--nosplash", env=env)
    pid = app.pid

    def main():
        rows = yd("window-search", "--pid", str(pid))["items"]
        return next((r for r in rows if r.get("geometry", {}).get("width", 0) > 600), None)

    window = wait(main, 30)
    time.sleep(2)
    assert call("input-session", devices="both")["granted"] == 3
    wid = window["id"]
    actions = ("focus", "maximize") if auto else ("focus", "fullscreen")
    group([{"cmd": "window", "id": wid, "action": action} for action in actions])
    time.sleep(0.6)
    call("key", chord="ctrl+n")
    time.sleep(0.9)
    assert yd("find", str(pid), "--role", "dialog", "--state", "showing", "--compact")["items"]
    call("key", chord="enter")
    time.sleep(1.3)
    assert not yd("find", str(pid), "--role", "dialog", "--state", "showing", "--compact")["items"]
    geom = call("window-search", pid=pid, active=True)["items"][0]["geometry"]
    setup = [
        key("b"),
        key("d"),
        key("tab"),
        {"cmd": "gesture", "sequence": [{"wait": 400}, {"key": "2"}]},
    ]
    if auto:
        wait(lambda: yd("window-search", "--active", "--id", wid)["items"], 15)
    group(setup if old else [{"cmd": "target", "window": wid}, *setup])
    time.sleep(0.6)
    if auto:
        call("window", id=wid, action="unfullscreen")
        time.sleep(0.6)
        call("key", chord="2")
        time.sleep(0.4)
        mapping = call("client-map")
        print("CLIENT", mapping, flush=True)
        assert mapping["window"] == wid and mapping["offset"] != [0, 0]
        assert all(abs(s - 1.25) < 0.01 for s in mapping["scale"]), mapping
        client = yd("window-search", "--id", wid)["items"][0]["client_geometry"]
        assert mapping["offset"] == [client["x"], client["y"]]
        geom = dict(x=0, y=0, width=mapping["size"][0], height=mapping["size"][1])
    cx, cy = [round(geom[a] + geom[b] / 2) for a, b in [("x", "width"), ("y", "height")]]
    scale = min(geom["width"], geom["height"]) / 1200
    strokes = []
    for x, y, rx, ry, a, b, n in [
        (0, 0, 390, 390, 0, 360, 60),
        (-148, -71, 68, 85, 191, 349, 21),
        (148, -71, 68, 85, 191, 349, 21),
        (0, 0, 224, 205, 20, 160, 40),
    ]:
        x, y = cx + round(x * scale), cy + round(y * scale)
        rx, ry = round(rx * scale), round(ry * scale)
        if old:
            assert call("window-search", pid=pid, active=True)["items"][0]["id"] == wid
            pts = []
            for i in range(n + 1):
                t = math.radians(a + (b - a) * i / n)
                pts.append((x + round(rx * math.cos(t)), y + round(ry * math.sin(t))))
            call("move", dx=pts[0][0], dy=pts[0][1], absolute=True)
            steps = [{"wait": 40}, {"button-down": "left"}]
            for (p, q), (u, v) in zip(pts, pts[1:]):
                steps.extend([{"wait": 18}, {"move": [u - p, v - q]}])
            steps.append({"button-up": "left"})
            call("gesture", sequence=steps)
        else:
            strokes.append(
                dict(
                    cmd="mouse",
                    kind="arc",
                    **({"space": "client"} if auto else {}),
                    center=f"{x},{y}",
                    radius=f"{rx},{ry}",
                    button="left",
                    segments=n,
                    duration_ms=n * 18,
                    **{"from": a, "to": b},
                )
            )
    finish = [key("tab"), key("ctrl+shift+s")]
    group(finish if old else [*strokes, finish[0], {"cmd": "target", "clear": True}, finish[1]])
    time.sleep(0.8)
    assert yd("find", str(pid), "--role", "dialog", "--state", "showing", "--compact")["items"]
    file = home / "face.kra"
    group(
        [
            key("ctrl+a"),
            {"cmd": "type", "value": str(file)},
            key("enter"),
            {"cmd": "input-session", "devices": "close"},
        ]
    )
    wait(lambda: file.exists() and zipfile.is_zipfile(file), 12)
    with zipfile.ZipFile(file) as z:
        im = Image.open(io.BytesIO(z.read("mergedimage.png"))).convert("L")
        im.thumbnail((300, 300))
        print("CHECK image", im.size, flush=True)
        print("PREVIEW", base64.b64encode(z.read("preview.png")).decode(), flush=True)
        # Separate the eyes, mouth and outline. Reject blank canvases and solid blocks.
        w, h = im.size
        for x, y in [(0.5, 0.18), (0.38, 0.37), (0.62, 0.37), (0.5, 0.67), (0.5, 0.82)]:
            region = im.crop(
                (int((x - 0.06) * w), int((y - 0.06) * h), int((x + 0.06) * w), int((y + 0.06) * h))
            )
            assert region.getextrema()[0] < 100, (x, y)
        assert im.getpixel((w // 2, h // 2)) > 180
    print("TRACE", json.dumps(transcript, separators=(",", ":")), flush=True)
    print("PASS", version, flush=True)
