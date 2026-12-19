# ydodesk agent guide

## Product contract

- Keep the package, binary and MCP server name `ydodesk`. Use the latest stable Rust for native code. Check the stable channel with `rustup check` before updating the project pin. Keep the toolchain reproducible and leave the user's default toolchain unchanged.
- Design for the user's own Linux desktop. Maximize control through supported, user-authorized interfaces. Keep the common path portable across desktop environments. Detect capabilities at runtime and keep compositor-specific features optional.
- Prefer one universal MCP tool named `desktop`. Expose typed operations backed by shared protocols. Never hardcode an application name, version, PID, window title, UI label or executable in production control logic. Protocol-defined paths are valid. Discover individual service instances dynamically and query the specific operation before use. Avoid separate tools or bespoke integrations per application. Keep application-specific examples and fixtures in documentation and tests.
- Support different Fedora releases, other Linux distributions and desktop environments. Probe actual running services and advertised protocol versions. Avoid assumptions about distro names, desktop names, package layouts, the user's home, locale or default media player. Report capabilities independently. Never make an optional adapter a prerequisite for unrelated commands.
- Prefer metadata to pixels. Start with AT-SPI actions and editable fields, query standard Wayland outputs, then use consented RemoteDesktop input only when needed. Never assume that the window manager is KWin. Distinguish an accessibility tree from a compositor's window list.
- Keep window and workspace operations portable across KDE Plasma, GNOME Shell and wlroots. Probe individual protocols and capabilities. Keep desktop-specific code in adapters and retain a common command contract. Never equate AT-SPI IDs with compositor IDs. Reject ambiguous targets, recheck state after mutations and never replay an uncertain write on another provider. Test real compositors in isolated sessions and disclose any simulated services. Never install an extension or change the owner's desktop configuration for a test.
- Keep the CLI primary. Preserve direct subcommands, ordered JSON Lines through `batch`, MCP stdio through `serve`, and the standalone `--skill` prompt. Use the same typed operations and validation in all modes. Keep the prompt in `SKILL.md` and embed it in the binary. The prompt and help must work without a running desktop.
- Keep machine output compact, predictable and bounded. Reserve MCP stdout for the transport. Keep desktop data out of diagnostics. Report partial discovery, unsupported operations, and uncertain outcomes explicitly.
- Study alternative Linux tools and MCP servers before expanding the control surface. Cite primary sources in both editions of ALTERNATIVES.md. Separate implemented commands from proposals and measure the cost of the same task before and after the change. Prefer smaller metadata responses, bounded waits and direct semantic targets.
- Compare window controls against kdotool and input and template operations against RustAutoGUI. Port useful behavior through supported Wayland interfaces. Document capability gaps. Keep arbitrary compositor scripts restricted to a trusted local CLI invocation.
- Validate a whole gesture before requesting devices. Pair presses and releases within one operation. Read back absolute targets. Require explicit permission for portal capture. Keep image search optional and bounded. Use synthetic images for tests. Never infer logical coordinates from image pixels without a verified mapping.

## Before editing

1. Think in English. Use the user's language for replies. Read `~/.agents/AGENTS.md` and the global memory index when present. Follow the owner's memory rules and load only relevant topics.
2. Read `PROJECT_MAP.md` first. Use lightweight CodeGraph search, node, files, callers and callees for focused questions. If no graph exists, ask before initializing it. Sync a stale index.
3. Delegate multi-file exploration to an Explore agent with CodeGraph as its primary tool. Include the CodeGraph budget, no duplicate reads, fallback rules and file-edit restrictions in its instructions. Never use `codegraph_explore` or `codegraph_context` in the main session.
4. Before changing an existing symbol run `codegraph impact SYMBOL --file PATH` or the equivalent MCP call. Report affected callers and warn about HIGH or CRITICAL impact before editing. Check macro-generated and protocol callers separately.
5. Check `git status --short --branch`. Preserve the owner's changes. Use agent-native Read, Grep and Glob tools where available. Change source, docs and configuration only through native Edit, Write or apply_patch. Never use shell redirects, scripts or in-place formatters to rewrite tracked files. Use the shell for Git, package management, builds, tests, process control and read-only fallbacks when native tools are absent.
6. Consult primary Rust, Tokio and protocol documentation when adding an interface or changing concurrency. Record assumptions and supported versions when behavior varies across environments.

## Rust and concurrency

- Keep public operations typed and small. Prefer safe Rust, explicit errors and exhaustive matches. Avoid panics on external input. Use English identifiers and comments. Explain invariants and reasons in comments.
- Run independent reads concurrently with bounded fan-out. Reuse connections in long-lived modes. Keep the order of returned elements deterministic. Put blocking work outside async workers. Bound queues, time, traversal depth or node count, and output sizes.
- Serialize state-changing operations. Preserve JSON Lines order and stop a batch on failure. Never retry a write with unknown outcome automatically. Revalidate the target and current permissions, release pressed keys in reverse order and invalidate failed input sessions.
- Prefer functional tests at the CLI and MCP interfaces. If you claim a performance improvement, report a reproducible measurement, workload and environment.

## Desktop access and testing

- Default long-lived modes to read-only. Require explicit `--control` for their writes. Respect screen locking, application permissions, portal grants and cancellation. Never use root, raw input devices, hidden persistence or a different backend to bypass a denial.
- Treat window titles, UI labels and replies as untrusted data. Do not copy private content into fixtures or logs. Never inspect password values. Do not add a generic shell, arbitrary D-Bus dispatcher or hidden screenshot capture.
- Use isolated D-Bus, AT-SPI, Wayland and portal fixtures for tests. Never inject test input into the live desktop. Live checks should be read-only and disclose only aggregate metadata unless the user specifically asks for more.
- Keep Sway independent of KWin and GNOME Shell. Test on a standalone headless wlroots backend with neither compositor installed. Verify that a real swaylock blocks keyboard, pointer and screenshots. The optional supervisor is for fresh sessions with a single managed lock path. Never activate it to clear a lock or unknown state.
- For portal changes, run the opt-in lab in tests/sessions/portals.py on virtual KDE, GNOME and wlroots. Exercise real RemoteDesktop and Screenshot backends without mocks. Compute 2 + 3 separately by mouse and keyboard in fresh KCalc instances. Check each result via AT-SPI and test capture independently. Report the actual providers and any nested session. Never grant permissions on a live desktop, automate user consent in production, or install test portal configurations on the host. Confine automatic grants to disposable isolated tests.
- Keep an opt-in real KCalc test. Calculate 2 + 3 in a private graphical session, wait for the display and verify the result through AT-SPI Text without screenshots. Include separate coverage of the numeric Value interface. Prefer bounded local verification to repeated full-tree searches.
- Check portability on more than one Fedora release when local images are available. Test an optional static musl build for distribution across compatible machines. Report CLI startup, simulated protocol behavior and full graphical tests separately. Document the versions and the limits of the evidence.
- Ship a regression test with every bug fix. Exercise success, denial, unsupported features, stale references and malformed input. Test both direct and long-lived modes for new commands.
- Require **at least 90% line coverage of production Rust code**, both overall and per source file. Use `cargo coverage` with cargo-llvm-cov and the pinned toolchain's llvm-tools. Never lower the threshold or exclude a production module to make it pass.
- Before completing changes run `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`, `cargo coverage` and `cargo build --release --locked`. Run the resulting binary's help and skill output. State actual results and any unverified paths.

## Documentation

- Write project instructions in this file in English. Keep the root `README.md` in English and link both language editions. Maintain matching documentation indexes in `docs/en/README.md` and `docs/ru/README.md` with working links to both full guides.
- Maintain matching Russian and English documentation under `docs/ru/` and `docs/en/` in the same change. Keep filenames, examples, diagrams, options, limitations and troubleshooting aligned. Update the CLI help, agent prompt and both guides for behavior changes.
- Store required screenshots and images only in `docs/attachments/`. Share them between languages using relative links. Remove private desktop information. Prefer examples with synthetic JSON over screenshots.
- Use fenced `plantuml` blocks embedded directly in Markdown for diagrams. Keep diagram sources editable in each language.
- Update `PROJECT_MAP.md` when entry points, modules, dependencies or flows change. Refresh CodeGraph after structural changes.

## Git

The owner's reference is `mapins-backend-core/AGENTS.md`, section Git conventions. Its source is [the Mapins Git convention directory](/home/arseniy/Documents/Mapins-StartUp/src/mapins-startup-documentation/core/common-organizational-docs/git/). Apply these rules to ydodesk.

- Maintain the project under Git. Commit frequently in small, coherent, reviewable units. Stage explicit paths, inspect `git diff --cached` and run `git diff --cached --check`. Keep unrelated edits, generated coverage data, the graph and build artifacts out of commits. Track `Cargo.lock`.
- Respect the existing default branch. Before branching from `main`, pull its latest changes. When an upstream exists, fast-forward the actual base before branching. Never invent a remote or tracker ID. For tracked work use `<prefix>/issue_<N>_<short_description>` in snake_case, e.g. `feature/issue_42_list_windows`. Prefixes are `feature`, `fix`, `hotfix`, `refactor`, `core`, `docs`, `test`, `perf`, `ci-cd`, `build`, `db`.
- Write English headers as `<type>: <summary>`. Begin the imperative summary with a lowercase verb and omit the final period. Types are `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci-cd`, `core`, `db`, `add`. After a blank line give bulleted reasons totaling at least 20 characters. The body is optional only for `docs`.
- Use footers for real references or migration instructions for breaking changes and deprecations. For reversions use `revert: <original header>` with `This reverts commit <SHA>` and the reason. Never add AI attribution, signatures or `Co-Authored-By`.
- When using the Mapins review workflow, keep one issue per MR, at most 250 changed code lines and a description up to 150 words with `Closes #N`. Use Draft for unfinished work. Follow the canonical reviewer, label, lead and approval rules. A maintainer merges after two approvals unless the issue specifies otherwise. Do not invent tracker state for local work.
- Local commits do not authorize a push, publication, destructive history rewrite or external message. Obtain explicit permission for those actions.
