# ydodesk documentation

[Russian edition](../ru/README.md) · [Project home](../../README.md)

## First session

Download the [DEB or RPM](https://github.com/Ferrociraptus/ydodesk/releases/latest) for x86-64 or build from source below. Follow [Getting started](../../README.md#getting-started) for package commands. To teach your agent when to use the installed CLI, run the following command in your project. Add `-g` for a user-wide installation. The installer uses Node.js. The skill loads `ydodesk --skill` on demand and grants no desktop permissions.

```sh
npx skills add Ferrociraptus/ydodesk --skill ydodesk
```

For CI artifacts, package installation and checksums see [Linux packages](PORTABILITY.md#packages).

For several actions in one application, start with `ydodesk --skill=js`. See [execution modes](SESSIONS.md) and [benchmark methodology](BENCHMARK.md).

Run these commands from the repository root in your graphical session with Rust installed.

```sh
cargo install --path . --locked
ydodesk --skill
ydodesk capabilities
ydodesk status
ydodesk snapshot
ydodesk apps
```

Choose the target PID from `apps`. Find a control using `ydodesk find PID --state focused`. Copy the complete ID into `ydodesk inspect ID`. Use `ydodesk read ID --limit 80` for content or `ydodesk wait ID --text 5` for an exact expected result. The examples use placeholders. Check the target before invoking any action.

## Using ydodesk

[Desktop backends, icon hints and pixel checks](BACKENDS.md)

- [Desktop sessions](SESSIONS.md) covers references, scripts, events, app launch, drawing and the Krita comparison.

- [Real portal tests](PORTAL_TESTS.md) cover input and capture with KCalc in isolated KDE, GNOME and Sway sessions.

- [Advanced automation](AUTOMATION.md) covers window search, placement, keyboard and pointer gestures, optional image matching and compatibility with kdotool and RustAutoGUI.

- [Windows and workspaces](WINDOWS.md) explains per-desktop setup, available actions and isolated compositor tests.

- [User guide](GUIDE.md) covers installation, command arguments, JSON Lines, MCP stdio, permissions and troubleshooting.
- [Portability](PORTABILITY.md) covers Fedora releases, other Linux distributions, application support, musl builds and measured costs.
- [Architecture](DESIGN.md) explains how the tool selects an interface, limits concurrency and verifies targets.

## Research and proposed extensions

- [Linux tools and MCP servers](ALTERNATIVES.md) compares eight projects and explains which techniques ydodesk adopted.

- [Wayland capabilities](RESEARCH.md) compares desktop environments, protocols and portal grants.
- [Desktop control](CONTROL.md) examines events, scoped searches, tables, workspaces and input.
- [Shared services](INTEGRATIONS.md) evaluates standard interfaces for media, applications, files, audio, power and clipboard access.

For the commands available in your build, run `ydodesk --help`. Research proposals may describe features outside the current release.
