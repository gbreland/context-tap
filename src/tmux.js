import Gio from 'gi://Gio';

import {withEnter} from './insert.js';

export function parentPid(statText) {
    const text = String(statText ?? '');
    const end = text.lastIndexOf(')');
    if (end < 0)
        return 0;
    const rest = text.slice(end + 2).trim().split(/\s+/);
    const pid = Number(rest[1]);
    return Number.isInteger(pid) && pid > 0 ? pid : 0;
}

export function ancestorPids(pid, readStat) {
    const seen = new Set();
    const chain = [];
    let current = Number(pid);
    while (current > 0 && !seen.has(current)) {
        seen.add(current);
        chain.push(current);
        current = parentPid(readStat(current));
    }
    return chain;
}

export function parseClients(text) {
    const clients = [];
    for (const line of String(text ?? '').split('\n')) {
        if (!line.trim())
            continue;
        const parts = line.split('\t');
        const pid = Number(parts[0]);
        const session = parts[1];
        if (!Number.isInteger(pid) || pid <= 0 || !session)
            continue;
        const activity = Number(parts[2]);
        clients.push({
            pid,
            session,
            activity: Number.isFinite(activity) ? activity : 0,
            flags: parts.slice(3).join('\t'),
        });
    }
    return clients;
}

export function parseActivePane(text) {
    let fallback = null;
    for (const line of String(text ?? '').split('\n')) {
        if (!line.trim())
            continue;
        const parts = line.split('\t');
        const [id, active] = parts;
        if (!id)
            continue;
        const pane = parts.length >= 7
            ? {
                id,
                directory: parts[2] || '',
                command: parts[3] || '',
                tty: parts[4] || '',
                pid: Number(parts[5]) || 0,
                title: parts.slice(6).join('\t'),
            }
            : parts.length >= 5
            ? {id, directory: parts[2] || '', command: parts[3] || '', tty: '', pid: 0, title: parts.slice(4).join('\t')}
            : {id, directory: parts[2] || '', command: '', tty: '', pid: 0, title: parts.slice(3).join('\t')};
        if (!fallback)
            fallback = pane;
        if (active === '1')
            return pane;
    }
    return fallback;
}

function clientFocused(client) {
    return String(client?.flags || '').split(',').includes('focused');
}

export function clientForWindow(clients, windowPid, readStat) {
    const pid = Number(windowPid);
    if (!pid)
        return null;
    const matches = [];
    for (const client of clients) {
        if (ancestorPids(client.pid, readStat).includes(pid))
            matches.push(client);
    }
    if (!matches.length)
        return null;
    if (matches.length === 1)
        return matches[0];
    const focused = matches.filter(clientFocused);
    if (focused.length === 1)
        return focused[0];
    let best = matches[0];
    for (const client of matches) {
        if (Number(client.activity) > Number(best.activity))
            best = client;
    }
    return best;
}

export function trimCapture(text) {
    return String(text ?? '').trim();
}

function runTmux(args) {
    let proc;
    try {
        proc = Gio.Subprocess.new(
            ['tmux', ...args],
            Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_PIPE);
    } catch {
        throw new Error('tmux is not available.');
    }
    const [, stdout, stderr] = proc.communicate_utf8(null, null);
    if (!proc.get_successful()) {
        const message = String(stderr || stdout || '').trim();
        throw new Error(message || 'tmux failed.');
    }
    return stdout ?? '';
}

function readProcStat(pid) {
    try {
        const file = Gio.File.new_for_path(`/proc/${pid}/stat`);
        const [, bytes] = file.load_contents(null);
        return new TextDecoder().decode(bytes);
    } catch {
        return '';
    }
}

export function contextForPid(windowPid, lines = 200) {
    if (!Number(windowPid))
        return null;
    let listed;
    try {
        listed = runTmux(['list-clients', '-F', '#{client_pid}\t#{session_name}\t#{client_activity}\t#{client_flags}']);
    } catch {
        return null;
    }
    const client = clientForWindow(parseClients(listed), windowPid, readProcStat);
    if (!client)
        return null;
    let panes;
    try {
        panes = runTmux([
            'list-panes', '-t', client.session, '-F',
            '#{pane_id}\t#{pane_active}\t#{pane_current_path}\t#{pane_current_command}\t#{pane_tty}\t#{pane_pid}\t#{pane_title}',
        ]);
    } catch {
        return null;
    }
    const pane = parseActivePane(panes);
    if (!pane)
        return null;
    let text = '';
    try {
        const count = Math.max(1, Math.round(Number(lines)) || 200);
        text = trimCapture(runTmux(['capture-pane', '-p', '-t', pane.id, '-S', `-${count}`]));
    } catch {
        return null;
    }
    return {
        text,
        paneId: pane.id,
        tty: pane.tty || '',
        pid: Number(pane.pid) || 0,
        state: {
            type: 'terminal',
            title: pane.title,
            directory: pane.directory,
            container: '',
        },
        shell: pane.command || '',
    };
}

export function capturePane(paneId, lines = 200) {
    if (!paneId)
        return '';
    const count = Math.max(1, Math.round(Number(lines)) || 200);
    return trimCapture(runTmux(['capture-pane', '-p', '-t', paneId, '-S', `-${count}`]));
}

export function writeConsole(tty, text) {
    if (!/^\/dev\/pts\/\d+$/.test(String(tty ?? '')))
        return false;
    try {
        const file = Gio.File.new_for_path(tty);
        const stream = file.append_to(Gio.FileCreateFlags.NONE, null);
        stream.write_all(new TextEncoder().encode(String(text ?? '')), null);
        stream.close(null);
        return true;
    } catch {
        return false;
    }
}

export function sendToPane(paneId, text) {
    const body = withEnter(text);
    if (!paneId || !body)
        return;
    const lines = body.split('\n');
    for (let index = 0; index < lines.length; index++) {
        if (lines[index])
            runTmux(['send-keys', '-t', paneId, '-l', '--', lines[index]]);
        if (index < lines.length - 1)
            runTmux(['send-keys', '-t', paneId, 'Enter']);
    }
}
