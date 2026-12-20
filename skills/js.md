# Automate one application in one call

Use JS when the next operation depends on the previous answer. Pass trusted source to `ydodesk js --pid PID '...'` or stdin with `ydodesk js --pid PID -`. The last expression becomes result. The calls field counts broker requests. Without pid, the first desktop operation pins the active application.

## Locate → decide → edit → verify

After confirming the intended field and authorization, use --write. Replace the exact accessible name and desired value. Skip unnecessary writes. Return a boolean.

```js
const field = desktop.getByRole("entry", {name:"Message"});
if (field.read().text !== "ok") field.fill("ok");
field.waitFor({text:"ok", timeout_ms:1200}).matched
```

This checks field text only. JS fill replaces text. Verify the applied effect through a separate control before declaring success. For a declarative write with dependent conditions use the CLI fill command with checks.

## One batch line per task

Batch keeps references alive. JS runs the decision locally. If several reads determine a change in one PID, send a single js command in batch and return only the final check. Keep physical shortcuts, refocus and verify-file outside JS. Do not retry failed scripts.

For three confirmed integer RGB controls use `desktop.color({red:"@1",green:"@2",blue:"@3"})`. Add `set:"#0088FF"` with write permission. Check matched and hex before applying the dialog, then check the independent effect. Reacquire references if the dialog was rebuilt.

Replace PID and labels. For writes use both --control and write=true. These examples are independent.

```jsonl
{"cmd":"js","pid":123,"source":"const u=desktop.ui({roles:['button','entry'],fields:['role','name'],limit:8}); ({partial:u.partial,labels:u.items.map(r=>r.name)})"}
{"cmd":"js","pid":123,"write":true,"source":"const q=desktop.getByRole('entry',{name:'Search'}); if(q.read().text!=='map') q.fill('map'); q.waitFor({text:'map'}); desktop.getByRole('label',{name:'Results'}).waitFor({state:'showing'}).matched"}
```

## Locator reference

- desktop.ui({regions:true}) returns region references. Narrow with within. fields produces named rows. Without fields, items are positional. Never infer absence from a partial map.
- desktop.find({role,name,exact,within,limit}) returns candidates. desktop.getByRole(role,{name,within,timeout_ms}) requires a complete unique match. Names are exact. desktop.element(id) accepts an observed full ID or a same-process @ reference.
- Locators expose id, inspect(), read({limit,offset}), waitFor({text,value,state,timeout_ms}), focus(), fill(text), setValue(number), click() and act(action). Use one wait condition. click invokes an accessibility action. Reacquire after a transition, including a dialog. Locators are resolved when created.
- Use bounded loops and return scalars. At most 32 broker requests, 32 KiB of source and 15 seconds. No async jobs, shell, files, network, imports, screen or physical input. For cross-process steps use transaction outside JS.
- Never interpolate UI data into code. Avoid secrets. On failure inspect the current state before continuing. Prior edits may have succeeded.
