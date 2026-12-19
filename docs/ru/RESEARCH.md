# Что доступно локальному MCP на Wayland

В [руководстве](GUIDE.md) описан MPRIS. Реализованные команды KDE, GNOME, Sway и Wayland приведены в [управлении окнами](WINDOWS.md). Проверенные окружения перечислены в [отчёте о переносимости и замерах](PORTABILITY.md).

**Это исследование возможностей Wayland и связанных интерфейсов.** Текущая версия `ydodesk` использует переносимые интерфейсы [AT-SPI](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Accessible.html) для элементов интерфейса, [`wl_output`](https://wayland.freedesktop.org/docs/html/apa.html) для сведений о мониторах и методы [`RemoteDesktop.Notify*`](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) портала для ввода. Программа работает без зависимости от KWin и без снимков экрана.

В Plasma 6 для действий с окнами ydodesk загружает временный сценарий KWin. Если приложение публикует подходящую команду D-Bus, её можно вызвать напрямую. Ввод и захват экрана требуют разных возможностей. Только [явные команды захвата](AUTOMATION.md) запрашивают отдельные изображения. Непрерывная трансляция пока не реализована.

Ниже разобраны спецификации и исходный код проектов. Наличие конкретного интерфейса, его версию и права клиента нужно проверять в целевом сеансе. Установка пакета или название окружения сами по себе этого не подтверждают.

## Что видит обычный клиент Wayland

Клиент подключается к композитору, получает из `wl_registry` доступные глобальные объекты и версии интерфейсов, подписывается на события и поддерживает локальное представление состояния. Реестр сообщает о появлении и удалении объектов. В нём можно встретить мониторы (`wl_output`) и группы устройств ввода (`wl_seat`). Базовый протокол не предоставляет списка окон других клиентов, их дерева виджетов или команды для отправки ввода произвольному окну. Координаты `wl_pointer.motion` отсчитываются от поверхности в фокусе указателя. [Модель Wayland](https://wayland.freedesktop.org/docs/book/Protocol.html) и [спецификация основных интерфейсов](https://wayland.freedesktop.org/docs/html/apa.html).

| Интерфейс | Доступные данные и операции | Граница применимости |
|---|---|---|
| [xdg-shell](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/stable/xdg-shell/xdg-shell.xml) | Клиент задаёт заголовок и `app_id` своего окна | У нескольких окон может совпадать `app_id`. Приложение может менять его после показа окна |
| [xdg-activation-v1](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/staging/xdg-activation/xdg-activation-v1.xml) | Клиент передаёт токен приложению, которое запрашивает активацию своей поверхности | Композитор вправе отклонить запрос |
| [ext-foreign-toplevel-list-v1, XML](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/staging/ext-foreign-toplevel-list/ext-foreign-toplevel-list-v1.xml) и [описание событий](https://wayland.app/protocols/ext-foreign-toplevel-list-v1) | Объявляет показанные окна, `identifier`, `title`, `app_id`. Применять изменения вместе по `done`, удалять по `closed` | Идентификатор действует до снятия окна с показа. Протокол не сообщает фокус, PID, геометрию или действия. Охват XWayland зависит от композитора |
| [wlr-foreign-toplevel-management-unstable-v1](https://github.com/swaywm/wlr-protocols/blob/master/unstable/wlr-foreign-toplevel-management-unstable-v1.xml) | При наличии расширения доступны заголовок, приложение, выходы, состояния и запросы активации, сворачивания, разворачивания, закрытия | Результат нужно проверять по событиям. `set_rectangle` задаёт подсказку для анимации, например место кнопки на панели. Координаты самого окна он не возвращает |

## Окна в разных окружениях

### KDE Plasma 6

Для постоянной интеграции пользователь устанавливает и включает доверенный [сценарий KWin](https://develop.kde.org/docs/plasma/kwin/). Он работает с окнами, доступными оконному менеджеру через API сценариев. Некоторые внутренние поверхности KWin туда не входят.

* **Начальное состояние.** В JavaScript [`workspace.windowList()`](https://github.com/KDE/kwin/blob/master/src/scripting/workspace_wrapper.h) возвращает окна. У [`workspace` и `Window`](https://develop.kde.org/docs/plasma/kwin/api/) есть `activeWindow`, UUID `internalId`, `caption`, `resourceClass`, `desktopFileName`, `pid`, `output`, `desktops`, `minimized`, `frameGeometry` и `clientGeometry`. Пустой список `desktops` означает присутствие на всех столах. Поле `output` определяется по центру окна.
* **Изменения.** Подписаться на `windowAdded`, `windowRemoved`, `windowActivated`, `screensChanged` и сигналы самих окон, включая `captionChanged`, `frameGeometryChanged`, `clientGeometryChanged`, `minimizedChanged`. Сценарий может асинхронно передавать эти изменения локальной службе через `callDBus`. Это исходящий вызов из сценария. [Сигналы и функции KWin](https://develop.kde.org/docs/plasma/kwin/api/).
* **Управление.** Сценарий может назначить `workspace.activeWindow`, изменить `minimized`, `desktops`, `frameGeometry` или вызвать `closeWindow()`. До запроса нужно проверить возможности окна, после него сверить фактическое состояние. [Свойства и методы KWin](https://develop.kde.org/docs/plasma/kwin/api/) и [определение `Window`](https://github.com/KDE/kwin/blob/master/src/window.h).

KDE обозначает [`org_kde_plasma_window_management`](https://github.com/KDE/plasma-wayland-protocols/blob/master/src/protocols/plasma-window-management.xml) как внутренний протокол окружения и прямо исключает его использование обычными клиентами. Даже при наличии событий UUID, PID и геометрии делать его обязательной зависимостью MCP нельзя. [В KWin есть фильтрация этого интерфейса для изолированных клиентов](https://github.com/KDE/kwin/blob/master/src/wayland_server.cpp).

### GNOME и wlroots

| Окружение | Откуда брать окна и как ими управлять |
|---|---|
| GNOME Shell / Mutter | Включённое пользователем [расширение Shell](https://gjs.guide/extensions/overview/architecture.html) получает через [`Meta.Display`](https://mutter.gnome.org/meta/class.Display.html) список окон, фокус и события создания. [`Meta.Window`](https://mutter.gnome.org/meta/class.Window.html) даёт заголовок, PID при наличии, геометрию, активацию и изменение размера. [Shell проверяет отправителя запросов Introspect](https://github.com/GNOME/gnome-shell/blob/main/js/misc/introspect.js), поэтому доступ произвольного процесса по D-Bus предполагать нельзя |
| Композиторы на wlroots | Проверять доступные расширения по `wl_registry`. У Sway есть собственный [IPC](https://github.com/swaywm/sway/blob/master/sway/sway-ipc.7.scd) с `GET_TREE`, `SUBSCRIBE` и `RUN_COMMAND`. В дереве есть `rect`, `focused`, `app_id`, `pid`, а в поддерживающих версиях `foreign_toplevel_identifier` связывает узел с `ext-foreign-toplevel-list-v1`. Для этого требуется доступ к IPC конкретного сеанса Sway |

## Элементы интерфейса и команды приложений

AT-SPI использует отдельную шину доступности D-Bus. Нужен доступ к ней, а приложение должно зарегистрироваться и предоставить объекты. [Регистрация приложения](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Socket.html) и [устройство кэша AT-SPI](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Cache.html). Полнота дерева зависит от реализации виджетов в [Qt](https://doc.qt.io/qt-6/accessible-qwidget.html) и [GTK](https://docs.gtk.org/gtk4/section-accessibility.html). У пользовательской области рисования могут отсутствовать доступные дочерние элементы.

| Задача | Что проверить у выбранного узла |
|---|---|
| Найти элемент | [Accessible](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Accessible.html) предоставляет имя, роль, состояния, связи, детей и `GetInterfaces`. Запрашивать только поддержанные интерфейсы |
| Нажать кнопку или получить фокус | [Action](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Action.html) объявляет действия через `GetActions`, выбранное действие выполняется через `DoAction` по индексу. [Component](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/iface.Component.html) поддерживает запрос фокуса, прокрутку и границы |
| Прочитать или заменить текст | [Text](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/iface.Text.html) даёт диапазоны текста, выделение и каретку. Для вставки и замены нужен [EditableText](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/iface.EditableText.html) |
| Выбрать пункт или изменить число | [Selection](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/iface.Selection.html) работает с выбором детей. [Value](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/iface.Value.html) описывает текущее значение, пределы и изменение значения |

Для обновлений подходят [события AT-SPI](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/method.EventListener.register.html) `object:state-changed`, `object:children-changed`, `object:property-change:accessible-name`, `window:activate`. После события достаточно перечитать затронутую ветку. Старый [DeviceEventListener](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.DeviceEventListener.html) под Wayland не поддерживается.

**Связь с окном.** Ссылка AT-SPI состоит из имени на шине и пути объекта. [AccessibleId](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/method.Accessible.get_accessible_id.html) задаётся приложением. Эти значения не гарантируют соответствия UUID KWin. Если у одного процесса два окна, сопоставлять их по совокупности PID, заголовка, роли и фокуса. Если остаётся несколько совпадений, вернуть кандидатов и не выполнять действие. После закрытия окна или перезапуска приложения заново получить ссылки.

**Прямые команды.** У совместимых приложений [`org.freedesktop.Application`](https://specifications.freedesktop.org/desktop-entry/latest/dbus.html) предоставляет `Activate`, `Open` и `ActivateAction`. У проигрывателей [MPRIS](https://specifications.freedesktop.org/mpris/latest/Player_Interface.html) сообщает `PlaybackStatus`, `Metadata`, `CanPause` и принимает `Pause`. Для MCP лучше опубликовать конкретную команду и проверять ожидаемый результат. У изолированного клиента [доступ к сеансовой шине может быть ограничен](https://docs.flatpak.org/en/latest/sandbox-permissions.html).

## Разрешения на ввод и захват экрана

[Fedora поставляет xdg-desktop-portal-kde](https://packages.fedoraproject.org/pkgs/xdg-desktop-portal-kde/xdg-desktop-portal-kde/). [Реализация KDE](https://github.com/KDE/xdg-desktop-portal-kde/blob/master/data/kde.portal) объявляет RemoteDesktop и ScreenCast, а [код RemoteDesktop](https://github.com/KDE/xdg-desktop-portal-kde/blob/master/src/remotedesktop.cpp) поддерживает EIS. Для сравнения, [xdg-desktop-portal-wlr](https://github.com/emersion/xdg-desktop-portal-wlr) реализует только Screenshot и ScreenCast. Наличие захвата экрана не гарантирует поддержку ввода.

1. **Ввод.** Проверить версию [RemoteDesktop](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) и `AvailableDeviceTypes`. Вызвать `CreateSession`, запросить только необходимые устройства через `SelectDevices`, затем вызвать `Start`. На каждом шаге дождаться успешного [`Request.Response`](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Request.html). Портал согласует доступ с пользователем. Использовать только устройства, перечисленные в маске `devices` ответа на `Start`.
2. **Изображение при необходимости.** Проверить `AvailableSourceTypes` у [ScreenCast](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html). В совместном сеансе вызвать `ScreenCast.SelectSources` до `RemoteDesktop.Start`, используя тот же дескриптор сеанса. Для отдельного захвата использовать собственные `CreateSession` и `Start` у ScreenCast. После разрешения `OpenPipeWireRemote` даёт доступ к выбранным потокам PipeWire.
3. **Доставка ввода.** После старта [`ConnectToEIS`](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) однократно возвращает файловый дескриптор для отправителя [libei](https://libinput.pages.freedesktop.org/libei/). После соединения с EIS методы `Notify*` запрещены в этом сеансе. Если EIS не используется, возможны поддерживаемые порталом `Notify*`. При отказе пользователя или [`Session.Closed`](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Session.html) остановиться.

## Как избежать ошибочного клика

* У [AT-SPI Component](https://gnome.pages.gitlab.gnome.org/at-spi2-core/devel-docs/doc-org.a11y.atspi.Component.html) есть координаты относительно родителя, окна и экрана. Сохранять систему координат вместе с прямоугольником. Глобальная позиция может быть недоступна приложению на Wayland, что [документировано для GTK](https://docs.gtk.org/gtk3/method.Window.get_position.html).
* В [KWin](https://develop.kde.org/docs/plasma/kwin/api/) различать внешнюю рамку `frameGeometry` и клиентскую область `clientGeometry`. Проверять начало отсчёта и масштаб до преобразования. В поддерживающих версиях Mutter [`get_client_content_rect()`](https://mutter.gnome.org/meta/method.Window.get_client_content_rect.html) специально указывает область отсчёта AT-SPI.
* [`NotifyPointerMotionAbsolute`](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) принимает координаты относительно указанного потока. Его логические размеры могут отличаться от размеров кадра. [ScreenCast](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html) публикует `position` только для мониторов и опционально. Для EIS `mapping_id`, если он есть, связывает поток с областью устройства.

Практическое правило для MCP — сначала выбрать действие элемента. Если доступен только клик, повторно проверить целевое окно, фокус, геометрию и соответствие потока. Если преобразование координат неоднозначно, отказаться от клика.

**Минимизация данных.** Для обычного поиска достаточно ролей, состояний и коротких подписей. Содержимое полей, полные заголовки и кадры могут раскрывать личные данные, поэтому их стоит запрашивать отдельно и не записывать в диагностический журнал. Для полей с ролью [`ATSPI_ROLE_PASSWORD_TEXT`](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/enum.Role.html) исключить чтение значения и передачу содержимого через события.
