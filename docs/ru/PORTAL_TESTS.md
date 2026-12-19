# Проверка реальных порталов на виртуальных рабочих столах

[English](../en/PORTAL_TESTS.md) · [Руководство](GUIDE.md) · [Сценарий проверки](../../tests/sessions/portals.py)

**Во всех трёх окружениях клавиатура и мышь по отдельности дали 5 в свежем экземпляре KCalc.** Сценарий запускает собранный CLI ydodesk и длительный процесс batch с правом управления. Весь ввод в калькулятор идёт через [RemoteDesktop](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html). Состояния `2`, `2+`, `2+3` и `5` проверяются командами `wait` и `read` через AT-SPI Text редактируемого поля. Для поиска кнопок и проверки результата изображения не нужны. Отдельный запрос [Screenshot](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Screenshot.html) должен вернуть свежий, декодируемый, неоднородный PNG. Так проверяется одиночный снимок. Непрерывную передачу ScreenCast не проверяли.

| Сеанс | Поставщики порталов | Мышь / клавиатура | PNG | Полный / компактный JSON в байтах |
|---|---|---|---|---|
| Fedora 44, виртуальный KWin 6.8.4, KCalc 26.12.0 | xdg-desktop-portal 1.22.1, KDE 6.8.4 | 5 / 5 | 1024 × 768 | 4747 / 2327 |
| Debian 13, GNOME Shell 48.7 без монитора, KCalc 25.04.0 | xdg-desktop-portal 1.20.3, GNOME 48.0 | 5 / 5 | 1024 × 768 | 4659 / 2283 |
| Debian 13, Sway 1.10.1 на wlroots 0.18.2 без монитора, KCalc 25.04.0 | xdg-desktop-portal 1.20.3, hyprland-input и wlr 0.7.1 | 5 / 5 | область 800 × 600 | 4615 / 2261 |

**Как читать результаты.** Оба интерфейса портала сообщили версию 2. Маски доступных устройств равны 7, 7 и 3. Во всех сеансах предоставлены оба запрошенных бита. Сценарий сравнил одни и те же 22 ID для `find PID --role button --state showing --limit 50` с флагом `--compact` и без него. Размер UTF-8 учитывает перевод строки. Длина PID влияет на итог. Сокращение примерно на 51% относится к этому ответу.

**Изоляция и права.** Запускайте проверку от обычного пользователя с доверенными исполняемыми файлами. Явный тестовый флаг разрешает сценарию работать с диалогами портала виртуального сеанса, в том числе через AT-SPI. Сценарий создаёт отдельные домашний каталог, сокет Wayland, каталог исполнения и шину D-Bus. Он очищает унаследованные переменные и проверяет процесс клиента перед действиями в диалоге. Здесь используются реальные службы доступности, блокировки и порталов. В [отдельном тесте окон](WINDOWS.md) используется тестовая служба блокировки. Не направляйте тестовые клиенты в рабочий сеанс и не устанавливайте конфигурации стенда на основную систему.

- На стенде один экран с масштабом 1 и полноэкранное окно с началом координат в нуле. Перед использованием центров кнопок из `find --compact --bounds` проверяются активный PID, ID и геометрия окна. KDE и GNOME проверяют абсолютное перемещение. В Sway используется относительное перемещение от края виртуального экрана. Переносить координаты на другую конфигурацию нельзя.
- В GNOME расширение проекта в контейнере сообщает состояние окон и пользовательский режим, если службы блокировки не сообщили состояние. Виртуальные устройства инициализируются до запуска Qt. Для выбора всего экрана и подтверждения используются [сочетания GNOME 48](https://github.com/GNOME/gnome-shell/blob/gnome-48/js/ui/screenshot.js).
- [xdg-desktop-portal-wlr](https://github.com/emersion/xdg-desktop-portal-wlr) предоставляет только Screenshot и ScreenCast. Сценарий выделяет область в slurp перетаскиванием через портал. Сценарий проверяет отсутствие KWin и GNOME Shell. После подтверждения реальной блокировки от swaylock 1.8.2 ydodesk обязан отклонить ввод с клавиатуры, клик и захват экрана. Окно KCalc и ввод обрабатывает Sway. Отдельный [поставщик hyprland-input](https://github.com/sophronesis/xdg-desktop-portal-hyprland-input/tree/8c935f790539074f18a4c422dae12a4dc83d59cd) автоматически разрешает ввод клиентам шины. **Используйте его только в отдельном одноразовом контейнере.** На стандартной связке Sway и wlr без дополнительного поставщика проверка ввода не пройдёт.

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

Используйте [musl](PORTABILITY.md) и Podman без прав root на хосте. KCalc служит только тестовым клиентом. Композитор запускается с виртуальным экраном и программным рендерингом без родительского композитора и сокетов хоста. Изучите закреплённую версию поставщика ввода перед сборкой. [sway-portals.conf](../../tests/sessions/sway-portals.conf) предназначен только для одноразового стенда. Если проверяли GNOME, удалите его тестовый контейнер перед повторным использованием переменной.

```sh
cargo build --release --locked --target x86_64-unknown-linux-musl
box="ydodesk-sway-$"
podman run -d --name "$box" docker.io/library/debian:trixie-slim sleep 5400
podman exec "$box" apt-get update
podman exec -e DEBIAN_FRONTEND=noninteractive "$box" apt-get install -y --no-install-recommends \
  sway swaylock dbus-daemon dbus-x11 dbus-system-bus-common systemd libgl1-mesa-dri \
  libglib2.0-bin fonts-dejavu-core python3-pil at-spi2-core kcalc qt6-wayland pipewire \
  wireplumber xdg-desktop-portal xdg-desktop-portal-gtk xdg-desktop-portal-wlr grim slurp procps \
  pkg-config cmake ninja-build g++ libsdbus-c++-dev libxkbcommon-dev libwayland-dev wayland-protocols
podman exec "$box" useradd -m tester
podman exec "$box" mkdir -p /run/dbus /etc/xdg/xdg-desktop-portal
podman exec "$box" dbus-uuidgen --ensure=/etc/machine-id
podman exec "$box" dbus-daemon --system --fork --nopidfile
podman cp target/x86_64-unknown-linux-musl/release/ydodesk "$box":/ydodesk
podman cp tests/sessions/portals.py "$box":/opt/portals.py
src=$(mktemp -d)
git clone https://github.com/sophronesis/xdg-desktop-portal-hyprland-input.git "$src"
git -C "$src" checkout --detach 8c935f790539074f18a4c422dae12a4dc83d59cd
podman cp "$src" "$box":/opt/hyprinput
podman exec "$box" chmod 755 /opt/hyprinput
podman exec -u tester "$box" cmake -S /opt/hyprinput -B /tmp/backend -G Ninja -DCMAKE_BUILD_TYPE=Release
podman exec -u tester "$box" cmake --build /tmp/backend -j 3
podman cp "$src"/data/hyprland-input.portal "$box":/usr/share/xdg-desktop-portal/portals/
podman cp tests/sessions/sway-portals.conf "$box":/etc/xdg/xdg-desktop-portal/
podman exec -u tester "$box" python3 /opt/portals.py sway /ydodesk --approve-test-dialogs
```

## Результаты и очистка

Для каждого окружения ожидаются восемь строк `RESULT`, одна `SHOT` и итоговая `PASS`. Таймаут диалога возможен при изменении подписей или недоступности поставщика. Проверьте журналы изолированного сеанса, активное окно и дерево доступности. При сбое захвата проверьте каталог Pictures, PipeWire и выбранный портал. Успешная отправка ещё не подтверждает ввод. Если результат неизвестен, не повторяйте действие.

Временный профиль удаляется при выходе. После wlr в контейнере может остаться `/tmp/out.png`. После проверки удалите тестовый контейнер. Временная копия исходников остаётся на машине сборки по пути `$src`.

```sh
podman rm -f "$box"
```
