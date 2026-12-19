import Gio from 'gi://Gio';
import Meta from 'gi://Meta';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const xml = `<node><interface name="org.ydodesk.Windows">
    <method name="Request"><arg type="s" direction="in"/><arg type="s" direction="out"/></method>
</interface></node>`;

function perform(req) {
    if (Main.sessionMode.isLocked || Main.sessionMode.isGreeter)
        return {error: 'locked'};
    const manager = global.workspace_manager;
    if (req.op === 'spaces')
        return {count: manager.n_workspaces, current: manager.get_active_workspace_index() + 1};
    const number = req.number;
    if (req.op === 'switch' || req.op === 'move') {
        if (!Number.isInteger(number) || number < 1 || number > manager.n_workspaces)
            return {error: 'invalid_workspace'};
        if (req.op === 'switch') {
            manager.get_workspace_by_index(number - 1).activate(global.get_current_time());
            return {};
        }
    }
    const windows = global.display.list_all_windows().filter(w =>
        [Meta.WindowType.NORMAL, Meta.WindowType.DIALOG, Meta.WindowType.MODAL_DIALOG].includes(w.get_window_type()));
    const key = w => String(w.get_stable_sequence());
    if (req.op === 'list') {
        return {items: windows.map(w => {
            const actions = ['focus', 'fullscreen', 'unfullscreen'];
            if (w.can_minimize()) actions.push('minimize', 'restore');
            if (w.can_maximize()) actions.push('maximize', 'unmaximize');
            if (w.can_close()) actions.push('close');
            if (!w.is_on_all_workspaces()) actions.push('move');
            return {id: key(w), pid: w.get_pid(), app_id: w.get_gtk_application_id() ?? w.get_wm_class(),
                active: w.has_focus(), minimized: w.minimized, fullscreen: w.is_fullscreen(),
                maximized: w.is_maximized ? w.is_maximized() : w.get_maximized() === Meta.MaximizeFlags.BOTH,
                workspace: w.is_on_all_workspaces() ? null : w.get_workspace().index() + 1,
                title: req.titles === true ? (w.get_title() ?? '').slice(0, 160) : undefined, actions};
        })};
    }
    const w = windows.find(w => key(w) === req.id);
    if (!w) return {error: 'stale_id'};
    switch (req.op) {
        case 'focus': Main.activateWindow(w); break;
        case 'minimize': w.minimize(); break;
        case 'restore': w.unminimize(); break;
        case 'maximize':
        case 'unmaximize':
            if (w.is_maximized) w[req.op]();
            else w[req.op](Meta.MaximizeFlags.BOTH);
            break;
        case 'fullscreen': w.make_fullscreen(); break;
        case 'unfullscreen': w.unmake_fullscreen(); break;
        case 'move': w.change_workspace_by_index(number - 1, false); break;
        case 'close': w.delete(global.get_current_time()); break;
        default: return {error: 'unsupported_action'};
    }
    return {};
}

export default class WindowBridge extends Extension {
    enable() {
        this._object = Gio.DBusExportedObject.wrapJSObject(xml, {
            Request(text) {
                try { return JSON.stringify(perform(JSON.parse(text))); }
                catch (error) {
                    console.error('ydodesk: window operation failed', error);
                    return '{"error":"failed"}';
                }
            },
        });
        this._object.export(Gio.DBus.session, '/org/ydodesk/Windows');
    }

    disable() {
        this._object.unexport();
        this._object = null;
    }
}
