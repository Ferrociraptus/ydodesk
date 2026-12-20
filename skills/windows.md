# Identify the window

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
