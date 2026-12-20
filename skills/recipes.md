# Short recipes

Independent examples. Substitute observed IDs, state names and labels in the same session.

If the next step depends on the answer, use a single JS request. This read-only script returns the focused field count and completeness, keeping names and values local.

```jsonl
{"cmd":"js","pid":123,"source":"const u=desktop.ui({focused:true,editable:true,fields:['role'],limit:2}); ({count:u.items.length,partial:u.partial})"}
```

Explore one region, then read independent controls. Enter each observed reference separately.

```jsonl
{"cmd":"ui","active":true,"regions":true,"token_budget":240}
{"cmd":"ui","active":true,"within":"@2","roles":["entry","button"],"interfaces":["Component"],"limit":8}
{"cmd":"observe","checks":[{"text":"@3"},{"focused":"@3"},{"value":"@5"}]}
```

Find the current input and verify its text and state in one round.

```jsonl
{"cmd":"ui","focused":true,"editable":true,"fields":["name","role"],"limit":2}
{"cmd":"expect","checks":[{"id":"@2","state":"focused"},{"id":"@2","text":"example"}],"timeout_ms":1500}
```

Fill a verified field. Require a complete unique match. No rollback.

```jsonl
{"cmd":"transaction","steps":[{"cmd":"find","pid":123,"name":"Search","exact":true,"role":"entry","as":"q"},{"cmd":"fill","id":"$q","value":"example"}]}
```

Inspect dialog switches, then check projected states after an action.

```jsonl
{"cmd":"ui","active_dialog":true,"interactive_only":true,"fields":["name","states","actions"],"limit":12}
{"cmd":"act","id":"@3","action":"Press"}
{"cmd":"snapshot-diff"}
```

Use the exact action spelling. If the dialog closes, observe the destination afresh. For coordinate mapping use --skill=graphics.
