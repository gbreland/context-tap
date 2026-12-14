function normalize(value) {
    return value === 'allow' || value === 'deny' ? value : 'ask';
}

function normalizeMap(value) {
    const out = {};
    if (!value || typeof value !== 'object')
        return out;
    for (const [key, item] of Object.entries(value))
        out[key] = normalize(item);
    return out;
}

export function allowFrom(data) {
    const source = data ?? {};
    return {
        host: source.host === 'deny' ? 'deny' : 'allow',
        packages: normalize(source.packages),
        graphics: source.graphics === 'deny' ? 'deny' : source.graphics === 'ask' ? 'ask' : 'allow',
        terminal: normalizeMap(source.terminal),
        terminalInstructions: source.terminalInstructions === 'deny' ? 'deny' : 'allow',
        screenshot: normalizeMap(source.screenshot),
        clipboard: source.clipboard === 'allow' ? 'allow' : 'deny',
    };
}

function topLevel(kind) {
    return kind === 'host' || kind === 'packages' || kind === 'graphics' || kind === 'terminalInstructions' || kind === 'clipboard';
}

export function clipboardText(os, clipboard, primary) {
    const clip = String(clipboard || '').trim();
    const select = String(primary || '').trim();
    const parts = [];
    if (clip)
        parts.push(`Clipboard:\n${clip}`);
    if (os === 'linux' && select)
        parts.push(`Primary selection:\n${select}`);
    return parts.join('\n\n');
}

export function decision(allow, kind, id) {
    if (topLevel(kind))
        return normalize(allow[kind]);
    const value = allow[kind]?.[id];
    if (kind === 'terminal')
        return value === 'deny' ? 'deny' : 'allow';
    return normalize(value);
}

export function decide(allow, kind, id, value) {
    const next = value === 'allow' ? 'allow' : 'deny';
    if (topLevel(kind)) {
        allow[kind] = next;
        return;
    }
    allow[kind][id] = next;
}

export function splitFresh(previous, current) {
    const text = current ?? '';
    const prior = previous ?? '';
    if (!text)
        return {sent: '', fresh: '', changed: false};
    if (!prior)
        return {sent: '', fresh: text, changed: true};
    if (prior === text)
        return {sent: text, fresh: '', changed: false};
    if (text.startsWith(prior))
        return {sent: prior, fresh: text.slice(prior.length), changed: true};
    const count = suffixPrefix(prior, text);
    if (count > 40)
        return {sent: text.slice(0, count), fresh: text.slice(count), changed: true};
    return {sent: '', fresh: text, changed: true};
}

export function terminalLines(text) {
    const lines = String(text ?? '').replace(/\r\n/g, '\n').replace(/\r/g, '\n')
        .split('\n').map(line => line.replace(/\s+$/, ''));
    while (lines.length && lines[lines.length - 1] === '')
        lines.pop();
    while (lines.length && lines[0] === '')
        lines.shift();
    return lines;
}

function lineOverlap(prior, current) {
    const most = Math.min(prior.length, current.length);
    for (let k = most; k >= 2; k--) {
        let same = true;
        for (let i = 0; i < k; i++) {
            if (prior[prior.length - k + i] !== current[i]) {
                same = false;
                break;
            }
        }
        if (same)
            return k;
    }
    return 0;
}

export function freshLines(prior, current) {
    const before = Array.isArray(prior) ? prior : terminalLines(prior);
    const lines = terminalLines(current);
    if (!before.length)
        return { fresh: lines.join('\n'), lines };
    if (before.length === lines.length && before.every((line, i) => line === lines[i]))
        return { fresh: '', lines };
    let k = lineOverlap(before, lines);
    if (!k && before.length > 2)
        k = lineOverlap(before.slice(0, -1), lines);
    if (!k)
        return { fresh: lines.join('\n'), lines };
    return { fresh: lines.slice(k).join('\n'), lines };
}

function suffixPrefix(previous, current) {
    const limit = current.length;
    const border = new Array(limit);
    border[0] = 0;
    let matched = 0;
    for (let index = 1; index < limit; index++) {
        while (matched > 0 && current[index] !== current[matched])
            matched = border[matched - 1];
        if (current[index] === current[matched])
            matched++;
        border[index] = matched;
    }
    let state = 0;
    for (let index = 0; index < previous.length; index++) {
        while (state > 0 && previous[index] !== current[state])
            state = border[state - 1];
        if (previous[index] === current[state])
            state++;
        if (state === limit && index !== previous.length - 1)
            state = border[limit - 1];
    }
    return state;
}
