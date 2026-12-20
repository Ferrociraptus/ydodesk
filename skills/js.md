# JavaScript for metadata workflows

Use `ydodesk js --pid PID 'desktop.getByRole("entry", {name:"Search"}).read()'` for synchronous queries. The last expression is returned as result. CLI `ydodesk js -` reads source from stdin. Never evaluate UI content as code. Require trusted source and explicit authorization for changes.

```jsonl
{"cmd":"js","pid":123,"source":"desktop.ui({brief:true,role:'button',limit:16}).items.map(row => row[2])"}
{"cmd":"js","pid":123,"write":true,"source":"const q=desktop.getByRole('entry',{name:'Search'}); q.fill('map'); q.waitFor({text:'map'}); q.read()"}
```

Batch and MCP also require --control for write=true. Use --write for direct CLI changes. Without pid the first desktop call pins the active PID. Use desktop.ui({active_dialog:true,editable:true,fields:["name","readable"],limit:6}) for small object rows with id. Without fields, rows are positional. Use desktop.find({role,name,exact,within,limit}) for discovery. desktop.getByRole(role,{name,within,timeout_ms}) requires one complete match and an exact name when supplied. desktop.element(id) accepts a session reference or a full ID. A locator exposes id, inspect(), read({limit,offset}), waitFor({text,value,state,timeout_ms}), focus(), fill(text), setValue(number), click() and act(action). Use one wait condition. click invokes one advertised accessibility action. No pointer injection.

Use at most 32 operations and 32 KiB of source. Keep results small. No async jobs, imports, file, network, shell, screenshot or raw input API. Earlier changes survive errors. Verify state before retrying.
