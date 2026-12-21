# Measuring desktop workflows

[Русский](../ru/BENCHMARK.md) · [Session guide](SESSIONS.md)

## Repeated desktop trials

Three full attempts per tool. Y denotes ydodesk CLI and K denotes kwin-mcp. The number identifies the round. A full run reached all 12 tasks, including unsuccessful attempts. All token counts are estimates.

| Run | Pass | Commands | All calls | Exchanges | PNGs | Image tokens | CLI stats | Total | Without stats | Seconds |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Y2 | 12/12 | 182 | 185 | 53 | 3 | 3606 | 0 | 14966 | 14966 | 592 |
| Y4 | 12/12 | 182 | 185 | 50 | 6 | 4070 | 20462 | 34980 | 14518 | 576 |
| Y6 | 12/12 | 241 | 247 | 48 | 7 | 4172 | 27488 | 48302 | 20814 | 758.6 |
| K3 | 11/12 | 166 | 180 | 49 | 17 | 5517 | 0 | 20921 | 20921 | 740.5 |
| K4 | 11/12 | 177 | 191 | 44 | 15 | 6114 | 0 | 22182 | 22182 | 578.3 |
| K5 | 11/12 | 163 | 182 | 49 | 17 | 7093 | 0 | 24006 | 24006 | 750.4 |

Mean ydodesk / kwin-mcp costs were 32,749 / 22,370 tokens, 201.7 / 168.7 task commands, 50.3 / 47.3 exchanges and 642.2 / 689.7 seconds. Verified outcomes were 36/36 and 33/36. Two CLI agents enabled --stats. Excluding those lines brings the CLI mean to 16,766 tokens. Y6 included a pause of about 200 seconds. Three observations cannot establish a stable speed advantage.

Each agent began without conversation history and could use screenshots. The CLI agents started with `ydodesk --skill`. The others used kwin-mcp 0.12.0 through its isolated stdio client. The tested ydodesk executable matched the Rust sources and embedded skills at `f032252` before the 0.1.2 version bump. Every run had a fresh offline Fedora 44 container, KWin 6.4.5 on Xvfb at 2000×1250, private D-Bus, AT-SPI and app profiles, and the same 12 tasks in order. Separate agents could run at the same time. The apps were the same but focus, startup dialogs and host load could vary.

We counted logged JSONL requests and MCP calls, including errors. Task commands include CLI schema queries. For parity the all-calls count also includes CLI process launches and skill reads or MCP connection and discovery. An exchange is a client write or poll and can cover several commands. Times include agent thinking and transport waits through the last task result, excluding shutdown. A K3 interruption accounts for about 274 seconds of its time. This measures the whole workflow, not backend latency.

Text uses `o200k_base` before filtering. The main total includes startup, tool output, optional CLI statistics and the estimated cost of each viewed PNG using the formula below. Server logs, JSON-RPC envelopes, host orchestration, reasoning and conversation history are outside the measurement. Subtracting diagnostic lines is an accounting comparison, not another trial.

Pass counts require verified outcomes. We checked saved text, copy SHA-256 and the dimensions, colors and arc positions of each saved KRA. Task 12 requires the tool itself to reject input after a focus change. A client deciding not to send the key does not prove that guard.

### Interrupted and pilot runs

| Run | Pass | Commands | All calls | Exchanges | PNGs | Image tokens | CLI stats | Total | Without stats | Seconds |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| K2 | 8/12 | 101 | 116 | 38 | 6 | 4155 | 0 | 18307 | 18307 | 854 |
| Y3 | 9/12 | 223 | 225 | 69 | 5 | 861 | 0 | 15732 | 15732 | 612.3 |
| Y5 | 9/12 | 146 | 148 | 36 | 6 | 4775 | 16696 | 29810 | 13114 | 1140.5 |

K2 locked during the save step after a long transport pause. Y3 stalled after task 9. Its KRA and final verification reply were present in the log. In Y5 a failed paste left 1 instead of 85. The tool reported an uncertain outcome and blocked further writes. The session later locked. The coordinator resumed stalled agents and stopped Y3 after prolonged inactivity. The replacement agent ran independently. No lock was bypassed.

Across the original four runs per tool after setup correction, counting every unconfirmed task as unsuccessful, ydodesk verified 42/48 (87.5%) and kwin-mcp 41/48 (85.4%). Their means were 23,872 / 21,354 tokens, 183.3 / 151.8 task commands, 52 / 45 exchanges and 730.2 / 730.8 seconds. These costs include incomplete workloads. In particular, fewer commands can mean a session stopped early.

The initial pilot lacked xwininfo for X11 coordinate mapping. Before scoring, we added the verified Fedora package to both environments. Pilot K1 verified 10 tasks. Its failed drawing contained only two colors. Pilot Y1 was stopped after a stall with nine confirmed tasks. Pilot measurements (K1 / Y1) were 73,474 / 28,185 tokens and 476 / 144 commands. Neither contributes to the means.

## Trial E after CLI optimization

A fresh agent with no prior history started with `ydodesk --skill` on build `f0d74e3`. It completed all 12 tasks on a separate copy of the KWin setup below. The reference is the earlier kwin-mcp 0.12.0 run. Both allowed screenshots. The agent chose its methods. Task boundaries are approximate because some exchanges spanned tasks.

| Task | kwin-mcp | CLI E | Text E | Images E ≈ | Seconds E |
|---|---:|---:|---:|---:|---:|
| 1. KCalc | 3 | 6 | 478 | 0 | 39 |
| 2. KCalc + KWrite | 3 | 4 | 426 | 0 | 11 |
| 3. 2 + 3 | 5 | 8 | 376 | 0 | 18 |
| 4. KWrite | 9 | 21 | 978 | 0 | 41 |
| 5. Dolphin | 16 | 16 | 739 | 0 | 28 |
| 6. Chrome | 13 | 10 | 558 | 0 | 40 |
| 7. Calc | 17 | 15 | 826 | 0 | 22 |
| 8. VLC | 9 | 12 | 442 | 0 | 13 |
| 9. Krita | 48 | 39 | 3197 | 4494 | 111 |
| 10. D1 → KCalc | 21 | 8 | 367 | 0 | 12 |
| 11. Cancel / Esc | 8 | 11 | 609 | 0 | 35 |
| 12. 85 → 86 | 11 | 11 | 421 | 0 | 18 |
| **Total** | **163** | **161** | **9417** | **4494** | **388** |

- The 161 commands include 15 schema requests, 29 keys commands and two window-search requests with diff. No nested scripts or transactions were used. A chord sequence counts as one command. The kwin-mcp count excludes 16 discovery calls. Counting batch startup and two skill reads gives 164 CLI requests vs 179 including connection and discovery for kwin-mcp. Task exchanges were 39 vs 48. Shutdown took another 4 s.
- JSONL requests cost 4,179 tokens and replies 5,238. Five viewed images added an estimated 4,494 using the method below (1300×871, 1000×800, 1340×898 and two at 540×540). Task traffic was 13,911 vs 14,520. Invocations and skills added 1,041 vs 5,488 for kwin-mcp discovery. Total payload was 14,952 vs 20,008 (−25.3%). A two-command lead in one run does not establish a repeatable advantage.
- Independent checks confirmed the KWrite content, Dolphin copy SHA-256 and six colored arcs in the 900×900 KRA. The agent read 17, 25, 42 and 84 through observe. For the calculator display it used type and verified 85 with keys. Transfer to editable fields was tested separately on an AT-SPI fixture. After target_lost the display still read 85 and after refocus it reached 86.

## Where CLI commands go

The old CLI run B sent 247 commands in 42 exchanges. The kwin-mcp run sent 163 task calls in 48 exchanges, plus 16 discovery calls outside that count. B’s 18 inline schema requests count as commands. A batch line, a tool call and a round trip each measure different work.

The largest gaps were focus recovery (+24), Calc (+14) and KWrite (+9). B sent 33 target commands, 14 window actions and nine binding checks. In task 12 it tried to clear and focus after losing the target. Six requests returned `rebind_required`. Some extra work was essential. The kwin-mcp agent checked focus itself and did not demonstrate guarded rejection.

C (`37e1df5`) added `switch` and skill guidance on `refocus`, grouped key input and bulk cell checks. Focus recovery took 12 commands instead of 35. But the agent requested every window’s title and geometry 14 times, costing 4,469 tokens vs B’s 1,274 for the same number of scoped and unscoped searches. It also corrected a black first stroke in Krita. D (`0c35429`) adds guidance on narrow window queries and explicit mouse buttons.

Task commands and estimated tokens with images, excluding startup and skill reads

| Task | kwin-mcp | CLI B | CLI C | B tokens | C tokens |
|---|---:|---:|---:|---:|---:|
| 1. KCalc | 3 | 8 | 6 | 560 | 873 |
| 2. KCalc + KWrite | 3 | 4 | 3 | 360 | 443 |
| 3. 2 + 3 | 5 | 9 | 12 | 374 | 633 |
| 4. KWrite | 9 | 18 | 13 | 890 | 1142 |
| 5. Dolphin | 16 | 21 | 12 | 791 | 652 |
| 6. Chrome | 13 | 12 | 10 | 405 | 962 |
| 7. Calc | 17 | 31 | 19 | 1588 | 1632 |
| 8. VLC | 9 | 14 | 10 | 359 | 275 |
| 9. Krita | 48 | 53 | 68 | 6389 | 8375 |
| 10. D1 → KCalc | 21 | 28 | 16 | 1009 | 893 |
| 11. Cancel / Esc | 8 | 14 | 9 | 709 | 803 |
| 12. 85 → 86 | 11 | 35 | 12 | 1129 | 643 |

Both new agents started with fresh context and CLI only. C passed 12/12 with 190 commands in 53 exchanges over 481 s. The 18,315 tokens comprised 13,983 for commands and replies, 989 for invocations and skills, and 3,343 for seven images. Compared with B, command count fell 23.1% and tokens rose 21.4%. Clipboard transfer failed in C. The agent read D1 and entered its value via type. Both new KRA files passed independent six-arc checks and both text files and copies matched.

D completed only tasks 1–9 in 604 s. On those same nine tasks B / C / D used 170 / 153 / 164 commands and 12,240 / 15,976 / 12,440 tokens including startup and images. D encountered a first-run wizard in Calc. Task 10 timed out waiting for 85. After a pause the session reported locked, preventing tasks 11–12. Exclude this partial trial from full-run totals.

## ydodesk CLI with the skill vs kwin-mcp

| Agent | Passed | Commands | Exchanges | Images / tokens ≈ | Total tokens ≈ | Seconds |
|---|---:|---:|---:|---:|---:|---:|
| kwin-mcp 0.12.0 | 11/12 | 163 | 48 | 4 / 4,196 | 20,008 | 531 |
| ydodesk CLI A (`--stats`) | 11/12 | 369 | 111+ | 0 / 0 | 66,432 | ≥909 |
| ydodesk CLI B | **12/12** | 247 | 42 | 5 / 3,120 | **15,087** | **433** |

In trial B on build `b78de32`, invocation and skill text cost 524 tokens, JSONL requests 4,787, replies 6,656 and images 3,120. That is 24.6% below kwin-mcp overall. Excluding startup and discovery the totals were almost equal (14,563 vs 14,520). An exchange could include several commands. B’s 42 exchanges exclude the skill read, batch startup and shutdown.

| Task B | Commands | Text | Images ≈ | Seconds |
|---|---:|---:|---:|---:|
| 1. KCalc | 8 | 560 | 0 | 37 |
| 2. KCalc + KWrite | 4 | 360 | 0 | 7 |
| 3. 2 + 3 = 5 | 9 | 374 | 0 | 18 |
| 4. KWrite | 18 | 890 | 0 | 27 |
| 5. Dolphin | 21 | 791 | 0 | 26 |
| 6. Chrome | 12 | 405 | 0 | 10 |
| 7. Calc | 31 | 1588 | 0 | 65 |
| 8. VLC | 14 | 359 | 0 | 12 |
| 9. Krita | 53 | 3269 | 3120 | 136 |
| 10. D1 → KCalc | 28 | 1009 | 0 | 20 |
| 11. Cancel / Esc | 14 | 709 | 0 | 22 |
| 12. 85 → 86 | 35 | 1129 | 0 | 53 |

B passed all checks. In both CLI runs the KWrite file passed verification, the Dolphin copy matched by SHA-256 and the agent keyed in the value read from D1 after paste failed. Both KRA files showed six colored arcs with curvature checked at x = 350, 450, 550. B confirmed 85 after `target_lost` and 86 after restoring focus. B viewed five images in Krita (1000×750, 1340×898, 245×140, 686×390 ×2).

### How to read the CLI comparison

Two new agents started with `ydodesk --skill` in separate copies of the offline desktop described below. They chose their own methods, including whether to view images. The earlier kwin-mcp prompt encouraged verification without a screenshot where possible in task 9, but allowed screenshots. That agent viewed four. This compares workflows, not the isolated effect of one code change.

We counted the CLI invocation, skill text, every JSON line sent and every response before filtering with `o200k_base`. Viewed PNGs use the image estimate below. Agent reasoning, container commands and host wrappers are excluded. The comparison uses the previous kwin-mcp result including discovery. The MCP schema is **not charged to the CLI**. In a separate replay, ydodesk MCP discovery fell from 8,161 to 364 tokens (−95.5%) by listing command names and loading detailed schemas on demand.

Agent A enabled `--stats`. Its stderr alone cost 42,137 tokens on top of 24,295 for commands, skills and replies. The agent submitted 369 lines and received 368 replies across two batches. One queued line went unanswered after a failed image read. The saved 900×900 Krita file had six nested colored arcs. After focus loss, input was rejected and 85 remained unchanged. The last logged reply was `invalid_target`. Recovery to 86 was never confirmed. Time includes waiting for a stalled exchange. We then clarified profiling overhead, spreadsheet queries and region capture in the skill before B.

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
