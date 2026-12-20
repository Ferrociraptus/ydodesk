# Short recipes

Independent examples. Substitute observed IDs, state names and labels in the same session.

Find the current input and verify its text and state in one round.

```jsonl
{"cmd":"ui","focused":true,"editable":true,"fields":["name","role"],"limit":2}
{"cmd":"expect","checks":[{"id":"@2","state":"focused"},{"id":"@2","text":"example"}],"timeout_ms":1500}
```

Fill a verified field. Require a complete unique match. No rollback.

```jsonl
{"cmd":"transaction","steps":[{"cmd":"find","pid":123,"name":"Search","exact":true,"role":"entry","as":"q"},{"cmd":"text","id":"$q","value":"example"},{"cmd":"expect","checks":[{"id":"$q","text":"example"}]}]}
```

Inspect dialog switches, then check projected states after an action.

```jsonl
{"cmd":"ui","active_dialog":true,"interactive_only":true,"fields":["name","states","actions"],"limit":12}
{"cmd":"act","id":"@3","action":"Press"}
{"cmd":"snapshot-diff"}
```

Use the exact action spelling. If the dialog closes, observe the destination afresh. For coordinate mapping use --skill=graphics.
