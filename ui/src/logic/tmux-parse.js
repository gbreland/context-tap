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

