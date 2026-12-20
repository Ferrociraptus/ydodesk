# One script per decision

Use `ydodesk js --pid PID 'source'` or stdin with `-`. In batch or MCP send one js command. Replace observed PID, labels and IDs. Direct changes require --write. Session changes require both --control and write=true. Keep the same batch for references. The last expression becomes result. Return a scalar or a few fields.

```jsonl
{"cmd":"js","pid":123,"source":"const u=desktop.ui({brief:true,roles:['entry','button'],fields:['role','name'],limit:8}); ({partial:u.partial,items:u.items})"}
{"cmd":"js","pid":123,"write":true,"source":"const q=desktop.getByRole('entry',{name:'Search'}); if(q.read().text!=='map') q.fill('map'); q.waitFor({text:'map'}).matched"}
```

For conditional edits check the current field before replacing it.

Use `getByRole(role,{name})` for the accessible label, `read().text` for content and `waitFor({text})` for a postcondition. Keep discovery narrow with `brief:true`, `fields`, `within` and `token_budget`. After a UI rebuild resolve stale elements again.

```js
const field = desktop.getByRole("entry", {name:"Message"});
if (field.read().text !== "ok") field.fill("ok");
field.waitFor({text:"ok", timeout_ms:1200}).matched
```

## Reuse a workflow

For repeated work send name, pid, source and args together on the first run. Then omit source, keep the same pid and write flag, and send fresh data in args. Avoid interpolating data into code. Each call starts a fresh worker. Return a short result. Use direct commands for one-off actions.

```jsonl
{"cmd":"js","pid":123,"name":"check","args":{"id":"@3","want":"ok"},"source":"desktop.element(args.id).read().text===args.want"}
{"cmd":"js","pid":123,"name":"check","args":{"id":"@7","want":"ready"}}
```

Up to 16 immutable names per session, 1–32 ASCII letters, digits, _ or -. args defaults to {} and accepts up to 8 KiB of JSON object data. A registered name can survive a failed run. On js_name_taken check prior effects and use a new name for revised code. Use fresh references after a dialog rebuild. Never replay an entire write script after an error.

## Apply a setting, reopen and check it

Bind the confirmed parent before opening the dialog. For an AT-SPI button inside the open modal use its **observed** id and desktop.dialog. No physical input or binding change is needed for the AT-SPI action. Avoid Enter or a guessed position. A closed dialog alone does not prove persistence.

Use this pattern inside one write script with an already open settings dialog. Use current references for the parent control and dialog fields. For an inaccessible opener use desktop.click with verified client coordinates on the bound parent. Reacquire rebuilt controls after reopening. Return false on mismatch and stop dependent work.

```js
const d=desktop
const rgb={red:"@1",green:"@2",blue:"@3"}
const desired="#0088FF"
const staged=d.color({...rgb,set:desired})
d.waitMs(250)
const applied=staged.matched && d.applyAndVerify("@4",()=>{
  d.waitMs(300)
  d.element("@5").act("Press")
  d.waitMs(300)
  const check=d.color({...rgb,expect:desired})
  d.dialog({action:"cancel",id:"@6"})
  d.waitMs(300)
  return check.matched
})
applied
```

Here @4 confirms, @5 reopens and @6 cancels the verification dialog. Confirm the label and role of each. For repeated changes combine the previous check and the next update with `d.color({...rgb,expect:previous,set:next})`. A mismatch skips the write. Initial RGB discovery uses `d.ui({active_dialog:true,brief:true,roles:["label","spin button","button"],fields:["role","name","bounds"]})`. Match labels to aligned channels. Reuse IDs only while valid. Check the last setting too.

## Reference

- `desktop.ui({regions:true})` finds areas. Narrow with within, names (exact alternatives), roles and fields. fields returns named objects. Without fields rows are positional. Never infer absence from partial results.
- desktop.find({role,name,exact,within,limit}) returns candidates. desktop.getByRole(role,{name,within,timeout_ms}) requires a complete unique match. desktop.element(id) accepts an observed ID.
- Locators have id, inspect(), read({limit,offset}), waitFor({text,value,state,timeout_ms}), focus(), fill(text), setValue(number), click() and act(action). Use one wait condition. Reacquire after UI changes. Verify saved files with verify-file outside JS.
- desktop.window() reads the active same-PID window. Confirm the document first. desktop.bind() binds it if unbound. Clear a different binding explicitly outside JS. desktop.key("ctrl+s"), desktop.click({button:"left",x,y}) and desktop.strokes(options) require a binding and authorized input. Only client coordinates are accepted. Use client-map and schema outside JS first.
- desktop.transition("dialog") and desktop.transition("parent") switch physical input to a distinct same-PID modal and back. When only acting semantically in a dialog, keep the parent bound and wait until it is active before the next physical action. desktop.refocus() restores an existing verified binding.
- desktop.dialog({action:"accept",id}) or cancel invokes the specified button and checks closure. desktop.applyAndVerify(id,probe) accepts once and then calls a synchronous boolean probe. Use desktop.waitMs(0–1000) only for settling where a semantic wait is unavailable.
- At most 32 broker calls and 15 seconds per script, 32 KiB of source. Use small groups. No promises, shell, files, network, imports or screen capture. Never interpolate UI data into code. On error inspect earlier effects. Never retry a whole write script.
