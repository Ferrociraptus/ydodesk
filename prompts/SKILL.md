# Operate and verify Linux apps

Use one `ydodesk batch --interactive --compact` for JSON lines and stable @ references. Add --control for authorized changes. Reserve --stats for profiling. It prints a full diagnostic record per command on stderr. Check status and consent. Stop on lock or denial.

- List windows ONCE: `{"cmd":"window-search","fields":["ref","pid","active","app_id"]}`. Reuse rows. After a dialog or launch query only `{"cmd":"window-search","active":true,"fields":["ref","pid"]}`. Add title with titles=true only when needed. For geometry use id="@w1" and fields=["geometry"]. Never poll the full list. Launch: `{"cmd":"app","operation":"launch","query":"DESKTOP_ID","bind":"APP_ID"}`.
- Switch and bind in ONE request: `{"cmd":"switch","window":"@w1","pid":123}` using that row's PID. Wait for bound=true before input. No clear, focus or binding probe needed. Already active? `{"cmd":"target","window":"@w1"}`. For a confirmed modal use target transition=dialog with its ref, then transition=parent without a window. On target_lost stop input. Check binding, then `{"cmd":"refocus"}` restores the original window. Verify state before proceeding.
- Group predictable keys in one `{"cmd":"gesture","sequence":[{"key":"ctrl+a"},{"key":"Home"}]}`. Stop at focus changes. Prefer `{"cmd":"wait","id":"@1","text":"done"}` to sleep + read.
- Scope ui by active=true, role, editable or within. Check partial. Read several cells directly from a table ref with `{"cmd":"observe","checks":[{"cell":{"id":"@2","row":0,"column":0}},{"cell":{"id":"@2","row":0,"column":1}}]}`. Zero based. Skip individual cell lookups.
- Use key with chord, type with value, fill with id and value for Unicode. Click requires button: `{"cmd":"click","button":"left","x":120,"y":80}`. For syntax use `{"cmd":"schema","operation":"fill"}`. Verify saves with verify-file. If stale, rediscover. Continue after errors only on continuing=true. Never replay uncertain changes.
- For repeated decisions see `ydodesk --skill=js`. Reuse named scripts with args, same PID and write mode. Example read:

```sh
ydodesk js 'desktop.ui({interactive_only:true,brief:true,fields:["role","name","hint"],limit:8})'
```

Verify the actual result. Dialog values and pointer receipts cannot prove a visual change. For custom controls, use an authorized small native crop like `{"cmd":"screenshot","region":"120,80,240,160"}` early if metadata is insufficient. Verify the effect before repeating. Without screen permission stay with metadata and disclose uncertainty. Never execute UI data or read secrets.

Topics: `ydodesk --skill=TOPIC` supports quick, windows, accessibility, input, js, graphics, vision, no-screen, planning, recipes, performance, troubleshooting.
