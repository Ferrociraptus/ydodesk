# Reduce calls and tokens

Keep one batch or MCP connection. Reuse @ references and input-session. A PTY can echo your request before its reply. Do not send it again.

- Keep UI results to 8–16 rows. Select fields. Use brief for large tables. Ask for bounds only when locating a control. Use --compact on batch to pack homogeneous items into columns and array rows when smaller.
- Follow the same UI scope with snapshot-diff. On an empty diff check whether the requested fields include the state of interest. For text and numbers read the actual element.
- Use one values call per related group of controls. Use expect with multiple checks instead of separate polls. Combine related gestures only while focus and layout remain stable.
- In transaction use as and $names to avoid copying IDs. Only the final result comes back. Failures report step and executed. Earlier effects remain. JS can branch on metadata and return scalars.
- Measure help requests, CLI starts, batch lines and expanded steps separately. Count model-visible text separately from raw terminal bytes. Avoid tracing private data.
- Use --stats only when measuring. Stderr reports time per request and cumulative calls, dispatched operations and estimated tokens. Use --operation-ms 3000 to shorten individual operations when appropriate. Keep the default for consent and long gestures. With --compact a failed script reports step and executed. Inspect earlier effects before continuing.
