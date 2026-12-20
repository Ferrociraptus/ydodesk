# Measuring desktop workflows

[Русский](../ru/BENCHMARK.md) · [Session guide](SESSIONS.md)

## Two independent KWin trials

Each pair shows baseline 5871e46 first and the build with window projection, grouped cell reads and updated skill second. Two fresh agents received identical instructions and separate 2000×1250 KWin 6.8.4 sessions with private HOME, D-Bus and AT-SPI. They used interactive batch --compact --control --stats without screenshots or screen pixels. All applications except KCalc were preopened. Time budgets were about one minute per task and two for graphics. Tasks shared state. One trial per build with no order reversal.

| Task | Estimated tokens | Calls | Operations | Exchanges | Wall s | ydodesk µs | Errors |
|---|---:|---:|---:|---:|---:|---:|---:|
| 1. Launch | 1769 / 318 | 5 / 2 | 4 / 2 | 4 / 2 | 21 / 11 | 27901 / 20309 | 1 / 0 |
| 2. Arrange | 224 / 270 | 3 / 3 | 2 / 3 | 2 / 1 | 13 / 5 | 13647 / 16140 | 1 / 0 |
| 3. Calculator | 585 / 357 | 13 / 5 | 13 / 5 | 3 / 3 | 19 / 17 | 163762 / 48955 | 1 / 0 |
| 4. Save | 1100 / 921 | 16 / 18 | 15 / 16 | 8 / 8 | 62 / 52 | 297212 / 141660 | 4 / 6 |
| 5. Copy | 514 / 1072 | 12 / 15 | 1 / 14 | 4 / 6 | 66 / 36 | 145 / 839666 | 12 / 1 |
| 6. Form | 1634 / 566 | 13 / 7 | 13 / 7 | 6 / 2 | 39 / 25 | 105932 / 86116 | 1 / 0 |
| 7. Formulas | 2690 / 1500 | 32 / 19 | 32 / 19 | 7 / 7 | 45 / 41 | 701112 / 593990 | 0 / 0 |
| 8. Player | 351 / 350 | 10 / 9 | 10 / 9 | 3 / 2 | 41 / 16 | 11601 / 10971 | 0 / 0 |
| 9. Graphics | 4759 / 3637 | 32 / 59 | 28 / 59 | 13 / 20 | 122 / 110 | 400562 / 2431131 | 5 / 2 |
| 10. Transfer | 503 / 1017 | 12 / 28 | 12 / 28 | 5 / 6 | 33 / 32 | 217646 / 1726561 | 1 / 1 |
| 11. Dialog | 789 / 713 | 11 / 13 | 11 / 13 | 5 / 3 | 23 / 35 | 45050 / 53972 | 1 / 1 |
| 12. Focus | 524 / 795 | 14 / 25 | 13 / 20 | 4 / 4 | 23 / 23 | 3058202 / 3987526 | 3 / 10 |
| **Total** | 15442 / 11516 | 173 / 203 | 154 / 195 | 64 / 64 | 507 / 403 | 5042772 / 9956997 | 30 / 21 |

Verified tasks rose from 9 to 10. Neither agent saved the KWrite text “Тест 7429”. In A automatic approval review rejected saving before fill was confirmed and recovery interfered with copying. In B type rejected Cyrillic. The copy in B matched the 18-byte source byte for byte. A saved no graphic. The saved 900×900 document in B had predominantly black and red strokes instead of six colors. Both missed the graphics criterion. B transferred the value by reading and typing it. Both verified 85 and then 86 after the focus guard test.

Transport estimates (three bytes per token) fell 25.4% and summed task wall time fell 20.5%. The complete intervals were 549 and 496 seconds. Calls rose 17.3% and internal elapsed time nearly doubled. The nine shared successes used 9069 / 5886 tokens, 113 / 111 calls, 39 / 30 exchanges and 257 / 205 seconds. Agent reports exclude help, skills, setup, cleanup and model context. In B a title error ended batch once. This was fixed after the trial. Errors include deliberate focus loss. Single trials cannot establish a speedup or be compared directly to the earlier 41179-token live run.

Reading the same six windows with --compact produced 3959 response bytes without fields, 551 with id,pid,active and 210 with ref,pid,active. All three projected values matched the full rows.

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
