// KWin 6. The Rust host supplies only JSON data and a one-shot reply endpoint.
function perform(req) {
    const windows = workspace.windowList().filter(w => w.normalWindow || w.dialog);
    const key = w => String(w.internalId);
    if (req.op === 'list') {
        return {items: windows.map(w => {
            const actions = ['focus'];
            if (w.minimizable) actions.push('minimize', 'restore');
            if (w.maximizable) actions.push('maximize', 'unmaximize');
            if (w.fullScreenable) actions.push('fullscreen', 'unfullscreen');
            if (w.closeable) actions.push('close');
            if (w.desktops.length === 1) actions.push('move');
            return {id: key(w), pid: w.pid, app_id: String(w.resourceClass),
                active: w.active, minimized: w.minimized, fullscreen: w.fullScreen,
                maximized: w.maximizeMode === 3,
                workspace: w.desktops.length === 1 ? workspace.desktops.indexOf(w.desktops[0]) + 1 : null,
                title: req.titles ? w.caption.slice(0, 160) : undefined, actions};
        })};
    }
    const w = windows.find(w => key(w) === req.id);
    if (!w) return {error: 'stale_id'};
    switch (req.op) {
        case 'focus': workspace.activeWindow = w; break;
        case 'minimize': w.minimized = true; break;
        case 'restore': w.minimized = false; break;
        case 'maximize': w.setMaximize(true, true); break;
        case 'unmaximize': w.setMaximize(false, false); break;
        case 'fullscreen': w.fullScreen = true; break;
        case 'unfullscreen': w.fullScreen = false; break;
        case 'close': w.closeWindow(); break;
        case 'move':
            if (!workspace.desktops[req.number - 1]) return {error: 'invalid_workspace'};
            w.desktops = [workspace.desktops[req.number - 1]];
            break;
        default: return {error: 'unsupported_action'};
    }
    return {};
}

let response;
try { response = perform(input.request); }
catch (_) { response = {error: 'failed'}; }
callDBus(input.bus, input.path, 'org.ydodesk.Windows', 'Finish', JSON.stringify(response));
