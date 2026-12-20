// KWin 6. The Rust host supplies only JSON data and a one-shot reply endpoint.
function perform(req) {
    const windows = workspace.windowList().filter(w => w.normalWindow || w.dialog);
    const key = w => String(w.internalId);
    const rect = r => ({x: r.x, y: r.y, width: r.width, height: r.height});
    const names = {above: 'keepAbove', below: 'keepBelow', skip_taskbar: 'skipTaskbar',
        skip_pager: 'skipPager', fullscreen: 'fullScreen', shaded: 'shade',
        demands_attention: 'demandsAttention', no_border: 'noBorder', minimized: 'minimized'};
    if (req.op === 'pointer') {
        const p = workspace.cursorPos;
        const hit = workspace.windowAt(p)[0];
        return {x: p.x, y: p.y, screen: workspace.screens.indexOf(workspace.screenAt(p)),
            id: hit && windows.includes(hit) ? key(hit) : null};
    }
    const top = workspace.stackingOrder.filter(w => windows.includes(w)).pop();
    if (req.op === 'list') {
        return {items: windows.map(w => {
            const actions = ['focus', 'raise'];
            const properties = {maximized: w.maximizeMode === 3, maximized_vert: !!(w.maximizeMode & 1),
                maximized_horz: !!(w.maximizeMode & 2), all_workspaces: w.desktops.length === 0};
            for (const field of Object.keys(names)) {
                if (typeof w[names[field]] === 'boolean') properties[field] = w[names[field]];
            }
            if (w.minimizable) actions.push('minimize', 'restore');
            if (w.maximizable) actions.push('maximize', 'unmaximize');
            if (w.fullScreenable) actions.push('fullscreen', 'unfullscreen');
            if (w.closeable) actions.push('close');
            actions.push('move');
            return {id: key(w), pid: w.pid, app_id: String(w.resourceClass),
                class: String(w.resourceClass), class_name: String(w.resourceName),
                role: w.windowRole, topmost: top === w, properties,
                geometry: rect(w.frameGeometry), screen: rect(w.output.geometry),
                client_geometry: w.clientGeometry ? rect(w.clientGeometry) : undefined,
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
        case 'raise': workspace.raiseWindow(w); break;
        case 'geometry': w.frameGeometry = Object.assign(rect(w.frameGeometry), req.patch); break;
        case 'properties': {
            const p = req.patch;
            for (const field of Object.keys(names)) {
                if (typeof p[field] === 'boolean') w[names[field]] = p[field];
            }
            if (p.all_workspaces !== undefined)
                w.desktops = p.all_workspaces ? [] : [workspace.currentDesktop];
            if (p.maximized !== undefined || p.maximized_vert !== undefined || p.maximized_horz !== undefined)
                w.setMaximize(p.maximized ?? p.maximized_vert ?? !!(w.maximizeMode & 1),
                    p.maximized ?? p.maximized_horz ?? !!(w.maximizeMode & 2));
            break;
        }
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
