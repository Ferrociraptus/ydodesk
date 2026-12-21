# Coordinate spaces and pointer gestures

For a native overview set max_edge=384 on screenshot. If original_size is present, positions are scaled. Locate precise controls with metadata or an unscaled crop. For color checks use observe with screen=true and several pixel checks on one original frame.

Check the first change in the document before repeating it. A dialog can report the requested values while the active tool still uses the previous settings. When screen access is allowed, inspect a small region of the output or sample known interior points. If the result differs, inspect the active tool and confirmation action. Never claim visual success from endpoint coordinates alone.

Use semantic controls first. For physical input, verify the intended active window and bind its ID. A target protects window focus. It cannot identify a tab, constrain the cursor or guarantee an application response.

- Use outputs for logical geometry. Keep signed origins. Never mix physical pixels and Wayland logical coordinates.
- client-map combines the active client's desktop geometry and AT-SPI window size. Pass observed window_rect positions directly with space client. Applying the offset or scale again misplaces input. Recheck after layout changes. A zero origin alone cannot establish the target bounds.
- Check the exact accessible role, enabled state, label or hint before choosing an element. Prefer space element:ID when its rectangle is reliable. For percentages use JSON strings. For logical pixels use numbers.
- Use click for a single point, drag for one movement with a held button, gesture for balanced key/button sequences, mouse for a trajectory and strokes for 1–12 trajectories with shared defaults. Confirm layout and bounds first. Paths accept 2–60 segments and 0–4800 ms. Focus checks add time.
- Bind each modal separately and verify the destination again after dismissal. A verified position only confirms pointer placement. Check the actual outcome through AT-SPI and never replay uncertain input.

```jsonl
{"cmd":"client-map"}
{"cmd":"move","space":"element:@4","dx":"50%","dy":"50%"}
{"cmd":"pointer"}
```

Substitute a confirmed reference in the same process. Global pointer readback depends on the compositor.
