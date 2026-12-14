// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Greg Breland

import Meta from 'gi://Meta';
import Shell from 'gi://Shell';

import {ASSISTANT, DESKTOP_ID} from './names.js';

export function gtkApplicationId(metaWindow) {
    return metaWindow.get_gtk_application_id() || '';
}

function dottedId(value) {
    const text = String(value ?? '');
    return text.includes('.') ? text : '';
}

export function describe(metaWindow) {
    if (!metaWindow)
        return {appId: '', name: '', title: ''};
    const app = Shell.WindowTracker.get_default().get_window_app(metaWindow);
    const shellId = app?.get_id()?.replace(/\.desktop$/, '') ?? '';
    const gtkId = gtkApplicationId(metaWindow);
    const wmClass = metaWindow.get_wm_class() ?? '';
    let appId = shellId;
    if (!appId || appId.startsWith('window:'))
        appId = gtkId || dottedId(wmClass) || shellId || wmClass;
    const name = app?.get_name() || appId || wmClass || '';
    return {
        appId,
        name,
        title: metaWindow.get_title() ?? '',
    };
}

export function isDesktopWindow(win) {
    if (!win)
        return false;
    return win.get_window_type() === Meta.WindowType.DESKTOP;
}

export function windowPid(win) {
    return win.get_pid() || 0;
}

export function windows() {
    return global.get_window_actors()
        .map(actor => actor.meta_window)
        .filter(win => win && !win.is_skip_taskbar());
}

export function isAssistant(win) {
    if (!win)
        return false;
    const type = win.get_window_type();
    if (type !== Meta.WindowType.NORMAL && type !== Meta.WindowType.DOCK)
        return false;
    return describe(win).appId === ASSISTANT;
}

export function assistantWindows() {
    return global.get_window_actors()
        .map(actor => actor.meta_window)
        .filter(win => isAssistant(win));
}

export function hasRealApp() {
    return windows().some(win => {
        if (isDesktopWindow(win))
            return false;
        const id = describe(win).appId;
        return Boolean(id) && id !== ASSISTANT;
    });
}

export function desktopFocused() {
    const win = global.display.focus_window;
    return !win || isDesktopWindow(win);
}

export function desktopInfo() {
    return {appId: DESKTOP_ID, name: 'Desktop', title: 'Desktop'};
}

export function contextInfo(win) {
    if (!win || isDesktopWindow(win) || !describe(win).appId)
        return desktopInfo();
    return describe(win);
}

export function focusApp(appId) {
    if (!appId)
        return;
    for (const win of windows()) {
        const info = describe(win);
        if (info.appId === appId || info.name === appId) {
            win.activate(global.get_current_time());
            return;
        }
    }
}

export function windowRows() {
    const rows = new Map();
    for (const win of windows()) {
        const info = describe(win);
        if (!info.appId || isDesktopWindow(win))
            continue;
        const focused = win === global.display.focus_window;
        const pid = windowPid(win);
        const previous = rows.get(info.appId);
        if (!previous) {
            rows.set(info.appId, [info.appId, info.name, info.title, focused, pid]);
            continue;
        }
        if (!focused)
            continue;
        previous[1] = info.name;
        previous[2] = info.title;
        previous[3] = true;
        if (pid)
            previous[4] = pid;
    }
    rows.set(DESKTOP_ID, [DESKTOP_ID, 'Desktop', 'Desktop', desktopFocused(), 0]);
    return [...rows.values()];
}
