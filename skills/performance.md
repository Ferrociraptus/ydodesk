# Reduce calls and tokens

Start with `ui --compact --brief` for a 320-token estimate. Inspect partial_reasons. Filter by role or within before adding fields. Explicit fields or token_budget override this overview. Use `schema OP` for names and examples, `schema OP --full` only for nested constraints. Do not fetch a whole tool catalog to discover one argument.

Prefer a direct request for a single action. Use js when a result determines the next step. For repeated logic register source once with name and pid, then vary args. Keep the write flag unchanged. Never reuse stale element references in args.

Enable --stats only for profiling. Read stats.delta for each command or group. It includes cmd, operations, elapsed_us, errors, UI counters and estimated tokens. Top-level totals are cumulative. Keep only the final totals and expensive deltas in context. Project ui with names and fields before returning data. Prefer one js call returning the checked result over many batch lines.

Keep one batch or MCP connection. Reuse @ references and input-session. A PTY can echo your request before its reply. Do not send it again.

- Filter window-search by active, pid or id. Select fields ["ref","pid","active"] in a session. Use binding to check the target. On partial UI inspect partial_reasons and narrow the scope before increasing the budget.
- Read up to 32 independent cells in one observe. Use zero-based indices and the table reference. Verify recalculated values after edits.

```jsonl
{"cmd":"observe","checks":[{"cell":{"id":"@1","row":0,"column":0}},{"cell":{"id":"@1","row":0,"column":1}}]}
```
- Use schema OP before guessing JSON. Start with ui --regions --token-budget 240. Expand a confirmed region with --within. Token budgets estimate three bytes per token.
- Keep UI results to 8–16 rows. Select fields. Use brief for large tables. Ask for bounds only when locating a control. Use --compact on batch to pack homogeneous items into columns and array rows when smaller.
- Follow the same UI scope with snapshot-diff. On an empty diff check whether the requested fields include the state of interest. For text and numbers read the actual element.
- Move loops and conditions into one js request. Return a scalar. Each desktop call still performs work locally. For mixed reads use observe, which samples all authorized points on one frame. Never enable screen access just for speed.
- Use one values call per related group of controls. Use expect with multiple checks instead of separate polls. Combine related gestures only while focus and layout remain stable.
- In transaction use as and $names to avoid copying IDs. Only the final result comes back. Failures report step and executed. Earlier effects remain. JS can branch on metadata and return scalars.
- Measure help requests, CLI starts, batch lines and expanded steps separately. Count model-visible text separately from raw terminal bytes. Avoid tracing private data.
- Use --stats only when measuring. Stderr reports time per request and cumulative calls, dispatched operations and estimated tokens. Use --operation-ms 3000 to shorten individual operations when appropriate. Keep the default for consent and long gestures. With --compact a failed script reports step and executed. Inspect earlier effects before continuing.
