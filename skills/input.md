# Authorized input

Check `status` and `capabilities`. In one controlled process request keyboard, pointer or both as needed. Let the user authorize the portal. Recheck the intended active window after consent, then bind its observed ID. Example JSON Lines for pointer control:

```jsonl
{"cmd":"input-session","devices":"pointer"}
{"cmd":"ui","active":true}
{"cmd":"target","window":"@w1"}
{"cmd":"client-map"}
{"cmd":"move","dx":"50%","dy":"50%","space":"client"}
{"cmd":"target","clear":true}
{"cmd":"input-session","devices":"close"}
```

Replace @w1 and confirm the document before moving. Check `pointer` where available. A binding cannot constrain the cursor to a surface. Verify the effect in the application, especially with verified=false.

- move and drag default to relative offsets. For absolute logical positions use `--space client`, `--space output:NAME` or `--space desktop`. Read signed logical_position and logical_size from `outputs`. Portal absolute motion needs cursor readback.
- For explicitly configured YDODESK_INPUT=wayland check wayland_input in outputs. Native input has no consent prompt or global cursor query. Use zero duration for native absolute moves. Never change backend or start a lock supervisor to overcome denial.
- `click left --count 2` uses the current pointer. Positive scroll goes down or right. Use `key ctrl+s` only for an authorized save. Pair presses and releases in one gesture.

## Ordered operations

Use script for 1–32 non-nested commands under --control. Bind a complete unique find result with as. Substitute $name only in id, within, window, changed, closed or window_active. An if guard skips empty items or matched=false. It does not establish uniqueness. Only executed and the last result are returned. No rollback.

```jsonl
{"cmd":"script","steps":[{"cmd":"find","pid":123,"role":"entry","name":"Search","exact":true,"as":"field"},{"cmd":"read","id":"$field","limit":80,"if":"$field"}]}
```

Use observed selectors for a non-sensitive field. To inspect a result before making a decision, end the script there.
