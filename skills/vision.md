# Inspect only authorized pixels

For an authorized visible element, reuse a reference in the same controlled process. Substitute the observed ID. Confirm that the area is unobstructed and contains no sensitive information.

```jsonl
{"cmd":"ui","active":true,"bounds":true}
{"cmd":"screenshot","element":"@3"}
```

Native Wayland requests only the region. The portal requires separate explicit permission for a retained full-screen image on one monitor. Only then add `"allow_full_screen":true`. Report both path and source_path. If consent covers just the element, stop on full_screen_consent_required.

Prefer a supplied local image. Use `analyze IMAGE --compare OTHER --region X,Y,W,H` for mean RGB, changed pixels and bounds. A difference cannot identify a drawing. Use `locate TEMPLATE --source FILE` for exact matching by default. Reuse an authorized template in a controlled session:

```jsonl
{"cmd":"template","name":"icon","path":"icon.png"}
{"cmd":"locate","template":"@icon","source":"panel.png","limit":2}
```

For permitted screen capture, the Screenshot portal may prompt and retain a file. Report retained paths. With explicitly selected YDODESK_CAPTURE=wayland verify wayland_capture.screencopy in outputs and choose an exact output name.

- `screenshot --output NAME --region X,Y,W,H` uses output-local logical units for native capture. Omit region only with permission for the full output.
- `locate TEMPLATE --screen --output NAME` captures the full native output in memory. Its region restricts matching in image pixels. Avoid it for region-only permission.
- Match coordinates are image pixels. Before moving require a unique match and independently verified mapping to desktop logical units. Client-map converts AT-SPI points, not screenshot pixels.
