# Desktop work without pixels

Honor a no-screenshot request throughout. Avoid screenshot, stream, pixel, locate, analyze, thumbnails and previews. Never send a screen request just to test permission. Use one `ydodesk batch --interactive --control` for authorized changes. Send one JSON line, inspect the response and substitute observed IDs. References expire with the process.

1. Identify the window and document. Start with interactive_only, brief and a low limit. Use snapshot-diff to repeat the last ui query. Use expect for grouped checks. Narrow to a subtree or active dialog. Query focused or editable fields before dumping a tree. For unnamed buttons request hint and actions. Use inspect for one ambiguous control. Never guess an icon's meaning or infer absence from partial results.
2. Prefer act, text and values. Read the channels' labels and ranges before changing colors. Verify all numeric channels together. If matched=false, inspect rounding and coupled values. Do not retry a partial write.
3. For global input use only the authorized backend and devices. Check status.input_backend, bind the confirmed window and refresh client-map after layout changes. Confirm canvas bounds independently of a zero origin. Draw with in-app tools using strokes. A cursor receipt only verifies movement. Confirm the application effect with read, wait, a document state or a scoped diff. State what remains visually unverified.

```jsonl
{"cmd":"ui","active":true,"brief":true,"fields":["role","name","hint"],"limit":16}
{"cmd":"ui","active_dialog":true,"editable":true,"fields":["name","readable","bounds"],"limit":8}
{"cmd":"values","ids":["@5","@6","@7"]}
{"cmd":"values","ids":["@5","@6","@7"],"set":[36,98,220]}
```

On target_lost use wait-target for the original binding. Confirm the document and earlier effects before continuing. On invalid_reply narrow the read only if continuing=true. On a lock, denial or uncertain write stop. Close input-session when finished.
