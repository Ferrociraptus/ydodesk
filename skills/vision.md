# Inspect only authorized pixels

On KWin with explicit user approval, start ydodesk with `YDODESK_CAPTURE=kwin` to use ScreenShot2 directly. Use output-local logical coordinates and --output NAME when multiple monitors are present. Skip stream open for native capture. The default portal can prompt. On denial stop, never switch providers. A portal_timeout on stream open means no usable grant was obtained.

Prefer pixel X Y --source FILE for one color. With permission to share one monitor, use a single controlled batch for the following commands. Stream pixels are frame coordinates. Compare the returned fingerprint for the same square using compare. No file is written unless you request stream save.

```jsonl
{"cmd":"stream","operation":"open"}
{"cmd":"pixel","x":40,"y":50,"size":8,"screen":true}
{"cmd":"stream","operation":"close"}
```

With explicitly authorized native capture use pixel --screen directly, without opening a stream. Use output-local logical coordinates for Wayland or root pixels for X11. A difference does not identify a shape.

For an authorized visible element, reuse a reference in the same controlled process. Substitute the observed ID. Confirm that the area is unobstructed and contains no sensitive information.

```jsonl
{"cmd":"ui","active":true,"bounds":true}
{"cmd":"screenshot","element":"@3"}
```

Native Wayland requests only the region. The portal requires separate explicit permission for a retained full-screen image on one monitor. Only then add `"allow_full_screen":true`. Report both path and source_path. If consent covers just the element, stop on full_screen_consent_required.

Prefer a supplied local image. Use `analyze IMAGE --compare OTHER --region X,Y,W,H` for mean RGB, changed pixels and bounds. A difference alone cannot confirm the intended effect. Use `locate TEMPLATE --source FILE` for exact matching by default. Reuse an authorized template in a controlled session:

```jsonl
{"cmd":"template","name":"icon","path":"icon.png"}
{"cmd":"locate","template":"@icon","source":"panel.png","limit":2}
```

For permitted screen capture, the Screenshot portal may prompt and retain a file. Report retained paths. With explicitly selected YDODESK_CAPTURE=wayland verify wayland_capture.screencopy in outputs and choose an exact output name.

- `screenshot --output NAME --region X,Y,W,H` uses output-local logical units for native capture. Omit region only with permission for the full output.
- `locate TEMPLATE --screen --output NAME` captures the full native output in memory. Its region restricts matching in image pixels. Avoid it for region-only permission.
- Match coordinates are image pixels. Before moving require a unique match and independently verified mapping to desktop logical units. Client-map converts AT-SPI points, not screenshot pixels.
