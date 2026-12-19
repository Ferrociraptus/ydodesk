# Окна и виртуальные рабочие столы

[English](../en/WINDOWS.md) · [Руководство](GUIDE.md) · [Переносимость](PORTABILITY.md)

## Как выбрать ID

`windows` показывает объекты верхнего уровня AT-SPI. Используйте их ID для поиска доступных элементов интерфейса. `toplevels` показывает окна композитора. Используйте эти ID с `window`, `window-geometry`, `window-state` и `window-search --id`. Подробнее о [размещении, поиске и свойствах](AUTOMATION.md). У одного приложения может быть несколько окон. Одного PID или заголовка иногда недостаточно.

```sh
ydodesk status
ydodesk workspaces
ydodesk toplevels
ydodesk toplevels --titles
```

Проверьте `backend`, `items`, список `actions` нужного окна и признак `truncated`. Лимит составляет 256 окон. Заголовки выводятся по запросу и ограничены 160 символами или меньше. Некоторые протоколы передают их клиенту, даже если в выдаче они скрыты. Набор полей зависит от протокола. Отсутствие поля означает, что состояние неизвестно. Включайте `--titles` только по необходимости. При смене ID заново найдите окно.

Замените `ID` полным идентификатором окна композитора. Каждая команда ниже меняет состояние рабочего стола. Для переключения стола служит `workspace`. Для переноса окна — `window ID move`.

```sh
ydodesk window ID focus
ydodesk window ID maximize
ydodesk window ID unmaximize
ydodesk window ID minimize
ydodesk window ID restore
ydodesk window ID fullscreen
ydodesk window ID unfullscreen
ydodesk window ID move --workspace 2
ydodesk workspace 2
```

`restore` возвращает свёрнутое окно. `close` запрашивает закрытие и может вызвать диалог сохранения. Сначала убедитесь, что пользователь разрешил закрыть окно. Проверьте `verified:true` для окна или новый номер стола в `current` либо `active`. При `outcome_unknown` сначала изучите состояние. Запрос мог выполниться. Утилита не повторяет изменения автоматически.

Инструмент MCP называется `desktop`. В режиме batch передавайте внутренний объект отдельной строкой. Для изменений нужны `serve --control` или `batch --control`.

```jsonl
{"command":{"cmd":"toplevels","titles":false}}
{"command":{"cmd":"window","id":"ID","action":"move","workspace":2}}
{"command":{"cmd":"workspaces"}}
{"command":{"cmd":"workspace","number":2}}
```

## Как выбирается реализация

```plantuml
@startuml
start
if (Задан конкретный YDODESK_WM?) then (да)
  :Использовать только выбранную реализацию;
elseif (Задан SWAYSOCK?) then (да)
  :Sway IPC;
elseif (KWin владеет именем на шине?) then (да)
  :KWin 6;
elseif (GNOME Shell владеет именем на шине?) then (да)
  :Расширение GNOME Shell;
else (нет)
  :Подключить доступные протоколы Wayland;
endif
:Проверить цель и действие;
if (Запрошено изменение?) then (да)
  :Отправить один запрос и проверить результат;
endif
stop
@enduml
```

По умолчанию действует `YDODESK_WM=auto`. Значения `kwin`, `gnome`, `sway` и `wayland` выбирают одну реализацию. Во вложенном сеансе перед действием проверьте адреса сокетов и шины. Унаследованный `SWAYSOCK` может вести в родительский сеанс. При отказе или ошибке утилита не повторяет изменение через другой интерфейс.

| Окружение | Действия с окнами | Виртуальные столы |
|---|---|---|
| KDE Plasma 6 | [Встроенный сценарий KWin](../../src/wm/kwin.js) использует [API сценариев](https://develop.kde.org/docs/plasma/kwin/api/). Для каждого запроса он временно загружается и затем выгружается. Постоянный плагин не устанавливается | Штатный D-Bus для чтения количества и перехода на существующий номер начиная с 1 |
| GNOME Shell | Необязательное [расширение](../../bridges/gnome/ydodesk@local/extension.js) использует [Meta.Window](https://mutter.gnome.org/meta/class.Window.html). Смотрите `actions` нужного окна | Существующие номера начиная с 1. После переноса динамические столы могут исчезать или менять номера |
| Sway | [IPC](https://github.com/swaywm/sway/blob/master/sway/sway-ipc.7.scd) учитывает мозаичные и плавающие окна. Фокус, полноэкранный режим, перенос и закрытие используют числовой ID контейнера | Положительные номера Sway могут идти с пропусками. Переход на отсутствующий номер может создать стол. Именованные столы без положительного номера представлены как `null` |
| Другие композиторы, включая labwc | [wlr-foreign-toplevel-management](https://wayland.app/protocols/wlr-foreign-toplevel-management-unstable-v1) позволяет запрашивать фокус при одном устройстве ввода уровня seat, сворачивание, разворачивание и с v2 полноэкранный режим. Композитор может проигнорировать запрос. Без стабильных ID ydodesk отклоняет неоднозначные совпадения по приложению и заголовку, исключает закрытие и перенос | [ext-workspace-v1](https://wayland.app/protocols/ext-workspace-v1) передаёт флаг активации для каждого стола. Нумерация с 1 после сортировки по координатам и имени. Проверяйте `can_activate` и `active`. При нескольких активных столах `current:null`. Неоднозначные цели отклоняются |
| Wayland только для просмотра | [ext-foreign-toplevel-list-v1](https://wayland.app/protocols/ext-foreign-toplevel-list-v1) предоставляет ID и сведения о приложении с пустым `actions` | Доступность не зависит от поддержки окон |

`actions` показывает, какие запросы можно отправить. Для подтверждения результата требуется отдельное наблюдение. Клиент проверяет ID окна и действие, отправляет один запрос и локально проверяет итог. Иногда операция длится дольше ожидания. При смене заголовка идентификатор Wayland может устареть. Окно, созданное взамен прежнего с теми же данными, не всегда можно отличить.

## Настройка GNOME

Устанавливайте это [расширение Shell](https://gjs.guide/extensions/development/creating.html) только в доверенном локальном сеансе. После включения фиксированные операции с окнами и столами доступны клиентам, которые могут обращаться к Shell по сеансовой шине. Флаг CLI `--control` действует на клиентов MCP и batch самой утилиты. Он не ограничивает посторонние клиенты D-Bus. Расширение отклоняет запросы в режимах блокировки и входа. У него нет метода выполнения произвольного кода или команд.

Для первой установки выполните из корня проекта следующие команды. Если целевой каталог уже существует, проверьте его перед обновлением.

```sh
mkdir -p ~/.local/share/gnome-shell/extensions
cp -R bridges/gnome/ydodesk@local ~/.local/share/gnome-shell/extensions/
```

В Wayland завершите сеанс, войдите заново и выполните следующие команды.

```sh
gnome-extensions enable ydodesk@local
ydodesk workspaces
ydodesk toplevels
```

Отключить доступ можно через `gnome-extensions disable ydodesk@local`. В манифесте указаны версии 45–50. Изолированная проверка проведена на Shell 48.7. Остальные версии не проверялись.

## Самостоятельный Sway и swaylock

Sway запускается непосредственно на wlroots без KWin и GNOME Shell. На [изолированном стенде](PORTAL_TESTS.md) используется виртуальный экран. Для обычного рабочего стола сохраните настройки мониторов Sway. Для Screenshot нужны wlr и grim, для интерактивного выбора области также slurp. Для [нативного ввода](AUTOMATION.md) задайте `YDODESK_INPUT=wayland` для нужного процесса. В этом режиме поставщик RemoteDesktop не требуется.

**Этот режим подходит только для сеансов, где вы управляете всеми способами блокировки.** Начинайте с нового разблокированного сеанса. Направьте каждый запрос блокировки, включая простой и подготовку ко сну, через `ydodesk swaylock`. Служба не видит блокировки, запущенные независимо. Если это невозможно обеспечить, сохраните текущую схему блокировки. Служба не управляет сном, пробуждением и таймерами простоя. Не запускайте и не перезапускайте её для сброса ошибки блокировки.

Задайте переменную перед запуском Sway. Второй блок предназначен для конфигурации Sway. Подберите свободное сочетание клавиш. Обе команды доступны только в локальном CLI, вне MCP и batch.

```sh
export YDODESK_LOCKER=swaylock
exec sway
```

```text
exec ydodesk swaylock-service
bindsym $mod+Shift+l exec ydodesk swaylock
```

Используйте доверенный swaylock с поддержкой [ready-fd](https://github.com/swaywm/swaylock/blob/v1.8.2/main.c). Служба запускает его на переднем плане с пустой конфигурацией, чтобы исключить уход в фон. Она запрещает управление до запуска, ждёт подтверждения готовности и возвращает доступ только после штатного выхода подтвердившего готовность процесса. При сбое запуска или аварии управление останется запрещённым. Если службы нет, состояние неизвестно. Ошибка `lock_unconfirmed` **не подтверждает защиту экрана**. Сразу проверьте сеанс вручную. Служба привязана к сокету Wayland, команды удалённой разблокировки нет.

## Диагностика

- `gnome_extension_required` означает отсутствие расширения. При `script_unavailable` KWin не смог загрузить временный сценарий. Проверьте локальные ограничения и версию композитора.
- `backend_unavailable`, `windows_unavailable` и `workspaces_unavailable` означают отсутствие служб, сокетов или протоколов. Проверьте сеанс и выбранную реализацию. `invalid_backend` означает неверное значение переменной выбора.
- При `stale_id`, `ambiguous_window`, `ambiguous_workspace` и `unsupported_action` повторите наблюдение или выберите другое доступное действие. Не подставляйте окно с похожим заголовком.
- Для изменений нужна разблокировка, подтверждённая настроенной службой swaylock, службой ScreenSaver или, когда службы не сообщили состояние, расширением GNOME в пользовательском режиме. См. [проверки с реальными порталами](PORTAL_TESTS.md). В минимальных окружениях wlroots такой службы может не быть. Тогда `lock_state_unknown` блокирует запись. Тестовая служба ниже предназначена только для одноразовых сеансов.

## Как повторить изолированные проверки

Для KDE тест создаёт отдельную шину D-Bus, виртуальный KWin и временный домашний каталог. Он проверяет перенос, сворачивание, восстановление, фокус, разворачивание, полноэкранный режим, смену столов, сверяет результат калькулятора через AT-SPI и закрывает тестовое окно.

```sh
cargo test --locked --release --test kcalc -- --ignored --nocapture
```

Для остальных окружений сначала соберите [статический бинарник](PORTABILITY.md). Используйте одноразовый контейнер Debian 13 без подключения дисплея и сеансовой шины хоста. Следующие команды создают отдельный контейнер и устанавливают пакеты только в него.

```sh
podman run -d --name ydodesk-lab docker.io/library/debian:trixie-slim sleep 3600
podman exec ydodesk-lab apt-get update
podman exec -e DEBIAN_FRONTEND=noninteractive ydodesk-lab apt-get install -y --no-install-recommends gnome-shell gnome-session-bin dbus-daemon dbus-x11 libgl1-mesa-dri sway labwc libglib2.0-bin foot fonts-dejavu-core python3-gi python3-dbus python3-dbusmock
podman exec ydodesk-lab useradd --create-home tester
podman cp bridges/gnome ydodesk-lab:/usr/share/gnome-shell/extensions
podman cp tests/sessions/. ydodesk-lab:/opt/
podman cp target/x86_64-unknown-linux-musl/release/ydodesk ydodesk-lab:/ydodesk
podman exec -u tester ydodesk-lab python3 /opt/check.py gnome /ydodesk
podman exec -u tester ydodesk-lab python3 /opt/check.py sway /ydodesk
podman exec -u tester ydodesk-lab python3 /opt/check.py labwc /ydodesk
podman rm -f ydodesk-lab
```

[Программа проверки](../../tests/sessions/check.py) запускает каждый настоящий композитор и тестовое окно на его виртуальном мониторе. Для отдельной шины используется тестовая служба ScreenSaver, для GNOME также имитируется logind. Это проверяет поведение окон без полноценного входа в систему и настоящего экрана блокировки. В GNOME 48.7 и Sway 1.10.1 проверены фокус, полноэкранный режим, переносы, переключения и закрытие. В GNOME и labwc 0.8.3 также проверены сворачивание, восстановление и разворачивание. В labwc переключение 1 → 2 → 1 прошло через ext-workspace. Настоящий KWin 6.8.4 проверен на Fedora 44.
