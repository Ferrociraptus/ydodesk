# Authorized input

For one focused surface use `{"cmd":"keys","chords":"ctrl+a Home"}`. Add id and text together to verify exact AT-SPI text after the last chord. Use gesture for waits or held modifiers. Never assume a new dialog is covered by the old binding.

Use `ydodesk batch --interactive --control` for one request at a time. Wait for each reply. A validation error with continuing=true keeps the process alive. Correct the request and verify prior effects. Plain batch stops on error. In interactive mode target_lost pauses changes. Inspect the active window and document. Use wait-target --timeout-ms 3000 for the same binding. Use target only to explicitly bind a confirmed destination. Never replay a partial gesture. Keep a single input-session with both devices when authorized.

Check status.input_backend. With the owner's explicit KWin preference, input-session uses private KWin EIS directly. Skip portal grants for this mode. Keys follow US physical positions on the active layout. Prefer AT-SPI text for Unicode. On wlroots with advertised virtual_keyboard use type --delay-ms 5 for paced Unicode. Never change a saved preference on behalf of an agent without owner authorization.

RemoteDesktop v2 may restore a previous grant for the exact device set. Only the owner should opt in with `ydodesk permissions grant --devices both`. Use `permissions status` for the same set. `permissions revoke` forgets its local token. Close active sessions separately. Never read or print secrets. A portal may still prompt.

Check `status` and `capabilities`. In one controlled process request keyboard, pointer or both as needed. Let the user authorize the portal. Recheck the intended active window after consent, then bind its observed ID. Example JSON Lines for pointer control:

```jsonl
{"cmd":"input-session","devices":"pointer"}
{"cmd":"ui","active":true,"brief":true,"fields":["name","role"],"limit":8}
{"cmd":"target","window":"@w1"}
{"cmd":"client-map"}
{"cmd":"move","dx":"50%","dy":"50%","space":"client"}
{"cmd":"target","clear":true}
{"cmd":"input-session","devices":"close"}
```

Replace @w1 and confirm the document before moving. Check `pointer` where available. A binding cannot constrain the cursor to a surface. Verify the effect in the application, especially with verified=false.

- move and drag default to relative offsets. For absolute logical positions use `--space client`, `--space output:NAME` or `--space desktop`. Read signed logical_position and logical_size from `outputs`. Portal absolute motion needs cursor readback.
- For explicitly configured YDODESK_INPUT=wayland check wayland_input in outputs. Native input has no consent prompt or global cursor query. Use zero duration for native absolute moves. Never change backend or start a lock supervisor to overcome denial.
- `click left --space client --x 100 --y 90` moves then clicks. `click left --count 2` uses the current pointer. Positive scroll goes down or right. Use `key ctrl+s` only for an authorized save. Pair presses and releases in one gesture.

For keyboard shortcuts use the chord field, e.g. `{"cmd":"key","chord":"ctrl+f"}` with a keyboard grant.

For automatic recovery bind with {"cmd":"target","window":"@w1","recover":true}. A lost gesture is never replayed. Check earlier effects first. On the next write the exact window ID and PID must be active again within 350 ms.

For a confirmed active same-process dialog with a separate ID use {"cmd":"target","transition":"dialog","window":"@w2"}. After dismissal check the original document and use {"cmd":"target","transition":"parent"}. Replace both references with observed IDs. Shared PID alone does not establish a relationship. For an embedded dialog keep the existing binding.

For a focused, non-sensitive field choose **one** alternative. Use type on supported virtual keyboards (up to 256 characters). For physical key events on a known layout group short runs in one gesture. Stop at any focus change. Verify the applied value independently.

```jsonl
{"cmd":"type","value":"abc","delay_ms":5}
{"cmd":"gesture","sequence":[{"key":"a"},{"key":"b"},{"key":"c"}]}
```

## Ordered operations

Use transaction with the same steps plus explicit expect checks for postconditions. A mismatch stops the sequence. step is one-based. executed counts returned actions including a rounded write. No rollback. Bindings work in ids and checks[].id. See --skill=recipes.

Use script for 1–32 non-nested commands under --control. Bind a complete unique find result with as. Use $name in id, ids, checks, within, window, changed, closed or window_active. Use $name.window for an active ui result. An if guard skips empty items or a negative match or acceptance. Use if_not for the opposite branch only with a complete result. It does not establish uniqueness. Only executed and the last result are returned. No rollback.

```jsonl
{"cmd":"script","steps":[{"cmd":"find","pid":123,"role":"entry","name":"Search","exact":true,"as":"field"},{"cmd":"read","id":"$field","limit":80,"if":"$field"}]}
```

Use observed selectors for a non-sensitive field. To inspect a result before making a decision, end the script there.
