# Identify the window

Use window-search with diff=true for a baseline and repeat the same query to see only changes. Check delta.reset before merging. Removed references left the query, which may reflect filtering. Ignore truncated replies for merging.

In a controlled session use `{"cmd":"switch","window":"@w1","pid":123}` with the PID of that exact row. Wait for bound=true. This replaces clearing, activating and rebinding. For a modal in the same process prefer target transition=dialog to retain the parent. Never switch to recover an uncertain write.

After target_lost inspect binding and the active window. For the original target use wait-target to wait passively or send {"cmd":"refocus"} with --control to restore it. This requires the same window ID and PID. Verify the document and earlier effects before new input. A pending uncertain write still requires review.

Start with a compact list once. For a changed window use id, for a new foreground dialog use active=true. Request titles and geometry only on the relevant rows. Resolve ref once in the same process, reuse it as window or id. In a separate CLI invocation request id instead. With --compact use columns to decode rows.

```jsonl
{"cmd":"window-search","fields":["ref","pid","active","app_id"]}
{"cmd":"window-search","id":"@w1","fields":["geometry","client_geometry"]}
{"cmd":"window-search","id":"@w1","fields":["title"],"titles":true}
{"cmd":"binding"}
```

For frame changes use integer x,y,width,height or percentage strings. On geometry_mismatch compare requested and actual. Never replay a resize blindly. A bound window can be inactive. After a focus change wait for the intended target before input.

With known exact compositor app_id and no existing instance, use `app launch DESKTOP_ID --bind APP_ID` in a controlled session. Verify returned PID and document. A launch_unverified or launch_ambiguous result means launch was submitted. Inspect state before recovery. Use `diagnose PID` to distinguish process visibility, window count, AT-SPI registration and input status. A missing accessibility root does not imply the app exited.

Prefer `window-search --active --pid PID` or `window-search --id ID` to repeated inventories. For multiple AT-SPI operations within this process switch to `ydodesk --skill=js`. For cross-window checks capture an active ui step with as and use $name.window in target or wait.window_active. Recheck the intended document before changing it. Never bind an unexpected active window just because it has focus.

requested=true means launch was submitted. Wait for a window, then wait for AT-SPI registration. If app_not_found follows activation, check the PID before considering a relaunch. Avoid repeated launch requests. For launchers that terminate children on exit, keep a separate batch open for launching. Replace DESKTOP_ID with an actual search result.

```jsonl
{"cmd":"app","operation":"launch","query":"DESKTOP_ID"}
```

Use `apps` for registered AT-SPI processes and `windows --pid PID` for their accessible top levels. Use `toplevels` for compositor IDs and supported actions. Keep the two ID types separate.

1. For an installed application, use `app search QUERY` then `app launch DESKTOP_ID`. Launch can reuse a process. Use `app wait --pid PID --timeout-ms 30000` for a known PID or `app wait APP_ID` for an exact compositor app_id. Supply one selector. A desktop file ID can differ from app_id.
2. Resolve multiple matches with `window-search --pid PID`. Request titles only when needed. Check `geometry` for the frame and `client_geometry` for its content. Missing fields mean unavailable.
3. Use `app focus WINDOW_ID` then `wait --window-active WINDOW_ID`. Focus may change after a portal or modal dialog. Recheck the document. A target binding guards global input, not a document tab.

For authorized changes check `workspaces` and the window's actions. Use `window ID move --workspace 2` to move it or `workspace 2` to switch. Check verified and refresh the inventory. Never repeat an uncertain change through another provider.

```jsonl
{"cmd":"ui","active":true}
{"cmd":"window","id":"@w1","action":"raise"}
```

Replace @w1 with the current session's ui window reference or a full compositor ID. For media use `players --actions` then `media PLAYER ACTION` with an advertised action.
Verify via `wait-player PLAYER playing`, paused or stopped. A missing player may have no MPRIS interface.
