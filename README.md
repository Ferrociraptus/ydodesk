# ydodesk

[Русский](docs/ru/GUIDE.md) · [English](docs/en/GUIDE.md) · [Исследование](docs/ru/RESEARCH.md) · [Research](docs/en/RESEARCH.md)

**Управление Linux-десктопом по метаданным.** Rust CLI и локальный MCP-сервер находят элементы через AT-SPI, читают параметры мониторов через Wayland и запрашивают ввод через XDG Desktop Portal. Для поиска и действий не нужны снимки экрана, root или расширения KWin.

**Control a Linux desktop through metadata.** A Rust CLI and local MCP server discover controls through AT-SPI, read Wayland output modes and request input through XDG Desktop Portal. No screenshots, root access or KWin extensions are required.

## Быстрый старт / Quick start

В терминале графического сеанса из корня проекта выполните следующие команды.

Run these commands from the project root in a graphical session terminal.

```sh
cargo install --path . --locked
ydodesk --skill
ydodesk status
ydodesk outputs
ydodesk apps
```

Выберите PID из `apps` и подставьте его вместо `1234`. Используйте имя кнопки из своего интерфейса.

Replace `1234` with a PID from `apps` and use the label shown in your interface.

```sh
ydodesk windows --pid 1234
ydodesk find 1234 --role button --name Save --limit 5
```

Для элемента с `readable` выполните `ydodesk read ID --limit 80`. Получите текст или числовое значение, не читая содержимое других полей.

For a result with `readable`, use `ydodesk read ID --limit 80` to retrieve text or a numeric value from that element only.

| Режим / Mode | Команда / Command | Доступ / Access |
|---|---|---|
| Одна операция / Single operation | `ydodesk act ID ACTION` | Сразу вызывает действие / Invokes the action immediately |
| JSON Lines | `ydodesk batch` | Чтение / Read only |
| MCP stdio | `ydodesk serve` | Чтение / Read only |
| Изменения / Changes | `ydodesk batch --control` · `ydodesk serve --control` | Разрешает изменения и запрос ввода / Enables writes and input requests |

**Важно.** `windows` показывает объекты верхнего уровня AT-SPI. Некоторые приложения не публикуют интерфейс. `text` заменяет всё содержимое поля. Клавиатура и мышь действуют глобально. Подключайте режим управления только к доверенному клиенту.

**Important.** `windows` lists AT-SPI top-level objects. Some applications expose no usable tree. `text` replaces the entire field. Keyboard and mouse commands affect global focus. Only enable control for a trusted client.

## Документация / Documentation

| Русский | English |
|---|---|
| [Установка, команды, MCP, ошибки](docs/ru/GUIDE.md) | [Setup, commands, MCP and troubleshooting](docs/en/GUIDE.md) |
| [Архитектура и проверка](docs/ru/DESIGN.md) | [Architecture and verification](docs/en/DESIGN.md) |
| [Wayland и разные окружения](docs/ru/RESEARCH.md) | [Wayland across desktop environments](docs/en/RESEARCH.md) |

[Agent instructions](AGENTS.md) · [Project map](PROJECT_MAP.md) · [Embedded prompt](SKILL.md)

## Проверки / Checks

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
rustup component add llvm-tools-preview
cargo install cargo-llvm-cov --locked
cargo coverage
cargo build --release --locked
```

Для тестов нужны `dbus-daemon` и право создавать локальные Unix-сокеты. Порог покрытия строк — 90% всего кода и каждого рабочего файла.

Tests require `dbus-daemon` and local Unix socket creation. Coverage must reach 90% of lines overall and in each production file.
