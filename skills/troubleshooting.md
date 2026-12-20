# Recover without repeating writes

A batch exits on the first error. A new process needs fresh references, bindings and grants. In MCP check isError and structuredContent. Earlier script steps can remain effective.

| Signal | Next check |
|---|---|
| invalid_command | Batch line and script validation step count from 1. Check missing_field or reason. Use `ydodesk COMMAND --help` for arguments and MCP schema for JSON keys. |
| invalid_target / invalid_timeout | For app wait use one PID or one identifier. Timeout is 1–60000 ms. |
| invalid_limit | ui and find take 1–512. Narrow by subtree if truncated. |
| snapshot_required | Take a fresh ui snapshot with the intended scope before diff. |
| stale_id / ambiguous_window | Refresh inventory, confirm identity and narrow. Never choose the first match by default. |
| target_lost | Stop input. Check window-search --active and the document. Rebind only after confirming the intended target. |
| layout_unavailable / outside_target | Check client-map, client size, active PID and local bounds. Prefer semantic actions if geometry is missing. |
| ambiguous_output | Select an exact name from outputs. |
| partial / truncated / skipped | Narrow the search. Absence is inconclusive. |
| condition_timeout / outcome_unknown | Read the expected state before deciding whether any action remains necessary. |
| locked / permission_denied | Stop. Never grant consent, change the locker or switch providers to bypass denial. |
