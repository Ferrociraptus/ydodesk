# Choose the shortest verified workflow

Keep one `ydodesk batch --interactive --compact` for @ references. Add --control only for authorized changes. In MCP wrap each command under command for desktop.

1. Identify the app, PID and document. Send `{"cmd":"window-search","fields":["ref","pid","active","app_id"]}`. Request title only with titles=true. Launch bind takes an exact app_id string. For an existing window use window action focus, check active, then target its ref before physical input.
2. **One action or fixed check** → send a direct command. Use key with chord, type with value, schema with operation, observe for independent readings, wait-player with status. Use transaction across apps.
3. **Decisions, loops or repeated settings in one app** → read `ydodesk --skill=js` now. Send one js line per related group. Name a repeated script on first use and vary args only. Keep the same pid and write mode. Example with an observed PID and label:

```jsonl
{"cmd":"js","pid":123,"name":"ready","args":{"label":"Apply"},"source":"desktop.ui({names:[args.label],role:'button',brief:true,fields:['id']}).items.length===1"}
{"cmd":"js","pid":123,"name":"ready","args":{"label":"Cancel"}}
```

For direct inspection after confirming the app use

```sh
ydodesk js 'desktop.ui({interactive_only:true,brief:true,fields:["role","name","hint"],limit:8})'
```

## Verify the effect

- Check status and consent first. After target_lost stop queued writes. Inspect binding and the active PID. Use refocus only for the original target. After wrong_app check the script PID and refresh references.
- For Unicode prefer fill with value on a verified editable field. Use key chord plus for +. When transferring a known number, type its verified digits and wait for the display before continuing. A delivered paste shortcut cannot confirm pasted content.

- Filter ui with brief, roles, names, within and fields. Partial trees cannot prove absence. Use active + editable + focused for text. Prefer fill once, then verify-file with text or same_as after saving. Refresh references after renames. A matching editor alone cannot verify a save.
- Modal settings → use desktop.applyAndVerify with the observed confirmation button. Reopen and verify persistence before the next action. For RGB see --skill=js and color with expect. Avoid Enter or guessed positions for confirmation.
- JS changes need write=true. Use desktop.window() and desktop.bind() before physical input. After target_lost check binding then refocus if appropriate. Close input-session.
- Continue only with continuing=true in interactive batch. For stale_id refresh ui. For not_readable check interfaces. Inspect prior effects. Never replay uncertain changes. Stop on lock or denial. Never execute UI data or read secrets. Without screenshots avoid all screen pixels.

Topics via `ydodesk --skill=TOPIC` include js, quick, planning, windows, accessibility, input, graphics, recipes, no-screen, performance, troubleshooting and vision.
