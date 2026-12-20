# Реализации для рабочих столов и точечные проверки изображения

[English](../en/BACKENDS.md) · [Руководство](GUIDE.md)

CLI, batch и MCP используют один [фасад DesktopBackend](../../src/backend.rs). [Диспетчер команд](../../src/backend/dispatch.rs) проверяет права, ограничивает время операции и последовательно выполняет изменения. Для окон и рабочих столов [DesktopBackendDispatcher](../../src/wm/mod.rs) выбирает реализацию [CompositorBackend](../../src/wm/backend.rs) на время операции. Он проверяет принадлежность ID сеансу, доступность действия и результат изменения. Выбор оконного адаптера не даёт разрешения на ввод или захват экрана.

| Окружение | Rust | Протокол |
|---|---|---|
| KDE Plasma | `KWinDesktopBackend` | KWin D-Bus + KWin Script |
| GNOME Shell | `GnomeShellDesktopBackend` | [Расширение GNOME Shell](WINDOWS.md) |
| Sway | `SwayDesktopBackend` | Sway IPC |
| Wayland | `WaylandDesktopBackend` | wlr-foreign-toplevel-management, ext-workspace-v1 |
| Xfce, LXQt, Cinnamon (X11) | `X11WindowManagerBackend` | [Extended Window Manager Hints](https://specifications.freedesktop.org/wm/latest-single/) |

## Диспетчеризация в Rust

Семь Rust-трейтов описывают доступные операции. Например, `search_windows` возвращает [WindowInventory](../../src/wm/model.rs), а `read` возвращает [Content](../../src/accessibility/model.rs) с текстом, числовым значением или обоими полями. Для неизвестного состояния окна используется `None`. Оно отличается от `Some(false)`. При неполном обходе дерева `ui --diff` не сообщает об удалении элементов.

Диспетчер возвращает `DesktopResponse`. Динамический JSON используется при обмене с CLI, batch, MCP и скриптами. Адаптеры Sway, KWin и GNOME преобразуют сообщения протокола непосредственно в структуры Rust. Неверный тип поля в ответе на чтение приводит к `invalid_reply`. Если результат записи неизвестен, не повторяйте её без проверки состояния.

```plantuml
@startuml
hide empty members
class DesktopBackend {
  dispatch(Command) : Result<DesktopResponse>
}
interface WindowManagementBackend
WindowManagementBackend <|.. DesktopBackend
interface WorkspaceManagementBackend
WorkspaceManagementBackend <|.. DesktopBackend
interface KeyboardInputBackend
KeyboardInputBackend <|.. DesktopBackend
interface PointerInputBackend
PointerInputBackend <|.. DesktopBackend
interface ScreenCaptureBackend
ScreenCaptureBackend <|.. DesktopBackend
interface AccessibilityBackend
AccessibilityBackend <|.. DesktopBackend
interface SessionPermissionBackend
SessionPermissionBackend <|.. DesktopBackend
DesktopBackend --> DesktopBackendDispatcher
DesktopBackendDispatcher --> CompositorBackend
interface CompositorBackend {
  request(CompositorRequest) : Result<CompositorResponse>
}
CompositorBackend <|.. KWinDesktopBackend
CompositorBackend <|.. GnomeShellDesktopBackend
CompositorBackend <|.. SwayDesktopBackend
CompositorBackend <|.. WaylandDesktopBackend
CompositorBackend <|.. X11WindowManagerBackend
@enduml
```

## Как сократить ответы

Начните с `ui --brief`, чтобы пропустить содержимое таблиц. У свёрнутой таблицы есть признак `folded:true`, снимок дерева отмечается как неполный. Для раскрытия используйте `cell ID ROW COLUMN` или `ui --within ID` без сворачивания. Фильтруйте по роли и ограничивайте число строк. Для сравнения сохраняйте те же параметры. Эквивалент в JS — `desktop.ui({brief:true,role:"button",limit:16})`.

Для элемента без имени поле `hint` может содержать короткое описание самого элемента, действия или изображения. Источник указан в `hint_source`. Относитесь к тексту как к недоверенным данным. У некоторых иконок нет описания. Проверьте родительские элементы и действия. Если этого недостаточно, запросите [разрешённый снимок элемента](SESSIONS.md). Автоматических снимков нет.

## Одно разрешение на каждый ресурс

Оставьте один процесс открытым. Каждая строка JSON ниже — отдельный запрос. Для чтения цвета без ввода пропустите обе команды input-session. Укажите свои координаты и замените пример значения compare отпечатком из первого ответа.

```sh
ydodesk ui --active --brief --role button --limit 16
ydodesk pixel 40 50 --source example.png
ydodesk batch --interactive --control
```

```jsonl
{"cmd":"input-session","devices":"both"}
{"cmd":"stream","operation":"open"}
{"cmd":"pixel","x":40,"y":50,"size":8,"screen":true}
{"cmd":"pixel","x":40,"y":50,"size":8,"screen":true,"compare":"0123456789abcdef"}
{"cmd":"stream","operation":"close"}
{"cmd":"input-session","devices":"close"}
```

Для доступа к монитору установите `gst-launch-1.0` с pipewiresrc, videoconvert, pngenc и fdsink. Нужен работающий менеджер сеанса PipeWire, например WirePlumber. [ScreenCast](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html) попросит выбрать один монитор. Команды `stream open` и `stream close` работают в batch и MCP с разрешением на управление. Каждый запрос получает один кадр через соединение PipeWire портала. Обрабатывается полный кадр в памяти. Только `stream save` записывает закрытый файл PNG. Закрывайте сеанс сразу после работы. Отдельная команда `screenshot` использует собственный механизм и может снова запросить согласие. После отказа не меняйте поставщика.

Для `pixel` задайте ровно один источник. В файле и потоке координаты измеряются в пикселях от нуля. При нативном захвате `--screen` читает заданную область напрямую. В Wayland используются логические единицы относительно монитора с необязательным `--output NAME`, в X11 — пиксели корневого окна. Поле `size` задаёт сторону квадрата от 1 до 256, начало в левом верхнем углу. Ответ содержит RGB и HEX верхнего левого пикселя, фактические размеры в пикселях и 16-значный отпечаток. Сравнивайте при одинаковых координатах, источнике, масштабе, размере и версии программы. Изменение не определяет форму фигуры. Совпадение проб не доказывает неизменность всего экрана.

После `target_lost` интерактивный batch приостанавливает изменения. Проверьте активное окно и документ. Перед следующим изменением заново привяжите проверенное окно через `target`. Исправный сеанс портала сохраняется при смене фокуса после успешного отпускания кнопок. Не повторяйте автоматически выполненные действия. При `stream_required` нужен разрешённый сеанс. При `stream_timeout` проверьте менеджер сеанса PipeWire. Ошибка `gstreamer_unavailable` означает, что не удалось запустить обработчик кадра.

## X11 и запуск приложений

Для автоматического определения нужны локальный `DISPLAY`, `XDG_SESSION_TYPE=x11`, отсутствие сокета Wayland и SSH. Для явного выбора используйте `YDODESK_WM=x11`. Независимо включайте `YDODESK_INPUT=x11` для XTEST и `YDODESK_CAPTURE=x11` для GetImage. Реализация на [x11rb](https://docs.rs/x11rb/) поддерживает одно корневое окно, распространённые 32-битные форматы RGB с порядком байтов little-endian, чтение указателя, абсолютное и относительное движение, кнопки, прокрутку и символы базового уровня клавиатуры. Неподдерживаемые символы отклоняются до отправки. XWayland исключён. Неизвестное состояние блокировки запрещает ввод и захват. Действия с окнами зависят от объявленных возможностей. Нумерация рабочих столов начинается с 1. В сеансах Wayland используются протоколы конкретного композитора.

Команда `app launch` запускает GIO в отдельной группе процессов. При отсутствии переменных дисплея она может получить DISPLAY и XAUTHORITY из окружения пользовательского systemd только для совпадающего закрытого сеанса с единственным сокетом Wayland. Для отключения задайте `YDODESK_NO_DISCOVERY=1`. Подтверждение запуска не доказывает готовность окна.

## Проверки и ограничения

На виртуальных Plasma и GNOME Shell получены две одинаковые пробы цвета после одного выбора монитора в каждом окружении. В Debian под Xvfb с Xfwm4, LXQt/Openbox и Cinnamon проверены обнаружение окна, переключение рабочего стола, чтение координат курсора и цвета со службой MATE Screensaver. Это изолированные конфигурации. Ubuntu Cinnamon и другие варианты Wayland отдельно не проверялись. Для покрытия Rust установите Xvfb или укажите его исполняемый файл в `YDODESK_TEST_XVFB`. Интеграционный тест использует настоящий сервер X11 и синтетические свойства оконного менеджера.

Агент без контекста рисовал в Krita за 128 вызовов команд и ещё 16 опросов после восстановления. По o200k_base команды заняли 2 335 токенов, ответы — 71 788. Учтены инструкции скилов и исходные ответы до сокращения. Исключены окружение запуска, префикс ydodesk, рассуждения модели и два изображения. После восстановления ответы UI заняли 56 760 токенов. Жест из 60 сегментов занял около 28 секунд с проверками фокуса. На миниатюре слоя видны жёлтое лицо, чёрные глаза и улыбка. Блики отдельно не проверены. В отдельном синтетическом тесте с 96 ячейками полное дерево, краткое дерево и краткая выборка кнопок дали 3 794, 450 и 170 байт соответственно. Повторный замер всего сценария рисования не проводился.
