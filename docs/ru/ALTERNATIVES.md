# Инструменты и MCP-серверы для автоматизации рабочего стола Linux

[ScreenCast](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html) позволяет повторно использовать выбранный монитор. [Extended Window Manager Hints](https://specifications.freedesktop.org/wm/latest-single/) задаёт общий протокол для оконных менеджеров X11. См. [реализации](BACKENDS.md).

По примеру [локаторов Playwright](https://playwright.dev/docs/locators) реализован строгий поиск по роли и имени. ydodesk сразу определяет ID AT-SPI. После перестроения интерфейса повторите поиск. [Boa](https://docs.rs/boa_engine/0.22.0/boa_engine/) выполняет синхронные выражения в отдельном процессе с фильтром системных вызовов [seccompiler](https://docs.rs/seccompiler/0.5.0/seccompiler/). [RemoteDesktop v2](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) позволяет порталу восстановить доступ к ранее разрешённому набору устройств.

[Основной навык Playwright CLI](https://github.com/microsoft/playwright-cli/blob/main/skills/playwright-cli/SKILL.md) и [руководство по запуску кода](https://github.com/microsoft/playwright-cli/blob/main/skills/playwright-cli/references/running-code.md) послужили образцом для короткого начала работы и отдельных сценариев. В ydodesk агент сразу видит пример JS. Песочница работает синхронно в пределах одного PID, действия с окнами остаются в transaction.

[English](../en/ALTERNATIVES.md) · [Руководство](GUIDE.md) · [Управление окнами](WINDOWS.md) · [Ввод и поиск по изображению](AUTOMATION.md)

**Пока у диалога нет ID, используйте `find --timeout-ms`.** Когда диалог появится, проверьте его состояние через `wait ID`. Если нужно одно значение в большой таблице, `cell` позволяет обойтись без перебора дерева доступности.

Сравнение основано на документации и коде самих проектов. Мы сравнили методы работы, без рейтинга производительности. На [стенде с реальными порталами](PORTAL_TESTS.md) проверяли сам ydodesk.

## Как работают другие инструменты

| Проект | Полезный приём | Ограничение для ydodesk |
|---|---|---|
| MCP · [linux-desktop-mcp](https://github.com/lotnikov/linux-desktop-mcp#tools) | Короткие ссылки вида `e1`, поиск по поддереву и прямой доступ к ячейкам или прямоугольным областям таблицы | Ссылка действует до удаления виджета или завершения процесса сервера. При обходе большой таблицы лимит узлов может закончиться до нужной строки |
| MCP · [kwin-mcp](https://github.com/isac322/kwin-mcp) | `wait_for_element` периодически ищет элемент по запросу и ожидаемым состояниям. Виртуальный сеанс KWin изолирует графические тесты | Для ввода используется частный интерфейс KWin. Подход к ожиданию применим в других средах, где приложения поддерживают AT-SPI |
| MCP · [wayland-mcp](https://github.com/alex-oleshkevich/wayland-mcp) | `doctor` проверяет поддержку без запроса разрешений. По `shot_id` сервер связывает координаты в пикселях со снимком и отклоняет действие при изменении расположения экранов | ID теряется между отдельными вызовами CLI. Даже при прежнем расположении экранов в указанной точке уже может находиться другой виджет |
| Python · [dogtail](https://github.com/vhumpa/dogtail/blob/master/dogtail/tree.py) | При поиске потомка можно сочетать роль, имя и связанную подпись. Поиск предков уточняет контекст | Подписи зависят от библиотеки интерфейса и языка. В выбранной области нужно требовать единственное совпадение |
| CLI · [kdotool](https://github.com/jinliu/kdotool) | Запросы к окнам формируют стек для последующих команд KWin | Под запрос могут попасть несколько окон. ID композитора нужно хранить отдельно от ссылок на виджеты |
| CLI · [wdotool](https://github.com/cushycush/wdotool/blob/main/README.md) | Использует libei через портал для ввода и отдельные адаптеры для окон. Также поддерживает протоколы виртуального ввода Wayland | Ввод зависит от фокуса. Успешный поиск окна не гарантирует, что следующую клавишу получит именно оно |
| CLI · [wtype](https://github.com/atx/wtype/blob/master/main.c) | Перед вводом проверяет наличие `zwp_virtual_keyboard_manager_v1` в реестре Wayland | Поддержка зависит от интерфейсов, которые композитор объявил этому клиенту |
| Rust · [RustAutoGUI](https://github.com/DavorMar/rustautogui/blob/main/README.md) | Ограничивает поиск шаблона заданной областью, предлагает поиск по сегментам и метод БПФ | В Linux использует X11. Для переноса подхода нужны явное разрешение на захват и проверенное преобразование координат |

## Что перенесли в ydodesk

Дополнительный провайдер KWin использует [ScreenShot2 CaptureArea](https://github.com/KDE/kwin/blob/master/src/plugins/screenshot/screenshotdbusinterface2.cpp) и до декодирования проверяет [форматы QImage](https://doc.qt.io/qt-6/qimage.html#Format-enum). Он напрямую запрашивает логическую область, разрешение определяет композитор. См. [настройку сеанса](SESSIONS.md#kwin-screenshot2). При ожидании [MPRIS PlaybackStatus](https://specifications.freedesktop.org/mpris/latest/Player_Interface.html#Property:PlaybackStatus) проверяется владелец сервиса плеера.

`client-map` сопоставляет [размеры AT-SPI](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/method.Component.get_extents.html) с клиентской областью [KWin](https://github.com/KDE/kwin/blob/master/src/window.h), [Mutter](https://mutter.gnome.org/meta/class.Window.html) при наличии преобразования или [Sway IPC](https://github.com/swaywm/sway/blob/master/sway/sway-ipc.7.scd). [Примеры сеансов](SESSIONS.md) показывают автоматическое преобразование и тест рисования в изоляции.

1. **Ожидание цели.** По примеру kwin-mcp команда `find PID --timeout-ms 1500` ждёт новый элемент в существующем приложении. Корень должен остаться прежним. Для каждой попытки действуют обычные ограничения обхода. Учитывайте несколько совпадений, пропуски и усечение. Новый диалог может быть соседом старого окна. В этом случае ищите во всём приложении.
2. **Сокращение объёма чтения.** По примеру linux-desktop-mcp команда `cell TABLE_ID 99 2` запрашивает сотую строку и третий столбец напрямую через [AT-SPI Table](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/method.Table.get_accessible_at.html). Режим `find --compact` пропускает дополнительные запросы интерфейсов. Добавьте `--bounds`, чтобы получить доступные координаты сразу нескольких элементов. Полные ID работают между вызовами CLI.
3. **Раздельная проверка возможностей, разрешений и результата.** По примеру диагностики wayland-mcp команда `status` проверяет версии порталов без открытия сеанса ввода. Вслед за wdotool мы разделили ввод и управление окнами. В режиме управления `input-session both` даёт запросить разрешение до переключения фокуса. Результат проверяйте в приложении через AT-SPI.

4. **Компактное дерево.** По примеру [снимков Playwright](https://playwright.dev/docs/aria-snapshots) элементы сгруппированы по ролям. В [сеансе](SESSIONS.md) доступны короткие ссылки, изменения дерева и локальные сценарии. [Подписки AT-SPI](https://docs.rs/atspi-connection/latest/atspi_connection/struct.AccessibilityConnection.html) пробуждают наблюдателя. Поиск приложений использует [Desktop Entry](https://specifications.freedesktop.org/desktop-entry/latest/).

## Ограничения

Коротким ссылкам нужен ограниченный кеш и повторная проверка между запросами. Полные ID сохраняют независимость вызовов CLI. Ссылка на снимок не гарантирует, что в той же точке остался тот же элемент. Поиск изображений доступен по явному запросу. [Протокол RemoteDesktop](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) разделяет заявленные и разрешённые устройства. В версии 2 появился EIS. После подключения к EIS весь дальнейший ввод в этом сеансе должен идти через него. ydodesk использует [методы Notify](RESEARCH.md) и не смешивает эти способы.

## Нативный ввод и подготовленные шаблоны

[rdotool](https://codeberg.org/413x1nkp/rdotool/src/branch/main/src/main.rs) делегирует ввод [Enigo с включённым Wayland](https://codeberg.org/413x1nkp/rdotool/src/branch/main/Cargo.toml). В исходниках отмечены проблемы абсолютного движения на Hyprland. ydodesk принимает дополнительные названия модификаторов, включая lctrl, rctrl, meta и command. Для потока команд сохраняйте один сеанс и объединяйте нажатие с отпусканием в одном жесте. Из [wtype](https://github.com/atx/wtype/blob/master/main.c) взяты идеи ограниченных карт XKB с печатными позициями и настраиваемой задержки. Композитор должен публиковать протокол. Виртуальные устройства ограничены разрешённым рабочим столом. [Linux uinput](https://docs.kernel.org/input/uinput.html) создаёт системные устройства ввода и требует доступа к устройству. ydodesk его не открывает.

[Сегментированный поиск RustAutoGUI](https://github.com/DavorMar/rustautogui/blob/main/src/core/template_match/segmented_ncc.rs) подготавливает шаблон и отсеивает кандидатов перед подробным сравнением. [Реализация для Linux](https://github.com/DavorMar/rustautogui/tree/main/src/core/screen/linux) использует X11. ydodesk сохраняет свои адаптеры и оценку RGB. В кэше шаблона хранится позиция пикселя с максимальным контрастом относительно первого. Точный поиск сначала проверяет этот пиксель. Приближённый поиск снижает допустимую ошибку до уровня худшего из сохранённых кандидатов в строке. Порядок при равных оценках и дополнительное совпадение для проверки неоднозначности сохраняются. Дополнительного захвата экрана нет.

```sh
RAYON_NUM_THREADS=4 cargo test --release --locked --bin ydodesk scan_cost -- --ignored --nocapture
```

На рабочей станции Fedora 44 x86_64 [синтетический тест](../../src/vision/matching_tests.rs) занял 26 656 мкс до изменения и 518 мкс после (медиана 11 поисков с четырьмя потоками Rayon). На чёрном кадре 1280×720 и шаблоне 40×40 есть по одному цветному пикселю у нижней границы совпадения. Такой пример выгоден для раннего отсева. Захват, декодирование и подготовка шаблона исключены. При других изображениях и порогах результаты могут отличаться.
