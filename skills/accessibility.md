# Find and verify controls

For exact text transfer to an editable destination use `{"cmd":"transfer","from":"@1","to":"@2","expect":"known text"}`. For a table source add zero-based row and column. This replaces destination contents and checks them. It does not use the clipboard. Skip expect only if copying the current value is intended.

When replacing text prefer fill with the current focused editor ID. If the editor changes its label while typing, a successful fill may return refreshed_id. Drop the old reference. After Save As rediscover the editor and use verify-file for the output. On fill_unverified inspect the effect before recovery. Never send the text twice.

Start with the focused, showing editor. For element_not_showing re-query the active document, narrow to the content pane with within and check the label. Hidden editable objects may accept writes without affecting the document. Save once and check an authorized output path separately.

For RGB query a brief dialog with label and spin button roles and bounds. Associate channels by observed labels and aligned controls. Never guess channel order from an unlabeled list. Confirm the applied setting independently after accepting the dialog.

```jsonl
{"cmd":"ui","active":true,"editable":true,"focused":true,"fields":["name","role","states"]}
{"cmd":"verify-file","path":"/tmp/example.txt","text":"example","allow_final_newline":true}
{"cmd":"color","red":"@1","green":"@2","blue":"@3","set":"#0088FF"}
```

These are separate examples. verify-file needs --control in batch and MCP. Use same_as for an independent byte comparison. nonempty only checks size.

For multi-step inspection use --skill=js. For a compact map use ui --regions, then --within ID --roles entry,button --interfaces Component. Roles are alternatives. All named interfaces must be present. Region rows contain ref, role and direct child count. Folded counts are null.

Use `ui --active-dialog --editable --fields name,readable,bounds` for compact objects with id. Add --focused only for the current field. Omit --fields for positional rows. Use `values @1 @2 @3 --set 10,20,30` in the same process via JSON ids and set arrays. Verify matched and values. For CLI calls use full IDs.

For an authorized visible crop, use `screenshot --element ID` with a full ID or a session reference. Check the vision topic for portal restrictions.

In one batch or MCP session, start with the first line. Substitute observed references in later requests.

```jsonl
{"cmd":"ui","active":true,"interactive_only":true,"brief":true,"fields":["name","role","hint"],"limit":12}
{"cmd":"inspect","id":"@3"}
{"cmd":"read","id":"@3","limit":80}
{"cmd":"snapshot-diff"}
```

Without fields, rows are [ref,parent,role,name,details?]. Read only a relevant readable field. Narrow with within or pid. Only active scope supplies a window reference. Use snapshot-diff to repeat the last ui query. interactive_only keeps control roles and focusable, editable or selectable states. Use expect to check up to 16 conditions in one pass. Refresh after structural changes. Check partial, skipped and truncated.

For separate commands, get the PID from `apps` and a full ID from `find PID --role button --name Save --exact`. Use `--within ID` to narrow. Both ui and find accept limits up to 512. `ui --all` includes hidden nodes. `find PID --all` raises the result limit to the traversal budget. Neither guarantees completeness.

- Invoke one uniquely identified control with `act ID ACTION`. Omit ACTION only for a single advertised action. For modal actions add `--expect-dialog`. Confirm focus returns with `wait --window-active WINDOW_ID` after dismissal.
- `focus ID` requests keyboard focus. `text ID VALUE` replaces the entire field. `caret ID OFFSET` and `select-text ID START END` use character offsets with an exclusive end. `set-value ID NUMBER` uses the advertised range. `cell ID ROW COLUMN` is zero-based.
- Use {"cmd":"fill","id":"@3","value":"example","checks":[{"id":"@4","state":"enabled"}]} to replace text and check readback plus an independent effect. Substitute real IDs and choose a meaningful condition. On fill_unverified inspect before further changes. Never replay automatically.
- A field can echo an edit before the application applies it. Check a dependent value or reopen the dialog and read the setting. Only after confirming the old state, try keyboard input with verified focus if authorized.
- Verify with `wait ID --text TEXT`, `--value NUMBER` or `--state focused`. For unknown results use `read ID --offset 0 --limit 80`. For new controls use `wait --pid PID --appeared --role button --name Create`. A quiet tree alone does not confirm success.
