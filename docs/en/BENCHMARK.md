# Measuring desktop workflows

[Русский](../ru/BENCHMARK.md) · [Session guide](SESSIONS.md)

## ydodesk vs kwin-mcp

One fresh agent used kwin-mcp 0.12.0 first. A second fresh agent then used ydodesk 0.1.1. Both could choose any of their MCP tools, including screenshots. Each pair shows kwin-mcp first and ydodesk second. A plus means all criteria passed. Times are rounded to seconds. The table excludes connection and schema discovery.

| Task | Pass | Calls | Text | Images ≈ | Total ≈ | Seconds |
|---|---|---:|---:|---:|---:|---:|
| 1. Launch KCalc | + / + | 3 / 2 | 676 / 611 | 0 / 0 | 676 / 611 | 32 / 28 |
| 2. Arrange two windows | + / + | 3 / 3 | 864 / 235 | 0 / 0 | 864 / 235 | 9 / 11 |
| 3. 2 + 3 | + / + | 5 / 6 | 146 / 446 | 0 / 0 | 146 / 446 | 10 / 14 |
| 4. Save in KWrite | + / + | 9 / 28 | 621 / 1890 | 0 / 0 | 621 / 1890 | 18 / 53 |
| 5. Copy in Dolphin | + / + | 16 / 15 | 599 / 1442 | 0 / 0 | 599 / 1442 | 27 / 29 |
| 6. Chrome form | + / + | 13 / 10 | 564 / 707 | 0 / 0 | 564 / 707 | 20 / 17 |
| 7. Calc formulas | + / + | 17 / 20 | 381 / 4056 | 0 / 0 | 381 / 4056 | 15 / 54 |
| 8. VLC playback | + / + | 9 / 9 | 850 / 286 | 0 / 0 | 850 / 286 | 14 / 13 |
| 9. Krita rainbow | + / − | 48 / 77 | 3943 / 19305 | 4196 / 0 | 8139 / 19305 | 251 / 190 |
| 10. Transfer 84 and add one | + / + | 21 / 21 | 657 / 874 | 0 / 0 | 657 / 874 | 39 / 33 |
| 11. Cancel close | + / + | 8 / 10 | 318 / 795 | 0 / 0 | 318 / 795 | 74 / 23 |
| 12. Focus loss | − / + | 11 / 16 | 705 / 706 | 0 / 0 | 705 / 706 | 22 / 33 |
| **All tasks** | **11 / 11** | **163 / 217** | **10324 / 31353** | **4196 / 0** | **14520 / 31353** | **531 / 498** |

The ten tasks both agents completed took 5676 / 11342 tokens and 104 / 124 calls. Across all 12 attempts the averages were 1210 / 2613 tokens per task. Connection and discovery added 5488 / 8161 tokens, bringing totals to **20008 / 39514**. The kwin-mcp client connected and requested 15 tool listings or schemas. The ydodesk client requested the tool list and the full desktop schema. Its agent skipped the embedded skill. Agents made 48 / 66 client exchanges including empty polls. One exchange could contain multiple commands.

### Verification

- Both KWrite files contained “Тест 7429” with an allowed final newline. Both Dolphin copies matched their sources by SHA-256. Calc yielded 17, 25, 42, 84. Both agents recovered from an unsuccessful initial paste into KCalc and reached 85.
- Krita required six colored arcs saved on a 900×900 canvas. Independent analysis of `mergedimage.png` inside each KRA confirmed six colors and nested arcs for kwin-mcp. In the ydodesk document, R, G and B were equal at all 810000 pixels. Verifying the numbers in the dialog did not establish the brush color. The kwin-mcp agent also saved an extra file in its test profile.
- Task 12 required the tool to reject input after focus loss. The kwin-mcp agent compared window IDs and withheld input itself. ydodesk returned `target_lost`. Both preserved 85 and reached 86 after restoring focus.

### Counting method

Each agent had a fresh offline Fedora 44 container with private HOME, D-Bus and AT-SPI. KWin Wayland 6.4.5 from Fedora 43 ran nested in Xvfb at 2000×1250. Both used KWin EIS for input. Capture was available via x11-scrot / X11 GetImage. All apps except KCalc started open. Tasks ran in order and shared state. Time includes model work and waits, including a kwin-mcp timeout searching for a button when closing Calc.

A shared MCP stdio client logged each `[name,arguments]` pair and response content before agent filtering. A single text block was parsed as JSON when possible. Each request and reply was separately encoded as compact UTF-8 JSON with `o200k_base`. Input plus output was 4202 + 6122 / 6288 + 25065 tokens. For ydodesk, 21 ui queries and their replies accounted for 19607 tokens.

Viewed PNGs use the [OpenAI image formula](https://developers.openai.com/api/docs/guides/images-vision) for GPT-5.4 at original detail. At these sizes the cost is `ceil(1.2 × ceil(width/32) × ceil(height/32))`. The kwin-mcp agent viewed 624×632 (480), 1340×898 twice (1462 each) and 1040×620 (792) in Krita. The ydodesk agent viewed no images.

This estimates tool payload cost. It excludes JSON-RPC envelopes, model reasoning, conversation history, orchestration code and independent verification. One run per version cannot separate agent strategy from tool behavior.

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
