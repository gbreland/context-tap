import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export const ASSISTANT_ID = 'org.contexttap.ContextTap';

export function onFocus(handler) {
    return listen('focus-changed', event => handler(event.payload));
}

export function onPlacement(handler) {
    return listen('placement-changed', event => handler(event.payload));
}

export function onDelta(handler) {
    return listen('chat-delta', event => handler(event.payload));
}

export function onSignedIn(handler) {
    return listen('signed-in', () => handler());
}

export function onClipboard(handler) {
    return listen('clipboard-changed', event => handler(event.payload));
}

export function onSignInFailed(handler) {
    return listen('sign-in-failed', event => handler(event.payload));
}

export const host = {
    ready: () => invoke('shell_ready'),
    windows: () => invoke('list_windows'),
    capture: (appId, now = false) => invoke('get_capture', { appId, now }),
    setPlacement: (mode, above) => invoke('set_placement', { mode, above }),
    placement: () => invoke('get_placement'),
    setWidth: width => invoke('set_width', { width }),
    beginResize: () => invoke('begin_resize'),
    finishResize: () => invoke('finish_resize'),
    focusApp: appId => invoke('focus_app', { appId }),
    focusSelf: () => invoke('focus_self'),
    terminal: (appId, pid, lines = 200) => invoke('terminal_state', { appId, pid, lines }),
    insert: (appId, paneId, text) => invoke('insert_text', { appId, paneId, text }),
    capturePane: (paneId, lines) => invoke('capture_pane', { paneId, lines }),
    writeTty: (tty, text) => invoke('write_tty', { tty, text }),
    killWinch: pid => invoke('kill_winch', { pid }),
    shellEnd: pid => invoke('shell_end', { pid }),
    ensureHelper: (shell, body) => invoke('ensure_helper', { shell, body }),
    helperFresh: (pid, shell) => invoke('helper_fresh', { pid, shell }),
    writePending: (pid, id, count) => invoke('write_pending', { pid, id, count }),
    readStatus: pid => invoke('read_status', { pid }),
    clearStatus: pid => invoke('clear_status', { pid }),
    readData: name => invoke('read_data', { name }),
    writeData: (name, text) => invoke('write_data', { name, text }),
    facts: () => invoke('host_facts'),
    mux: () => invoke('mux_name'),
    buildInfo: () => invoke('build_info'),
    profile: () => invoke('auth_profile'),
    signIn: () => invoke('sign_in'),
    signOut: () => invoke('sign_out'),
    models: () => invoke('list_models'),
    reply: (model, input, cacheKey) => invoke('stream_reply', { model, input, cacheKey }),
    clipboard: () => invoke('clipboard_text'),
    hoverZones: zones => invoke('set_hover_zones', { zones }),
    openUrl: url => invoke('plugin:opener|open_url', { url }),
};
