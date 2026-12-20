# Проверка ввода и захвата на виртуальных рабочих столах

[English](../en/PORTAL_TESTS.md) · [Руководство](GUIDE.md) · [Сценарий проверки](../../tests/sessions/portals.py)

**Во всех трёх окружениях клавиатура и мышь по отдельности дали 5 в свежем экземпляре KCalc.** Сценарий запускает собранный CLI ydodesk и длительный процесс batch с правом управления. В Sway ввод идёт напрямую через виртуальные устройства Wayland. KDE и GNOME используют [RemoteDesktop](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html). Состояния `2`, `2+`, `2+3` и `5` проверяются командами `wait` и `read` через AT-SPI Text редактируемого поля. Для поиска кнопок и проверки результата изображения не нужны. В KDE и GNOME отдельный запрос [Screenshot](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Screenshot.html) должен вернуть свежий, декодируемый, неоднородный PNG. Так проверяется одиночный снимок. Непрерывную передачу ScreenCast не проверяли.

| Сеанс | Ввод и захват | Мышь / клавиатура | PNG | Полный / компактный JSON в байтах |
|---|---|---|---|---|
| Fedora 44, виртуальный KWin 6.8.4, KCalc 26.12.0 | xdg-desktop-portal 1.22.1, KDE 6.8.4 | 5 / 5 | 1024 × 768 | 4747 / 2327 |
| Debian 13, GNOME Shell 48.7 без монитора, KCalc 25.04.0 | xdg-desktop-portal 1.20.3, GNOME 48.0 | 5 / 5 | 1024 × 768 | 4659 / 2283 |
| Debian 13, Sway 1.10.1 на wlroots 0.18.2 без монитора, KCalc 25.04.0 | Wayland, wlr-screencopy v3 без порталов | 5 / 5 | 1280 × 720 и область 509 × 351 | 4615 / 2261 |

**Как читать результаты.** KDE и GNOME сообщили маску 7 и предоставили оба запрошенных устройства. Для Sway сценарий требует отсутствия обоих порталов. Сценарий сравнил одни и те же 22 ID для `find PID --role button --state showing --limit 50` с флагом `--compact` и без него. Размер UTF-8 учитывает перевод строки. Длина PID влияет на итог. Сокращение примерно на 51% относится к этому ответу.

**Изоляция и права.** Запускайте проверку от обычного пользователя с доверенными исполняемыми файлами. Явный тестовый флаг разрешает сценарию работать с диалогами портала виртуального сеанса, в том числе через AT-SPI. Сценарий создаёт отдельные домашний каталог, сокет Wayland, каталог исполнения и шину D-Bus. Он очищает унаследованные переменные и проверяет процесс клиента перед действиями в диалоге. Здесь используются реальные службы доступности, блокировки и порталов. В [отдельном тесте окон](WINDOWS.md) используется тестовая служба блокировки. Не направляйте тестовые клиенты в рабочий сеанс и не устанавливайте конфигурации стенда на основную систему.

- В тесте KCalc один экран с масштабом 1 и полноэкранное окно с началом координат в нуле. Перед использованием центров кнопок из `find --compact --bounds` проверяются активный PID, ID и геометрия окна. KDE и GNOME проверяют абсолютное перемещение. В Sway программа wev проверяет логические пиксели (103, 207) и (703, 411), относительное движение, прокрутку, Ctrl+A и ввод Unicode. Переносить координаты на другую конфигурацию нельзя.
- В GNOME расширение проекта в контейнере сообщает состояние окон и пользовательский режим, если службы блокировки не сообщили состояние. Виртуальные устройства инициализируются до запуска Qt. Для выбора всего экрана и подтверждения используются [сочетания GNOME 48](https://github.com/GNOME/gnome-shell/blob/gnome-48/js/ui/screenshot.js).
- Sway предоставляет [wlr-screencopy](https://wayland.app/protocols/wlr-screencopy-unstable-v1). В контейнере отсутствуют KWin, GNOME Shell, grim и slurp. Сценарий сравнивает каждый пиксель области с фрагментом полного кадра, проверяет права 0600 и поиск шаблона 32 × 32 в памяти без нового PNG. Клиент wev подтверждает абсолютное перетаскивание. После блокировки swaylock мышь, клавиатура и захват недоступны.
- После проверки KCalc в том же сеансе Sway подключается второй виртуальный выход. Первый работает при 1280 × 720, 125%, с логической областью 1024 × 576 от (−1024, 64). Второй работает при 1440 × 900, 150%, с областью 960 × 600 от (0, −32). Открытая сессия ввода учитывает новую раскладку. На каждом выходе полноэкранный wev проверяет пять точек с отклонением от центра менее 0,01 логической единицы, включая переход через границу. Затем swaybg выводит тестовый фон. Три снимка области на каждом экране сравниваются с соответствующим полным кадром без допуска расхождений. Проверяются отказы для пустого участка раскладки, неоднозначного выхода и выхода за границы. См. [примеры координат](AUTOMATION.md).

## Fedora KDE

Установите зависимости сборки, KWin, KCalc, AT-SPI, PipeWire, D-Bus, busctl, порталы XDG и KDE, Python 3 и Pillow. Запускайте из корня репозитория. Сценарий сам задаёт английский язык интерфейса.

```sh
cargo build --release --locked
python3 tests/sessions/portals.py kde target/release/ydodesk --approve-test-dialogs
```

## GNOME в Podman без прав root на хосте

Используйте новый контейнер без монтирования каталогов хоста, проброса дисплея или шины. Сначала установите [целевую платформу musl](PORTABILITY.md). Для Sway создайте отдельный контейнер. Настройки GNOME находятся в [gnome-portals.conf](../../tests/sessions/gnome-portals.conf).

```sh
cargo build --release --locked --target x86_64-unknown-linux-musl
box="ydodesk-portals-$$"
podman run -d --name "$box" docker.io/library/debian:trixie-slim sleep 10800
podman exec "$box" apt-get update
podman exec -e DEBIAN_FRONTEND=noninteractive "$box" apt-get install -y --no-install-recommends \
  gnome-shell gnome-session-bin dbus-daemon dbus-x11 dbus-user-session \
  systemd systemd-sysv libpam-systemd libgl1-mesa-dri libglib2.0-bin \
  fonts-dejavu-core python3-pil at-spi2-core kcalc qt6-wayland pipewire wireplumber \
  xdg-desktop-portal xdg-desktop-portal-gnome xdg-desktop-portal-gtk \
  pkg-config cmake ninja-build g++ libsdbus-c++-dev libxkbcommon-dev libwayland-dev wayland-protocols
podman exec "$box" useradd -m tester
podman exec "$box" mkdir -p /run/dbus /etc/xdg/xdg-desktop-portal /usr/share/gnome-shell/extensions
podman exec "$box" dbus-uuidgen --ensure=/etc/machine-id
podman exec "$box" dbus-daemon --system --fork --nopidfile
podman exec -d "$box" /usr/lib/systemd/systemd-logind
podman cp target/x86_64-unknown-linux-musl/release/ydodesk "$box":/ydodesk
podman cp tests/sessions/portals.py "$box":/opt/portals.py
podman cp bridges/gnome/ydodesk@local "$box":/usr/share/gnome-shell/extensions/ydodesk@local
podman cp tests/sessions/gnome-portals.conf "$box":/etc/xdg/xdg-desktop-portal/
podman exec -u tester "$box" python3 /opt/portals.py gnome /ydodesk --approve-test-dialogs
```

## Самостоятельный Sway в новом контейнере

Используйте [musl](PORTABILITY.md) и Podman без прав root на хосте. KCalc служит только тестовым клиентом. Композитор запускается с виртуальным экраном и программным рендерингом без родительского композитора и сокетов хоста. Если проверяли GNOME, удалите его тестовый контейнер перед повторным использованием переменной.

```sh
cargo build --release --locked --target x86_64-unknown-linux-musl
box="ydodesk-sway-$$"
podman run -d --name "$box" docker.io/library/debian:trixie-slim sleep 5400
podman exec "$box" apt-get update
podman exec -e DEBIAN_FRONTEND=noninteractive "$box" apt-get install -y --no-install-recommends \
  sway swaylock dbus-daemon dbus-x11 dbus-system-bus-common systemd libgl1-mesa-dri \
  libglib2.0-bin fonts-dejavu-core python3-pil at-spi2-core kcalc qt6-wayland procps wev swaybg
podman exec "$box" useradd -m tester
podman exec "$box" mkdir -p /run/dbus
podman exec "$box" dbus-uuidgen --ensure=/etc/machine-id
podman exec "$box" dbus-daemon --system --fork --nopidfile
podman cp target/x86_64-unknown-linux-musl/release/ydodesk "$box":/ydodesk
podman cp tests/sessions/portals.py "$box":/opt/portals.py
podman exec -u tester "$box" python3 /opt/portals.py sway /ydodesk --approve-test-dialogs
```

## Результаты и очистка

Проверьте строки `JS RESULT mouse 5` и `JS RESULT keyboard 5`. Процесс JS читает дисплей по ID AT-SPI. В отдельной проверке на KDE и Sway тест получает ссылку на кнопку через `ui`, делает снимок элемента и проверяет размеры фрагмента и закрытые права на файл. На GNOME обрезка по элементу пропускается. При наличии gst-launch-1.0 стенды KDE и GNOME также проверяют два чтения цвета после одного выбора экрана в ScreenCast. Установите PipeWire, WirePlumber и модули GStreamer PipeWire, base и good. Стенд не подтверждает восстановление разрешений портала между сеансами.

Для каждого окружения ожидаются восемь строк `RESULT`, одна `SHOT` и итоговая `PASS`. Таймаут диалога возможен при изменении подписей или недоступности поставщика. Проверьте журналы изолированного сеанса, активное окно и дерево доступности. В портальном режиме при сбое захвата проверьте каталог Pictures, PipeWire и выбранный портал. Успешная отправка ещё не подтверждает ввод. Если результат неизвестен, не повторяйте действие.

Временный профиль удаляется при выходе. После wlr в контейнере может остаться `/tmp/out.png`. После проверки удалите тестовый контейнер.

```sh
podman rm -f "$box"
```
