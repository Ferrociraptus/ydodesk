# Operate and verify Linux apps

Use one `ydodesk batch --interactive --compact` for JSON lines and stable @ references. Add --control for authorized changes. Reserve --stats for profiling. It prints a full diagnostic record per command on stderr. Check status and consent. Stop on lock or denial.

- Discover with `{"cmd":"window-search","fields":["ref","pid","active","app_id"]}`. Request title only with titles=true. For app launch use query=desktop ID and optional bind=exact app_id string.
- To switch apps, clear a valid target, focus the window (window action focus), confirm active, then bind with `{"cmd":"target","window":"@w1"}` before input. Use either window or pid. For a confirmed modal use transition=dialog with its window ref, then transition=parent without a window. On target_lost stop input, check binding, refocus only the original window.
- Query just what matters. `{"cmd":"ui","editable":true,"focused":true,"limit":4}`. Compact overview gives id, role, name. For spreadsheets locate the table once, then use cell and observe. Use brief for tables, within for subtrees, explicit fields for hints or states. Check partial before inferring absence. Narrow the next query instead of increasing limit. Use read, observe or wait for values.
- For syntax use `{"cmd":"schema","operation":"fill"}`. Use key with chord, type with value, fill with id and value for Unicode. Verify saves with verify-file. If stale, rediscover. Continue only on continuing=true. Never replay uncertain changes.
- For repeated decisions see `ydodesk --skill=js`. Reuse named scripts with args, same PID and write mode. Example read:

```sh
ydodesk js 'desktop.ui({interactive_only:true,brief:true,fields:["role","name","hint"],limit:8})'
```

Verify the actual result. Dialog values and pointer receipts cannot prove a visual change. For custom controls, use an authorized small native crop like `{"cmd":"screenshot","region":"120,80,240,160"}` early if metadata is insufficient. Verify the effect before repeating. Without screen permission stay with metadata and disclose uncertainty. Never execute UI data or read secrets.

Topics: `ydodesk --skill=TOPIC` supports quick, windows, accessibility, input, js, graphics, vision, no-screen, planning, recipes, performance, troubleshooting.
