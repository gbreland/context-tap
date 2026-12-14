const LABELS = {
    instructions: 'Instructions',
    history: 'History',
    request: 'Request',
    terminal: 'Terminal',
    screenshot: 'Screenshot',
    other: 'Other',
};

function bytesFromBase64(data) {
    const binary = atob(String(data).replace(/\s+/g, ''));
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++)
        bytes[i] = binary.charCodeAt(i);
    return bytes;
}

export function pngSize(data) {
    if (!data)
        return null;
    let bytes;
    try {
        bytes = bytesFromBase64(data);
    } catch {
        return null;
    }
    if (bytes.length < 24)
        return null;
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const ihdr = String.fromCharCode(bytes[12], bytes[13], bytes[14], bytes[15]);
    if (ihdr !== 'IHDR')
        return null;
    return {width: view.getUint32(16), height: view.getUint32(20)};
}

export function imageTokens(width, height) {
    let w = Number(width);
    let h = Number(height);
    if (!Number.isFinite(w) || !Number.isFinite(h) || w <= 0 || h <= 0)
        return 0;
    const longSide = Math.max(w, h);
    if (longSide > 2048) {
        const scale = 2048 / longSide;
        w *= scale;
        h *= scale;
    }
    const shortSide = Math.min(w, h);
    if (shortSide > 768) {
        const scale = 768 / shortSide;
        w *= scale;
        h *= scale;
    }
    const tiles = Math.ceil(w / 512) * Math.ceil(h / 512);
    return 85 + 170 * tiles;
}

export function splitSent(sent, request) {
    const text = String(sent ?? '');
    const ask = String(request ?? '');
    const requestLen = ask && text.startsWith(ask) ? ask.length : 0;
    const rest = text.slice(requestLen);
    const match = rest.match(/\n*Focused terminal:[\s\S]*?(?:```[\s\S]*?```|No new output since the last prompt\.)/);
    const terminal = match ? match[0].length : 0;
    return {request: requestLen, terminal, other: rest.length - terminal};
}

export function allocateTokens(weights, total) {
    const rows = Object.entries(weights).map(([key, weight]) => ({
        key,
        weight: Math.max(0, Number(weight) || 0),
        tokens: 0,
        frac: 0,
    }));
    const budget = Math.max(0, Math.round(Number(total) || 0));
    const sum = rows.reduce((count, row) => count + row.weight, 0);
    if (sum <= 0 || budget <= 0)
        return rows.map(row => ({key: row.key, tokens: 0}));
    for (const row of rows) {
        const exact = row.weight / sum * budget;
        row.tokens = Math.floor(exact);
        row.frac = exact - row.tokens;
    }
    let left = budget - rows.reduce((count, row) => count + row.tokens, 0);
    const order = rows
        .map((row, index) => ({index, frac: row.frac, weight: row.weight}))
        .sort((a, b) => b.frac - a.frac || b.weight - a.weight || a.index - b.index);
    for (let n = 0; n < left; n++)
        rows[order[n].index].tokens += 1;
    return rows.map(row => ({key: row.key, tokens: row.tokens}));
}

function historyChars(messages, end) {
    let count = 0;
    for (let i = 0; i < end; i++)
        count += String(messages[i]?.sentText || messages[i]?.text || '').length;
    return count;
}

export function contextComposition(messages, instructionChars) {
    const list = Array.isArray(messages) ? messages : [];
    let last = -1;
    for (let i = list.length - 1; i >= 0; i--) {
        if (list[i]?.role === 'user' && Number.isFinite(list[i].inputTokens)) {
            last = i;
            break;
        }
    }
    if (last < 0)
        return null;
    const message = list[last];
    const total = Math.max(0, Math.round(message.inputTokens));
    const stored = message.context;
    const parts = stored ? null : splitSent(message.sentText || message.text || '', message.text || '');
    const shot = Math.min(total, Math.max(0, Math.round(stored?.shotTokens || 0)));
    const weights = {
        instructions: stored ? stored.instructions || 0 : instructionChars || 0,
        history: historyChars(list, last),
        request: stored ? stored.request || 0 : parts.request,
        terminal: stored ? stored.terminal || 0 : parts.terminal,
        other: stored ? stored.other || 0 : parts.other,
    };
    const shares = allocateTokens(weights, total - shot);
    const byKey = Object.fromEntries(shares.map(row => [row.key, row.tokens]));
    const rows = Object.keys(LABELS).map(key => ({
        key,
        label: LABELS[key],
        tokens: key === 'screenshot' ? shot : byKey[key] || 0,
    }));
    return {total, rows};
}
