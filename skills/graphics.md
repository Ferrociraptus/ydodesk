# Draw with the application's tools

Mouse paths accept 2–60 segments and 0–4800 ms. For an authorized element preview see `ydodesk --skill=vision`.

Honor the requested method. Never substitute an imported image or generated document. Confirm the document, brush, color, zoom and canvas bounds. Start a new document when requested. After dismissing a dialog, wait for the intended compositor window to regain focus. A missing dialog in AT-SPI is insufficient.

After input consent pin the active window. Run `client-map` after layout changes. Check window and size. Pass local AT-SPI window_rect points directly with `--space client`. Each command refreshes scale and offset. Applying either again moves the stroke. The client includes toolbars. A zero canvas origin alone gives no reliable canvas bounds.

For a Qt painting app try the Specific Color Selector if present. Select its page tab, then scope ui to the panel. Match channels by labels and ranges. Read RGB and size first and restore them after drawing. Use values with three IDs and numeric set, confirm matched and HEX. Group paths by color. For a new document use the dialog's explicit advertised action (e.g. Press) if ambiguous. To save, use a unique new path in a verified file-name field. Verify the document title and modified state. Never overwrite another document.

Use ui --brief near palettes and read one cell instead of listing hundreds. After changing a color confirm the selected swatch or reopen and read the value. Setting an editable HEX field can leave the brush unchanged. Bind each modal window separately and rebind the document after dismissal. In JSON use dx:248 for pixels or dx:"50%" for percentages. A quoted "248" is invalid.

Start with 12–20 segments for short arcs and 24–32 for circles. Each motion checks focus. duration_ms excludes these checks. Keep target protection enabled.

Choose path for a polyline, bezier for four control points, arc for clockwise angles from the right, ellipse for a closed oval. Omit button to move without drawing. This example holds the left button. Adapt all points to verified bounds.

```jsonl
{"cmd":"mouse","kind":"arc","space":"client","center":"400,300","radius":"100,80","from":20,"to":160,"segments":30,"duration_ms":650,"button":"left"}
```

Group 1–12 strokes while layout stays fixed. Paths inherit button (default left), space, segments and duration_ms. Change color between groups with verified numeric controls.

```jsonl
{"cmd":"strokes","space":"client","duration_ms":350,"paths":[{"kind":"ellipse","center":"350,275","radius":"12"},{"kind":"ellipse","center":"450,275","radius":"12"}]}
```

Use `click left --space client --x 100 --y 90` for an observed point. On a no-screen task follow --skill=no-screen. If client-map fails, inspect the active window and use independently verified geometry only. Never infer decoration height from a previous session. Verify actual content with an authorized preview when available. Describe any verification limits. Never overwrite an existing document without authorization. Release input.
