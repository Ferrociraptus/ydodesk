# Recover without repeating writes

Plain batch exits on error. With --interactive continue only on continuing=true. A new process needs fresh references and bindings. In MCP check isError and structuredContent. Earlier script steps can remain effective.

| Signal | Next check |
|---|---|
| wrong_app | Check the active window and PID against the intended document. Re-query elements in the right scope. A script may have already applied earlier changes. |
| unsupported_keymap | KWin rejected the physical key plan. Prefer fill on a confirmed editable field for Unicode. Never assume a US layout. |
| title_requires_titles | Omit title unless needed. To request it explicitly set titles=true. |
| rebind_required | Stop sending input. Inspect binding and window-search. Refocus only the original window or bind a verified new target. |
| wayland_display=false | Start from the intended desktop. Discovery needs one owned wayland-N socket and a local bus in a private runtime directory. Never guess a display. |
| invalid_segments / invalid_duration | For mouse use 2–60 segments and 0–4800 ms. |
| permission_busy / secret_service_unavailable | Check for another grant operation or a missing secret-tool and unlocked Secret Service. |
| invalid_command | Check missing_field or field and expected. Batch line and script step count from 1. Inspect `ydodesk schema COMMAND` before guessing. |
| app_not_found | Run diagnose PID once. A visible process can lack an AT-SPI root. Check binding before any further input. |
| geometry_mismatch | Compare actual and requested. Check frame constraints and rounding. Do not retry automatically. |
| title_requires_titles | Only when needed, explicitly add titles=true to window-search with fields ["title"]. |
| invalid_text | Use AT-SPI fill for Unicode on an editable control. First check existing text and verify effects independently. |
| portal_timeout | No usable stream opened. Ask whether permission is still intended before a new request. Stop on permission_denied. |
| invalid_target / invalid_timeout | For app wait use one PID or one identifier. Timeout is 1–60000 ms. |
| invalid_coordinate | JSON pixel values are integers without quotes. Percentages are strings like "50%". |
| kwin_eis_unavailable | Check the selected session and KWin EIS support. Stop on denial. |
| focus_timeout | Verify the original window and document before continuing. |
| fill_unverified | The field accepted an edit. Read the actual state and independent effects. Writes stay blocked pending explicit review, as for outcome_unknown. |
| condition_timeout | Inspect prior steps and confirm the target. An expired check can follow successful writes. |
| rebind_required | After focus loss, confirm the destination, issue target with the observed window ID, then check for partial effects. |
| stream_required | After explicit authorization open a stream in this controlled batch or MCP session. |
| invalid_limit | ui and find take 1–512. Narrow by subtree if truncated. |
| snapshot_required | Take a fresh ui snapshot with the intended scope before diff. |
| stale_id / ambiguous_window | Refresh the UI or window inventory, confirm identity and narrow. A document rename may invalidate its editor reference. Never pick the first match by default. |
| not_readable | Check role and interfaces. Use the actual Text or Value child. For a table verify the Table interface before selecting a cell. |
| js_name_taken / js_name_unknown | A name is immutable inside one session. Check registration and earlier effects before using it again. |
| js_scope_mismatch | Use the original PID and write mode after checking identity. Use a fresh name for a new scope. |
| js_call_limit | Inspect applied changes. Split remaining work into groups below 32 calls. |
| target_lost | Stop input. Check binding, active window and document. Wait with wait-target or explicitly refocus the original window. Recheck effects before continuing. |
| unknown_field | Inspect suggestion. Check schema with operation. Use chord for key and value for type. Never resend a whole sequence after partial execution. |
| element_not_showing | Query the focused editable control in the document pane. After save check verify-file with text or same_as. |
| layout_unavailable / outside_target | Check client-map, client size, active PID and local bounds. Prefer semantic actions if geometry is missing. |
| ambiguous_output | Select an exact name from outputs. |
| partial / truncated / skipped | Narrow the search. Absence is inconclusive. |
| outcome_unknown | Stop writes. Inspect the affected document via metadata. completed counts finished paths, interrupted is one-based. last_verified confirms only a pointer location. Never replay. |
| recovery_required | Review actual effects. Confirm the current window and PID again. Only then send {"cmd":"recover","window":"@w1","pid":123,"reviewed":true} with observed values in the same process. This resets the binding and never retries a write. If unsure, stop. |
| locked / permission_denied | Stop. Never grant consent, change the locker or switch providers to bypass denial. |
