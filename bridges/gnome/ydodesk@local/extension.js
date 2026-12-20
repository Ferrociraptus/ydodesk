import Gio from 'gi://Gio';
import Meta from 'gi://Meta';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const xml = `<node><interface name="org.ydodesk.Windows">
    <method name="Request"><arg type="s" direction="in"/><arg type="s" direction="out"/></method>
</interface></node>`;

function perform(req) {
    if (Main.sessionMode.isLocked || Main.sessionMode.isGreeter || Main.screenShield?.locked)
        return {error: 'locked'};
    if (req.op === 'lock') {
        return {locked: Main.sessionMode.currentMode === 'user' ? false : null};
    }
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
    const rect = r => ({x: r.x, y: r.y, width: r.width, height: r.height});
    const order = global.display.sort_windows_by_stacking(windows);
    const top = order.at(-1);
    if (req.op === 'pointer') {
        const [x, y] = global.get_pointer();
        const hit = order.slice().reverse().find(w => {
            const r = w.get_frame_rect();
            return w.showing_on_its_workspace() && w.located_on_workspace(manager.get_active_workspace()) &&
                x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;
        });
        return {x, y, screen: global.display.get_current_monitor(), id: hit ? key(hit) : null};
    }
    if (req.op === 'list') {
        return {items: windows.map(w => {
            const actions = ['focus', 'fullscreen', 'unfullscreen'];
            if (w.raise) actions.push('raise');
            if (w.can_minimize()) actions.push('minimize', 'restore');
            if (w.can_maximize()) actions.push('maximize', 'unmaximize');
            if (w.can_close()) actions.push('close');
            if (!w.is_on_all_workspaces()) actions.push('move');
            const client = w.frame_rect_to_client_rect?.(w.get_frame_rect());
            return {id: key(w), pid: w.get_pid(), app_id: w.get_gtk_application_id() ?? w.get_wm_class(),
                class: w.get_wm_class(), class_name: w.get_wm_class_instance(), role: w.get_role?.(),
                geometry: rect(w.get_frame_rect()), screen: rect(global.display.get_monitor_geometry(w.get_monitor())),
                client_geometry: client ? rect(client) : undefined,
                topmost: top === w, properties: {above: w.is_above(), minimized: w.minimized,
                    fullscreen: w.is_fullscreen(), all_workspaces: w.is_on_all_workspaces(),
                    maximized: w.is_maximized ? w.is_maximized() : w.get_maximized() === Meta.MaximizeFlags.BOTH},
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
        case 'raise': w.raise(); break;
        case 'geometry': {
            const r = {...rect(w.get_frame_rect()), ...req.patch};
            if (![r.x, r.y, r.width, r.height].every(n => Number.isInteger(n) && Math.abs(n) <= 100000)
                || r.width < 1 || r.height < 1) return {error: 'invalid_geometry'};
            w.move_resize_frame(true, r.x, r.y, r.width, r.height);
            break;
        }
        case 'properties': {
            const p = req.patch;
            if (typeof p.above === 'boolean') p.above ? w.make_above() : w.unmake_above();
            if (typeof p.minimized === 'boolean') p.minimized ? w.minimize() : w.unminimize();
            if (typeof p.fullscreen === 'boolean') p.fullscreen ? w.make_fullscreen() : w.unmake_fullscreen();
            if (typeof p.all_workspaces === 'boolean') p.all_workspaces ? w.stick() : w.unstick();
            if (typeof p.maximized === 'boolean') {
                const op = p.maximized ? 'maximize' : 'unmaximize';
                if (w.is_maximized) w[op]();
                else w[op](Meta.MaximizeFlags.BOTH);
            }
            break;
        }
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
