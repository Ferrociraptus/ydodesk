# Measuring desktop workflows

[Русский](../ru/BENCHMARK.md) · [Session guide](SESSIONS.md)

## Reproduce the JS comparison

```sh
YDODESK_MEASURE=1 cargo test --locked --test desktop sandboxed_desktop_javascript -- --nocapture
```

The [test](../../tests/desktop/accessibility.rs) exposes a synthetic AT-SPI field on private D-Bus. Locate the unique entry, read it and confirm the expected text. The field already has the desired value, so the script skips the write. The SYNTHETIC line contains pairs of request and response arrays. Encode each compact UTF-8 JSON object separately with o200k_base, without line endings, and sum each array.

| Method | Top-level requests | Desktop operations | Input tokens | Output tokens |
|---|---:|---:|---:|---:|
| find, read, wait | 3 | 3 | 83 | 95 |
| One JS branch and a boolean result | 1 | 3 | 70 | 9 |

This sample measures transport size. Identifiers vary. It excludes process startup, help, model reasoning, MCP envelopes and verifier output. The JS version still performs three broker calls. Use a single command for a simple read. See [the JS skill](../../skills/js.md).

## Paired desktop trials

Use the same model, task text, app versions, display geometry, scale, locale, initial files, permissions and fresh isolated profiles. Alternate order. Record lock or permission stops separately. Never silently replace an unsuccessful task with a different method.

| Task | Independent check |
|---|---|
| Launch and focus | Active compositor ID and PID |
| Arrange two windows | Requested and observed rectangles, including one-pixel differences |
| Calculator | Read the expected result through AT-SPI |
| Save Unicode text | Reopen in a separate reader and compare contents |
| Locate and copy a file | Verify destination bytes and unchanged source |
| Local web form | Test page reports submitted values |
| Spreadsheet | Recalculate and read formula cells |
| Local media | Confirm player identity and each playback state |
| Graphics | Validate the saved document against the requested properties |
| Cross-application transfer | Read destination after a bounded wait |
| Unexpected modal | Original document preserved and parent restored |
| Focus loss | No input to the other window, verified return and no replay |

For each run record task and verification success separately, model exchanges, JSON requests, expanded operations, input and output tokens, wall time, summed operation time, repeated queries, errors, interventions and unintended changes. Separate setup and cleanup. Use `--stats` deltas per process. Its three-byte estimates differ from tokenizer counts. Count a deliberate protection test separately from an unintended error. Report sample sizes, per-run data and incomplete runs. These are acceptance criteria for full trials. The synthetic JS comparison exercises only the field workflow.
