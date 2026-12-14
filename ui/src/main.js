import { getCurrentWindow } from '@tauri-apps/api/window';
import { ageLabel, elapsedLabel } from './logic/age.js';
import { allowFrom, clipboardText, decision, decide, freshLines } from './logic/context.js';
import { contextComposition, imageTokens, pngSize } from './logic/context-mix.js';
import { isPowerShellHost } from './logic/shell-app.js';
import { chatTitle, emptyIndex, normalizeIndex, upsertChat } from './logic/chats.js';
import {
    BASH_HELPER, FISH_HELPER, ZSH_HELPER, commandBody, commandOutput, consoleDone, consoleStart,
    expectOk, groupExpect, groupName, hiddenScript, hookLine, makeRunId, normalizeShell, parseRun, promptCount, reportsResult, resultsHeader, resultsText,
} from './logic/guided.js';
import { GUIDED_TEXT, TERMINAL_ACTION_TEXT } from './logic/markdown.js';
import { withEnter } from './logic/insert.js';
import { isShellLang, isTerminalAction, linkSpans, markdownBlocks, shellFromLang } from './logic/markdown.js';
import { ASSISTANT_ID, host, onClipboard, onDelta, onFocus, onPlacement, onSignInFailed, onSignedIn } from './host.js';

const POLICY = 'Give only the next step, then wait. Do not give a full lecture or the later steps. You can read application context. You cannot directly control apps or send anything to them automatically. A command or action can be suggested to the user and they will be able to click on the action to send it to the application.';
const SHELL_HINT = 'Turn on psmux for better app integration';

const RUN_RULE = 'When a terminal is connected, each group the user can run goes in its own fenced block. Start the fence with the shell name and terminal-action, for example ```bash terminal-action or ```powershell terminal-action. The shell name is bash, zsh, fish, or powershell. Name the shell at the prompt. After ssh, name the remote shell. Inline code does not make a Run button. One fence is one Run button. A blank line stays in the fence. The default is one fence per group. A request for grouped commands means every group is its own fence in this reply. Do not wrap separate groups in one subshell. Several fences get Run All. Use one fence only when the user asks for a script, one file, or one code block.';

const $ = id => document.getElementById(id);
const history = $('history');
const errorBox = $('error');

let allow = allowFrom(null);
let clipboard = {clipboard: '', primary: ''};
let facts = { host: '', packages: '', graphics: '' };
let messages = [];
let chats = emptyIndex();
let chatId = '';
let model = '';
let mode = 'standard';
let working = { appId: '', name: '', title: '', pid: 0 };
let terminal = null;
let shots = new Map();
let shotAt = new Map();
let runs = new Map();
let sendMarks = new Map();
let sending = false;
let followBottom = true;
let painting = false;
let placing = false;
let streamFrame = 0;
let placeFrame = 0;
let cacheKey = '';
let signedIn = false;
let sessionReady = false;
let profile = { name: '', email: '' };
let dockMode = 'left';
let submitCtrl = false;
let scheme = 'default';
const FONT_MIN = 10;
const FONT_MAX = 20;
const FONT_DEFAULT = 13;
let fontSize = FONT_DEFAULT;
let plainCopy = false;
const COPY_STYLE = ['color', 'font-weight', 'font-style', 'font-family', 'text-decoration-line', 'white-space'];

function showError(error) {
    const text = error?.message || String(error || '');
    errorBox.hidden = !text;
    errorBox.textContent = text;
}

function setStatus(text) {
    if (!text)
        return;
    showError(text);
}

async function loadJson(name, fallback) {
    const text = await host.readData(name);
    if (!text)
        return fallback;
    try {
        return JSON.parse(text);
    } catch {
        return fallback;
    }
}

function shotId() {
    return working.appId && working.appId !== ASSISTANT_ID ? working.appId : '';
}

function terminalOn() {
    return terminal?.kind === 'terminal' && Boolean(terminal.text?.trim());
}

function terminalContext() {
    return terminal?.kind === 'terminal';
}

function actionsOn() {
    return terminalOn() && decision(allow, 'terminalInstructions') === 'allow';
}

function developerText() {
    const parts = [POLICY];
    if (terminalOn()) {
        parts.push(RUN_RULE);
        if (actionsOn())
            parts.push(TERMINAL_ACTION_TEXT);
        if (mode === 'guided')
            parts.push(GUIDED_TEXT);
    }
    if (facts.graphics && decision(allow, 'graphics') === 'allow')
        parts.push(facts.graphics);
    if (facts.host && decision(allow, 'host') === 'allow')
        parts.push(facts.host);
    return parts.filter(Boolean).join('\n\n');
}

function tokenCountText(count) {
    const number = Math.round(Number(count));
    if (!Number.isFinite(number))
        return '';
    const value = Math.abs(number);
    const sign = number < 0 ? '-' : '';
    if (value < 1000)
        return `${sign}${value}`;
    const scale = value >= 1e9 ? 1e9 : value >= 1e6 ? 1e6 : 1e3;
    const suffix = value >= 1e9 ? 'b' : value >= 1e6 ? 'm' : 'k';
    const scaled = value / scale;
    return `${sign}${scaled >= 100 ? Math.floor(scaled) : (Math.floor(scaled * 10) / 10).toFixed(1)}${suffix}`;
}

function detailCount(count) {
    const number = Math.round(Number(count));
    return Number.isFinite(number) ? number.toLocaleString('en-US') : '';
}

function percentNumber(part, whole) {
    if (!Number.isFinite(part) || !Number.isFinite(whole) || whole <= 0)
        return 0;
    return Math.round((part / whole) * 100);
}

function percentText(part, whole) {
    return `${percentNumber(part, whole)}%`;
}

function ratioText(part, whole) {
    if (!Number.isFinite(part) || !Number.isFinite(whole) || whole <= 0)
        return '0.0%';
    return `${(Math.round((part / whole) * 1000) / 10).toFixed(1)}%`;
}

function durationText(ms) {
    const value = Number(ms);
    if (!Number.isFinite(value) || value < 500)
        return '0 seconds';
    return elapsedLabel(value);
}

function sentView(message) {
    if (!Number.isFinite(message?.sentAt))
        return null;
    const when = new Date(message.sentAt);
    const clock = when.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit', second: '2-digit' }).replace(/\s+/g, '\u00A0');
    const day = when.toLocaleDateString();
    const today = new Date().toLocaleDateString();
    const yesterday = new Date(Date.now() - 86400000).toLocaleDateString();
    const label = day === today ? 'Today' : day === yesterday ? 'Yesterday' : day;
    const short = `${label} ${clock}`;
    return { short, full: `${day} ${clock}` };
}

function cacheAccount(message) {
    const input = Number(message?.inputTokens);
    const cached = Number(message?.cachedTokens);
    if (!Number.isFinite(input) || !Number.isFinite(cached))
        return null;
    return { input, cached };
}

function chatTotals() {
    let input = 0;
    let output = 0;
    let cached = 0;
    let thinking = 0;
    let any = false;
    let hasCache = false;
    for (const message of messages) {
        if (message.role === 'user' && Number.isFinite(message.inputTokens)) {
            input += message.inputTokens;
            any = true;
            const account = cacheAccount(message);
            if (account) {
                hasCache = true;
                cached += account.cached;
            }
        } else if (message.role === 'assistant') {
            if (Number.isFinite(message.outputTokens)) {
                output += message.outputTokens;
                any = true;
            }
            if (Number.isFinite(message.elapsedMs))
                thinking += message.elapsedMs;
        }
    }
    return { input, output, cached, thinking, any, hasCache };
}

function byteLabel(count) {
    const n = Math.max(0, Math.round(Number(count) || 0));
    return `${n.toLocaleString('en-US')} bytes`;
}

function utf8Bytes(text) {
    return new TextEncoder().encode(String(text ?? '')).length;
}

function pngBytes(data) {
    if (!data)
        return 0;
    const pad = data.endsWith('==') ? 2 : data.endsWith('=') ? 1 : 0;
    return Math.max(0, Math.floor(data.length * 3 / 4) - pad);
}

function terminalKey() {
    const pane = terminal?.paneId || `${working.appId}:${working.pid || 0}`;
    return `${chatId}|${pane}`;
}

function terminalPart() {
    const key = terminalKey();
    const mark = sendMarks.get(key);
    const { fresh, lines } = freshLines(mark || [], terminal?.text || '');
    const where = [terminal?.title, terminal?.directory].filter(Boolean).join(' ');
    let block;
    if (!mark)
        block = `Focused terminal: ${where}\n\n\`\`\`\n${fresh.slice(-12000)}\n\`\`\``;
    else if (fresh)
        block = `Focused terminal: ${where} (new lines since the last prompt)\n\n\`\`\`\n${fresh.slice(-12000)}\n\`\`\``;
    else
        block = `Focused terminal: ${where}. No new output since the last prompt.`;
    return { key, lines, block };
}

function markTerminalSent(key, lines) {
    if (key && lines)
        sendMarks.set(key, lines);
}

function terminalDetail() {
    const text = terminal?.text?.trim() || '';
    if (!text)
        return '';
    return terminalPart().block;
}

function setSection(name, text, checked) {
    const box = $(`ctx-${name}`);
    if (box && name !== 'policy')
        box.checked = checked;
    const body = $(`ctx-${name}-body`);
    if (body.textContent !== text)
        body.textContent = text;
    const empty = text === 'Host facts are still loading.' || text === 'Package names are still loading.' || text === 'Graphics facts are still loading.' || text === 'No terminal text yet.';
    $(`ctx-${name}-bytes`).textContent = byteLabel(utf8Bytes(empty ? '' : text));
}

function clipLine(text) {
    return String(text || '').replace(/\s*\n\s*/g, ' ').trim();
}

function paintClipboard() {
    const on = decision(allow, 'clipboard') === 'allow';
    $('clip-card').classList.toggle('on', on);
    mark($('clip-mark'), on);
    const box = $('clip-preview');
    const linux = document.documentElement.dataset.os === 'linux';
    const next = linux ? `${clipLine(clipboard.clipboard)}\n${clipLine(clipboard.primary)}` : clipboard.clipboard;
    if (box.dataset.text === next)
        return;
    box.dataset.text = next;
    box.replaceChildren();
    if (!linux) {
        box.textContent = next;
        return;
    }
    for (const line of next.split('\n')) {
        const row = document.createElement('div');
        row.className = 'clip-line';
        row.textContent = line;
        box.append(row);
    }
}

function mark(node, on) {
    node.classList.toggle('on', on);
}

function paintHeader() {
    $('app-name').textContent = working.title || working.name || 'No app';
    const source = terminal?.source === 'native' ? 'Native' : terminalOn() ? 'tmux' : working.appId ? 'Basic' : '';
    const method = $('method');
    method.textContent = source;
    method.className = source === 'Native' ? 'integration-native' : source === 'tmux' ? 'integration-tmux' : 'integration-basic';
    const stamp = shotAt.get(working.appId) || 0;
    $('age').textContent = stamp ? ageLabel((Date.now() * 1000 - stamp) / 1e6) : '';
    $('mode').textContent = mode === 'guided' ? 'G' : 'S';
    $('mode').title = mode === 'guided' ? 'Guided' : 'Standard';
    const totals = chatTotals();
    $('usage').hidden = !totals.any;
    if (totals.any) {
        $('usage-main').textContent = `${tokenCountText(totals.input)} in · ${tokenCountText(totals.output)} out`;
        $('usage-ratio').hidden = !totals.hasCache;
        $('usage-ratio').textContent = totals.hasCache ? `${percentText(totals.cached, totals.input)} cached` : '';
    }
    const termOn = decision(allow, 'terminal', working.appId || 'none') === 'allow';
    const shotOn = decision(allow, 'screenshot', shotId() || 'none') === 'allow';
    const text = terminal?.text?.trim() || '';
    $('term-card').hidden = !text;
    $('term-preview').textContent = text.split('\n').slice(-8).join('\n');
    $('term-card').classList.toggle('on', termOn);
    mark($('term-mark'), termOn);
    const image = shots.get(shotId());
    $('shot-card').hidden = !image?.pngBase64;
    if (image?.pngBase64)
        $('shot-preview').src = `data:image/png;base64,${image.pngBase64}`;
    $('shot-card').classList.toggle('on', shotOn);
    mark($('shot-mark'), shotOn);
    paintClipboard();
    const open = !$('detail-list').hidden;
    $('cards').hidden = open;
    const data = terminalDetail();
    setSection('policy', POLICY, true);
    setSection('host', facts.host || 'Host facts are still loading.', decision(allow, 'host') === 'allow');
    setSection('packages', facts.packages || 'Package names are still loading.', decision(allow, 'packages') === 'allow');
    setSection('graphics', facts.graphics || 'Graphics facts are still loading.', decision(allow, 'graphics') === 'allow');
    $('ctx-actions').disabled = terminal?.kind !== 'terminal';
    setSection('actions', TERMINAL_ACTION_TEXT, decision(allow, 'terminalInstructions') === 'allow');
    setSection('data', data || 'No terminal text yet.', termOn);
    const clipBody = clipboardText(document.documentElement.dataset.os, clipboard.clipboard, clipboard.primary);
    const clipOn = decision(allow, 'clipboard') === 'allow';
    setSection('clip', clipBody, clipOn);
    $('ctx-shot-row').hidden = !image?.pngBase64;
    if (image?.pngBase64) {
        $('ctx-shot').checked = shotOn;
        $('ctx-shot-bytes').textContent = byteLabel(pngBytes(image.pngBase64));
        const shot = $('ctx-shot-body');
        if (shot.dataset.len !== String(image.pngBase64.length)) {
            shot.dataset.len = String(image.pngBase64.length);
            shot.src = `data:image/png;base64,${image.pngBase64}`;
        }
    }
    const showWorkspace = $('workspace').hidden && sessionReady && signedIn;
    $('workspace').hidden = !sessionReady || !signedIn;
    if (showWorkspace)
        fitPrompt();
    $('gate').hidden = sessionReady && signedIn;
    $('gate-loading').hidden = sessionReady;
    $('gate-sign').hidden = !sessionReady || signedIn;
    for (const id of ['dock-left', 'dock-off', 'dock-right'])
        $(id).classList.toggle('on', id === `dock-${dockMode === 'off' ? 'off' : dockMode}`);
    syncRunButtons();
    syncResize();
    document.documentElement.classList.toggle('run-off', !terminalContext());
}

function syncResize() {
    const grip = $('resize');
    const docked = dockMode === 'left' || dockMode === 'right';
    grip.hidden = !docked;
    grip.classList.toggle('left', dockMode === 'left');
    grip.classList.toggle('right', dockMode === 'right');
}

$('resize').addEventListener('pointerdown', event => {
    if (event.button !== 0 || (dockMode !== 'left' && dockMode !== 'right'))
        return;
    event.preventDefault();
    event.stopPropagation();
    const grip = $('resize');
    const startX = event.screenX;
    const side = dockMode;
    let startWidth = 0;
    let scale = 1;
    let ready = false;
    const waiting = [];
    grip.setPointerCapture(event.pointerId);
    Promise.all([
        host.beginResize(),
        getCurrentWindow().scaleFactor(),
        getCurrentWindow().outerSize(),
    ]).then(([, factor, size]) => {
        scale = factor || 1;
        startWidth = size.width;
        ready = true;
        for (const x of waiting)
            host.setWidth(widthAt(x)).catch(() => {});
        waiting.length = 0;
    }).catch(showError);
    const widthAt = screenX => {
        const delta = Math.round((screenX - startX) * scale);
        const next = side === 'right' ? startWidth - delta : startWidth + delta;
        return Math.max(210, next);
    };
    const move = ev => {
        if (!ready)
            waiting.push(ev.screenX);
        else
            host.setWidth(widthAt(ev.screenX)).catch(() => {});
    };
    const up = ev => {
        grip.removeEventListener('pointermove', move);
        grip.removeEventListener('pointerup', up);
        grip.removeEventListener('pointercancel', up);
        const done = ready ? host.setWidth(widthAt(ev.screenX)) : Promise.resolve();
        done.finally(() => host.finishResize()).catch(showError);
    };
    grip.addEventListener('pointermove', move);
    grip.addEventListener('pointerup', up);
    grip.addEventListener('pointercancel', up);
});

function syncRunButtons() {
    const on = terminalOn();
    for (const button of document.querySelectorAll('.play, .run-all'))
        button.disabled = !on;
}

function nearBottom() {
    return history.scrollHeight - history.scrollTop - history.clientHeight <= 12;
}

function stopStreamPaint() {
    if (!streamFrame)
        return;
    cancelAnimationFrame(streamFrame);
    streamFrame = 0;
}

function queueStreamPaint() {
    if (streamFrame)
        return;
    streamFrame = requestAnimationFrame(() => {
        streamFrame = 0;
        paintStream();
    });
}

function openFence(text) {
    let open = '';
    for (const line of String(text ?? '').split('\n')) {
        const fence = /^(```+|~~~+)/.exec(line.trim());
        if (!fence)
            continue;
        const mark = fence[1].slice(0, 3);
        if (!open)
            open = mark;
        else if (line.trim() === open)
            open = '';
    }
    return open;
}

function streamShown(text) {
    const source = String(text ?? '');
    if (!source || source.endsWith('\n'))
        return source;
    const cut = source.lastIndexOf('\n');
    const head = cut >= 0 ? source.slice(0, cut + 1) : '';
    const tail = cut >= 0 ? source.slice(cut + 1) : source;
    if (/^`|^~{3}/.test(tail) || openFence(head))
        return head;
    return source;
}

function paintStream() {
    const message = messages[messages.length - 1];
    const last = history.lastElementChild;
    if (!message || message.role !== 'assistant' || !last) {
        render();
        return;
    }
    const shown = streamShown(message.text);
    if (shown === (last.dataset.shown ?? ''))
        return;
    painting = true;
    const next = renderMessage({ ...message, text: shown });
    next.dataset.shown = shown;
    last.replaceWith(next);
    if (followBottom)
        history.scrollTop = history.scrollHeight;
    painting = false;
}

function stickToBottom() {
    followBottom = true;
    placing = true;
    if (placeFrame)
        cancelAnimationFrame(placeFrame);
    let last = -1;
    let stable = 0;
    let ticks = 0;
    const step = () => {
        if (!followBottom) {
            placing = false;
            placeFrame = 0;
            return;
        }
        const end = Math.max(0, history.scrollHeight - history.clientHeight);
        history.scrollTop = end;
        ticks += 1;
        if (Math.abs(end - last) < 1)
            stable += 1;
        else
            stable = 0;
        last = end;
        if ((stable >= 6 && ticks >= 8) || ticks >= 40) {
            placing = false;
            placeFrame = 0;
            return;
        }
        placeFrame = requestAnimationFrame(step);
    };
    placeFrame = requestAnimationFrame(step);
}

function render() {
    stopStreamPaint();
    painting = true;
    history.replaceChildren();
    for (const message of messages)
        history.append(renderMessage(message));
    if (followBottom)
        history.scrollTop = history.scrollHeight;
    painting = false;
    paintHeader();
}

function copyIcon() {
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('viewBox', '0 0 16 16');
    const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    path.setAttribute('d', 'M0 3c0-1.645 1.355-3 3-3h5c1.645 0 3 1.355 3 3 0 .55-.45 1-1 1s-1-.45-1-1c0-.57-.43-1-1-1H3c-.57 0-1 .43-1 1v5c0 .57.43 1 1 1 .55 0 1 .45 1 1s-.45 1-1 1c-1.645 0-3-1.355-3-3zm5 5c0-1.645 1.355-3 3-3h5c1.645 0 3 1.355 3 3v5c0 1.645-1.355 3-3 3H8c-1.645 0-3-1.355-3-3zm2 0v5c0 .57.43 1 1 1h5c.57 0 1-.43 1-1V8c0-.57-.43-1-1-1H8c-.57 0-1 .43-1 1');
    svg.append(path);
    return svg;
}

function playIcon() {
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('viewBox', '0 0 16 16');
    const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    path.setAttribute('d', 'M5 3.5v9l7-4.5z');
    svg.append(path);
    return svg;
}

function checkIcon() {
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('viewBox', '0 0 16 16');
    const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    path.setAttribute('d', 'M3 8.5 6.5 12 13 4');
    path.setAttribute('fill', 'none');
    path.setAttribute('stroke', 'currentColor');
    path.setAttribute('stroke-width', '1.8');
    svg.append(path);
    return svg;
}

function flashCopy(button) {
    if (!button)
        return;
    button.classList.add('copied');
    button.replaceChildren(checkIcon());
    clearTimeout(button._copied);
    button._copied = setTimeout(() => {
        button.classList.remove('copied');
        button.replaceChildren(copyIcon());
    }, 5000);
}

async function copyImage(url, button) {
    try {
        const response = await fetch(url);
        const blob = await response.blob();
        await navigator.clipboard.write([new ClipboardItem({ [blob.type]: blob })]);
        flashCopy(button);
    } catch (error) {
        showError(error);
    }
}

async function copyText(text, button) {
    try {
        await navigator.clipboard.writeText(text);
        showClipboard({clipboard: text, primary: clipboard.primary});
        flashCopy(button);
    } catch (error) {
        showError(error);
    }
}

function promptCopyText(message) {
    const when = sentView(message);
    const account = cacheAccount(message);
    const lines = [];
    if (when)
        lines.push(when.full);
    if (account) {
        lines.push(`In ${detailCount(account.input)}`);
        lines.push(`Cached ${detailCount(account.cached)}`);
        lines.push(`Uncached ${detailCount(Math.max(0, account.input - account.cached))}`);
        lines.push(`Cache Ratio ${ratioText(account.cached, account.input)}`);
    }
    lines.push(message.text ?? '');
    return lines.join('\n');
}

function isCommandPart(part) {
    return part.type === 'code'
        && (isTerminalAction(part.lang) || isShellLang(part.lang))
        && Boolean(commandBody(part.text));
}

function commandParts(message) {
    return markdownBlocks(message.text || '').filter(isCommandPart);
}

function renderMessage(message) {
    const block = document.createElement('article');
    block.className = message.role === 'user' ? 'user-message' : 'assistant-message';
    if (message.role === 'user') {
        const head = document.createElement('div');
        head.className = 'prompt-head';
        const when = sentView(message);
        if (when) {
            const date = document.createElement('span');
            date.className = 'when';
            date.textContent = when.short;
            date.title = when.full;
            head.append(date);
        }
        const account = cacheAccount(message);
        if (account) {
            const chip = document.createElement('button');
            chip.type = 'button';
            chip.className = `cache-chip${percentNumber(account.cached, account.input) >= 80 ? ' good' : ''}`;
            chip.textContent = `${percentText(account.cached, account.input)} cached`;
            chip.addEventListener('click', event => {
                event.stopPropagation();
                togglePromptStats(message, event.currentTarget.closest('article'));
            });
            head.append(chip);
        }
        const copy = document.createElement('button');
        copy.type = 'button';
        copy.className = 'copy';
        copy.title = 'Copy';
        copy.append(copyIcon());
        copy.addEventListener('click', () => copyText(promptCopyText(message), copy));
        head.append(copy);
        block.append(head);
        if (statsFor === message)
            block.append(promptStatsPanel(message));
        const body = document.createElement('div');
        body.className = 'prompt-body';
        body.textContent = message.summary || message.text;
        block.append(body);
        return block;
    }
    const head = document.createElement('div');
    head.className = 'ai-head';
    if (Number.isFinite(message.elapsedMs)) {
        const time = document.createElement('span');
        time.textContent = elapsedLabel(message.elapsedMs);
        head.append(time);
    }
    if (Number.isFinite(message.outputTokens)) {
        const out = document.createElement('span');
        out.textContent = `Out ${detailCount(message.outputTokens)}`;
        head.append(out);
    }
    if (head.childNodes.length)
        block.append(head);
    if (!message.text) {
        const wait = document.createElement('div');
        wait.className = 'md thinking-line';
        const mark = document.createElement('span');
        mark.className = 'thumper';
        mark.setAttribute('aria-hidden', 'true');
        const label = document.createElement('span');
        label.textContent = 'Thinking';
        wait.append(mark, label);
        block.append(wait);
        return block;
    }
    const parts = markdownBlocks(message.text);
    const commands = parts.filter(isCommandPart);
    let seen = 0;
    for (const part of parts) {
        if (part.type === 'code') {
            block.append(codeCard(part));
            if (isCommandPart(part)) {
                seen += 1;
                if (commands.length > 1 && seen === commands.length)
                    block.append(runAllButton(commands));
            }
            continue;
        }
        const line = document.createElement('div');
        line.className = 'md';
        fillLinks(line, part.text || (part.type === 'rule' ? '—' : ''));
        block.append(line);
    }
    return block;
}

function fillLinks(node, text) {
    for (const span of linkSpans(text)) {
        if (span.type !== 'link') {
            node.append(document.createTextNode(span.text));
            continue;
        }
        const link = document.createElement('a');
        link.href = span.href;
        link.textContent = span.label;
        link.title = span.href;
        link.addEventListener('click', event => {
            event.preventDefault();
            host.openUrl(span.href).catch(showError);
        });
        node.append(link);
    }
}

function copyButton(text) {
    const copy = document.createElement('button');
    copy.type = 'button';
    copy.className = 'copy';
    copy.title = 'Copy';
    copy.append(copyIcon());
    copy.addEventListener('click', () => copyText(text, copy));
    return copy;
}

function copyCard(text) {
    const card = document.createElement('div');
    card.className = 'md-code';
    const pre = document.createElement('pre');
    pre.textContent = text;
    card.append(pre, copyButton(text));
    return card;
}

function codeCard(part) {
    const wrap = document.createElement('div');
    const commands = isTerminalAction(part.lang) || isShellLang(part.lang);
    if (!commands) {
        wrap.append(copyCard(part.text));
        return wrap;
    }
    const shown = commandBody(part.text);
    if (!shown) {
        wrap.append(copyCard(part.text));
        return wrap;
    }
    const shell = document.createElement('div');
    shell.className = 'command-shell';
    const body = document.createElement('pre');
    body.textContent = shown;
    const play = document.createElement('button');
    play.type = 'button';
    play.className = 'play';
    play.title = 'Run';
    play.dataset.unit = part.text;
    play.append(playIcon());
    play.addEventListener('click', () => runCommand(part.text, mode === 'guided', part.lang));
    shell.append(body, copyButton(shown), play);
    wrap.append(shell);
    return wrap;
}

function runAllButton(parts) {
    const all = document.createElement('button');
    all.type = 'button';
    all.className = 'run-all';
    all.textContent = 'Run All';
    const text = parts.map(part => part.text.trim()).filter(Boolean).join('\n\n');
    all.addEventListener('click', () => runCommand(text, mode === 'guided', parts[0].lang));
    return all;
}

function bar(part, whole) {
    const track = document.createElement('div');
    track.className = 'bar';
    const fill = document.createElement('i');
    fill.style.width = `${percentNumber(part, whole)}%`;
    track.append(fill);
    return track;
}

function statRow(name, value) {
    const row = document.createElement('div');
    row.className = 'stat';
    const left = document.createElement('span');
    left.textContent = name;
    const right = document.createElement('span');
    right.textContent = value;
    row.append(left, right);
    return row;
}

let statsFor = null;

function promptStatsPanel(message) {
    const account = cacheAccount(message);
    const when = sentView(message);
    const reply = messages[messages.indexOf(message) + 1];
    const output = reply?.role === 'assistant' ? reply.outputTokens : 0;
    const box = document.createElement('div');
    box.className = 'prompt-stats';
    const date = document.createElement('div');
    date.className = 'when';
    date.textContent = when ? when.short : '';
    date.title = when ? when.full : '';
    const title = document.createElement('h3');
    title.textContent = `${ratioText(account.cached, account.input)} input cached`;
    box.append(date, title, bar(account.cached, account.input));
    box.append(statRow('Input', detailCount(account.input)));
    box.append(statRow('Cached', detailCount(account.cached)));
    box.append(statRow('Uncached', detailCount(Math.max(0, account.input - account.cached))));
    box.append(statRow('Output', detailCount(output || 0)));
    box.append(statRow('Thinking', durationText(reply?.elapsedMs)));
    return box;
}

function closePromptStats() {
    statsFor = null;
    for (const node of document.querySelectorAll('.prompt-stats'))
        node.remove();
}

function togglePromptStats(message, article) {
    const same = statsFor === message;
    closePromptStats();
    if (same || !article)
        return;
    statsFor = message;
    article.querySelector('.prompt-head').after(promptStatsPanel(message));
}

const MIX_COLOR = {
    instructions: '#9a9996',
    history: '#9141ac',
    terminal: '#3584e4',
    screenshot: '#33d17a',
    other: '#c061cb',
    request: '#e5a50a',
};

function compositionBlock(mix) {
    const box = document.createElement('div');
    box.className = 'mix';
    const title = document.createElement('h3');
    title.textContent = 'Context composition';
    const bar = document.createElement('div');
    bar.className = 'mix-bar';
    for (const row of mix.rows) {
        if (!row.tokens)
            continue;
        const seg = document.createElement('i');
        seg.style.width = `${Math.max(1, Math.round(row.tokens / mix.total * 1000) / 10)}%`;
        seg.style.background = MIX_COLOR[row.key];
        bar.append(seg);
    }
    box.append(title, bar);
    for (const row of mix.rows) {
        if (!row.tokens && row.key === 'other')
            continue;
        const line = document.createElement('div');
        line.className = 'mix-row';
        const name = document.createElement('span');
        const dot = document.createElement('i');
        dot.style.background = MIX_COLOR[row.key];
        name.append(dot, document.createTextNode(row.label));
        const count = document.createElement('span');
        count.textContent = detailCount(row.tokens);
        line.append(name, count);
        box.append(line);
    }
    const total = document.createElement('div');
    total.className = 'mix-total';
    const label = document.createElement('span');
    label.textContent = 'Total';
    const count = document.createElement('span');
    count.textContent = detailCount(mix.total);
    total.append(label, count);
    const note = document.createElement('p');
    note.className = 'mix-note';
    note.textContent = 'Latest prompt. Terminal text holds only the new lines since the prompt before it. Earlier screenshots stay out.';
    box.append(total, note);
    return box;
}

function fillSession() {
    const totals = chatTotals();
    const box = $('session');
    box.replaceChildren();
    const prompts = messages.filter(message => message.role === 'user').length;
    const title = document.createElement('h3');
    title.textContent = 'Session';
    const ratio = document.createElement('div');
    ratio.textContent = `${ratioText(totals.cached, totals.input)} input cached`;
    box.append(title, ratio, bar(totals.cached, totals.input));
    box.append(statRow('Prompts', String(prompts)));
    box.append(statRow('Input', detailCount(totals.input)));
    box.append(statRow('Cached', detailCount(totals.cached)));
    box.append(statRow('Uncached', detailCount(Math.max(0, totals.input - totals.cached))));
    box.append(statRow('Output', detailCount(totals.output)));
    box.append(statRow('Cache ratio', ratioText(totals.cached, totals.input)));
    box.append(statRow('Thinking', durationText(totals.thinking)));
    const mix = contextComposition(messages, developerText().length);
    if (mix)
        box.append(compositionBlock(mix));
    const list = document.createElement('div');
    list.className = 'session-list';
    for (const message of messages) {
        if (message.role !== 'user')
            continue;
        const account = cacheAccount(message);
        if (!account)
            continue;
        const row = document.createElement('div');
        row.className = 'session-row';
        const when = document.createElement('span');
        when.textContent = sentView(message)?.short || '';
        const pct = document.createElement('span');
        pct.textContent = percentText(account.cached, account.input);
        row.append(when, bar(account.cached, account.input), pct);
        list.append(row);
    }
    box.append(list);
    box.hidden = false;
}

async function runCommand(text, guided, lang) {
    showError('');
    if (!guided) {
        try {
            await host.insert(working.appId, terminal?.paneId || '', withEnter(text));
            await host.focusApp(working.appId);
        } catch (error) {
            showError(error);
        }
        return;
    }
    const body = commandBody(text);
    const end = await host.shellEnd(working.pid);
    const declared = shellFromLang(lang);
    const local = shellOf(end);
    const localHook = declared !== 'powershell'
        && (local === 'bash' || local === 'zsh' || local === 'fish')
        && Boolean(end?.tty) && await host.writeTty(end.tty, '');
    if (!end?.pid || !localHook) {
        const paneId = end?.paneId || terminal?.paneId || '';
        if (!paneId)
            return showError(new Error('Cannot write to the terminal.'));
        const shell = declared;
        const id = makeRunId();
        const name = groupName(text) || 'Command';
        const run = {
            id, name, shell, body: body || text, text,
            pid: end?.pid || 0, tty: end?.tty || '', paneId,
            expect: groupExpect(text), state: 'running', phase: 'wait', startedAt: Date.now(),
            code: null, output: '', sent: false, waitPrompt: false,
        };
        runs.set(id, run);
        try {
            await host.insert(working.appId, paneId, withEnter(hiddenScript(run.id, run.name, run.shell, run.body)));
            await host.focusApp(working.appId);
        } catch (error) {
            if (failRun(run, error?.message || String(error)))
                sendResults([...runs.values()]).catch(showError);
        }
        return;
    }
    const shell = local;
    const id = makeRunId();
    const name = groupName(text) || 'Command';
    const run = {
        id, name, shell, body, text,
        pid: end.pid, tty: end.tty, paneId: end.paneId || terminal?.paneId || '',
        expect: groupExpect(text), state: 'running', phase: 'hook', startedAt: Date.now(),
        code: null, output: '', sent: false, waitPrompt: end.atPrompt === false,
    };
    runs.set(id, run);
    try {
        const helper = shell === 'fish' ? FISH_HELPER : shell === 'zsh' ? ZSH_HELPER : BASH_HELPER;
        await host.ensureHelper(shell, helper);
        if (await host.helperFresh(end.pid, shell))
            await armRun(run);
        else if (!run.waitPrompt)
            await host.insert(working.appId, run.paneId, withEnter(hookLine(shell)));
        await host.focusApp(working.appId);
    } catch (error) {
        if (failRun(run, error?.message || String(error)))
            sendResults([...runs.values()]).catch(showError);
    }
}

function shellOf(end) {
    return normalizeShell(end?.shell);
}

function failRun(run, message) {
    run.state = 'done';
    run.code = 127;
    run.output = message;
    run.matched = false;
    run.seconds = Math.max(0, Math.round((Date.now() - run.startedAt) / 1000));
    paintRun(run);
    showError(new Error(message));
    return noteReport(run);
}

async function armRun(run) {
    await host.writePending(run.pid, run.id, promptCount(run.body));
    const wrote = await host.writeTty(run.tty, consoleStart(run.id, run.name));
    if (!wrote)
        throw new Error('Cannot write to the terminal.');
    await host.killWinch(run.pid);
    run.phase = 'arming';
}

function latestCommandKeys() {
    for (let i = messages.length - 1; i >= 0; i -= 1) {
        const message = messages[i];
        if (message.role !== 'assistant')
            continue;
        const blocks = commandParts(message);
        if (!blocks.length)
            continue;
        const last = blocks[blocks.length - 1];
        const joined = blocks.map(part => part.text.trim()).filter(Boolean).join('\n\n');
        return {
            lastBody: commandBody(last.text),
            wholeBody: commandBody(joined),
        };
    }
    return { lastBody: '', wholeBody: '' };
}

let checking = false;

async function checkRuns() {
    if (checking)
        return;
    checking = true;
    let report = false;
    try {
        for (const run of runs.values()) {
            if (run.state !== 'running')
                continue;
            if (run.phase === 'arming') {
                await host.insert(working.appId, run.paneId, withEnter(run.body));
                run.phase = 'wait';
                continue;
            }
            if (run.phase === 'hook') {
                if (!(await host.writeTty(run.tty, ''))) {
                    await host.insert(working.appId, run.paneId, withEnter(hiddenScript(run.id, run.name, run.shell, run.body)));
                    run.phase = 'wait';
                    continue;
                }
                if (await host.helperFresh(run.pid, run.shell))
                    await armRun(run);
                else if (run.waitPrompt) {
                    const again = await host.shellEnd(working.pid);
                    if (again?.atPrompt && again.pid) {
                        run.pid = again.pid;
                        run.tty = again.tty || run.tty;
                        run.shell = shellOf(again);
                        run.waitPrompt = false;
                        run.startedAt = Date.now();
                        await host.ensureHelper(run.shell, run.shell === 'fish' ? FISH_HELPER : run.shell === 'zsh' ? ZSH_HELPER : BASH_HELPER);
                        await host.insert(working.appId, run.paneId, withEnter(hookLine(run.shell)));
                    }
                } else if (await hookRejected(run)) {
                    await host.insert(working.appId, run.paneId, withEnter(hiddenScript(run.id, run.name, run.shell, run.body)));
                    run.phase = 'wait';
                }
                continue;
            }
            const statusFile = await host.readStatus(run.pid);
            let parsed = null;
            if (statusFile && statusFile.id === run.id) {
                run.code = statusFile.code;
                await host.clearStatus(run.pid);
                const seconds = Math.max(0, Math.round((Date.now() - run.startedAt) / 1000));
                const line = consoleDone(run.id, run.code, seconds);
                await host.writeTty(run.tty, line);
                parsed = parseRun(`${await paneText(run)}\n${line}`, run.id);
                await host.insert(working.appId, run.paneId, '\n');
            } else {
                parsed = parseRun(await paneText(run), run.id);
                if (parsed.state !== 'done')
                    continue;
                run.code = parsed.code;
            }
            run.state = 'done';
            run.seconds = parsed.seconds;
            run.output = commandOutput('', parsed.output, run.body);
            run.matched = expectOk(run.output, run.expect);
            paintRun(run);
            if (noteReport(run))
                report = true;
        }
        if ([...runs.values()].some(run => run.report && !run.sent))
            report = true;
    } finally {
        checking = false;
    }
    if (report)
        await sendResults([...runs.values()]);
}

function noteReport(run) {
    if (mode !== 'guided')
        return false;
    const keys = latestCommandKeys();
    if (!reportsResult(run, keys.lastBody, keys.wholeBody))
        return false;
    run.report = true;
    return true;
}

function paintRun(run) {
    const buttons = [...document.querySelectorAll('.play')];
    for (const button of buttons) {
        if (button.dataset.unit !== run.text && button.dataset.unit !== run.body)
            continue;
        const ok = run.code === 0 && run.matched !== false;
        button.classList.toggle('done-ok', run.state === 'done' && ok);
        button.classList.toggle('done-bad', run.state === 'done' && !ok);
        button.title = `${ok ? 'Success' : 'Failure'} · exit ${run.code}`;
    }
}

async function hookRejected(run) {
    const text = await paneText(run);
    return /no such file or directory/i.test(text) && /context-tap\/g\.(zsh|sh|fish)/.test(text);
}

async function paneText(run) {
    if (!run.paneId)
        return terminal?.text || '';
    try {
        return await host.capturePane(run.paneId, 2000);
    } catch {
        return '';
    }
}

let clipSeen = false;
let clipFlash = 0;

function showClipboard(next) {
    const clipboardText = String(next?.clipboard || '');
    const primary = String(next?.primary || '');
    const first = !clipSeen;
    clipSeen = true;
    if (clipboard.clipboard === clipboardText && clipboard.primary === primary)
        return;
    clipboard = {clipboard: clipboardText, primary};
    paintHeader();
    if (first)
        return;
    const card = $('clip-card');
    card.classList.add('fresh');
    clearTimeout(clipFlash);
    clipFlash = setTimeout(() => card.classList.remove('fresh'), 700);
}

async function refreshClipboard() {
    const next = await host.clipboard().catch(() => null);
    if (!next)
        return;
    if (document.documentElement.dataset.os === 'linux' && !document.hasFocus())
        return;
    showClipboard(next);
}

async function refreshContext() {
    if (!working.appId) {
        terminal = null;
        await refreshClipboard();
        paintHeader();
        return;
    }
    try {
        terminal = await host.terminal(working.appId, working.pid || 0, 200);
    } catch {
        terminal = null;
    }
    const shot = await host.capture(working.appId, false).catch(() => null);
    if (shot?.pngBase64) {
        shots.set(working.appId, shot);
        shotAt.set(working.appId, shot.timestampUs);
    }
    noteShellHint();
    await refreshClipboard();
    paintHeader();
}

function noteShellHint() {
    const linked = terminal?.kind === 'terminal';
    const shell = isPowerShellHost(working.name || working.appId, working.title);
    if (!linked && shell) {
        if (!errorBox.textContent || errorBox.textContent === SHELL_HINT)
            showError(SHELL_HINT);
        return;
    }
    if (errorBox.textContent === SHELL_HINT)
        showError('');
}

async function onFocusChange(event) {
    const previous = working.appId;
    if (event.appId === ASSISTANT_ID) {
        if (event.previousAppId)
            working = { ...working, appId: event.previousAppId, title: working.title };
    } else {
        working = {
            appId: event.appId,
            name: event.appId,
            title: event.title,
            pid: working.pid,
        };
    }
    const rows = await host.windows().catch(() => []);
    const row = rows.find(item => item.appId === (event.appId === ASSISTANT_ID ? event.previousAppId : event.appId));
    if (row)
        working = { appId: row.appId, name: row.name, title: row.title, pid: row.pid };
    if (event.appId === ASSISTANT_ID || previous !== working.appId || event.title)
        await refreshContext();
}

async function saveChats() {
    const row = {
        id: chatId,
        title: chatTitle(messages.find(item => item.role === 'user')?.text || 'New chat'),
        createdAt: Date.now(),
        turns: [],
        messages,
        cacheKey,
    };
    chats = upsertChat(chats, { ...row, turns: [] });
    const stored = normalizeIndex(chats);
    stored.chats = stored.chats.map(item => item.id === chatId ? { ...item, messages, cacheKey } : item);
    await host.writeData('chats.json', JSON.stringify(stored));
}

function fillChats() {
    const select = $('chat');
    const current = select.value;
    select.replaceChildren();
    const fresh = document.createElement('option');
    fresh.value = '';
    fresh.textContent = 'New Chat';
    select.append(fresh);
    for (const chat of chats.chats) {
        const option = document.createElement('option');
        option.value = chat.id;
        option.textContent = chat.title || 'Chat';
        select.append(option);
    }
    const known = [...select.options].some(option => option.value === chatId);
    select.value = known ? chatId : '';
    if (select.value === current && document.activeElement === select)
        return;
}

function openChat(id) {
    const found = chats.chats.find(chat => chat.id === id);
    chatId = id || newId();
    messages = found?.messages ? found.messages.map(item => ({ ...item })) : [];
    cacheKey = found?.cacheKey || newId();
    render();
    stickToBottom();
    fillChats();
}

function newId() {
    return Math.random().toString(16).slice(2, 10);
}

async function sendMessage(text, extra = {}) {
    const body = String(text || '').trim();
    if (!body || sending)
        return;
    if (!model)
        return showError(new Error('Sign in with ChatGPT first.'));
    sending = true;
    followBottom = true;
    $('send').disabled = true;
    showError('');
    if (!extra.keep) {
        $('prompt').value = '';
        fitPrompt();
    }
    const sentAt = Date.now();
    const user = { role: 'user', text: body, sentAt, summary: extra.summary || '', kind: extra.kind || '' };
    messages.push(user);
    messages.push({ role: 'assistant', text: '' });
    render();
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    await refreshContext();
    const sendTerm = terminalOn() && decision(allow, 'terminal', working.appId) === 'allow' && extra.kind !== 'results';
    const image = shots.get(shotId());
    const sendShot = Boolean(image?.pngBase64) && decision(allow, 'screenshot', shotId()) === 'allow';
    const clipBody = clipboardText(document.documentElement.dataset.os, clipboard.clipboard, clipboard.primary);
    let prompt = body;
    let attached = '';
    let terminalBlock = '';
    if (decision(allow, 'packages') === 'allow' && facts.packages) {
        const piece = `\n\nUser-installed packages:\n${facts.packages}`;
        prompt += piece;
        attached += piece;
    }
    const termPart = terminalOn() && decision(allow, 'terminal', working.appId) === 'allow' ? terminalPart() : null;
    if (sendTerm && termPart) {
        terminalBlock = `\n\n${termPart.block}`;
        prompt += terminalBlock;
    }
    if (sendShot) {
        const piece = `\n\nScreenshot of ${image.title} at ${image.timestampUs}.`;
        prompt += piece;
        attached += piece;
    }
    if (decision(allow, 'clipboard') === 'allow' && clipBody) {
        const piece = `\n\n${clipBody}`;
        prompt += piece;
        attached += piece;
    }
    const tail = `\n\napplication: ${terminalOn() ? 'terminal' : (working.title || 'none')}\nterminal_actions_available: ${terminalOn() ? 'true' : 'false'}`;
    prompt += tail;
    attached += tail;
    if (terminalOn()) {
        const piece = `\n${RUN_RULE}`;
        prompt += piece;
        attached += piece;
    }
    const shotSize = sendShot ? pngSize(image.pngBase64) : null;
    const instructions = developerText();
    user.context = {
        instructions: instructions.length,
        request: body.length,
        terminal: terminalBlock.length,
        other: attached.length,
        shotTokens: shotSize ? imageTokens(shotSize.width, shotSize.height) : 0,
    };
    const parts = [{ type: 'input_text', text: prompt }];
    if (sendShot)
        parts.push({ type: 'input_image', image_url: `data:image/png;base64,${image.pngBase64}` });
    const input = [{ role: 'developer', content: instructions }];
    for (const message of messages.slice(0, -2))
        input.push({ role: message.role, content: message.sentText || message.text });
    input.push({ role: 'user', content: parts });
    user.sentText = prompt;
    let unlisten = () => {};
    try {
        unlisten = await onDelta(partial => {
            messages[messages.length - 1].text = partial;
            queueStreamPaint();
        });
        const result = await host.reply(model, input, cacheKey);
        messages[messages.length - 1].text = result.text;
        messages[messages.length - 1].elapsedMs = Date.now() - sentAt;
        messages[messages.length - 1].outputTokens = result.output;
        user.inputTokens = result.input;
        user.cachedTokens = result.cached;
        if (termPart)
            markTerminalSent(termPart.key, termPart.lines);
        await saveChats();
        render();
        stickToBottom();
        return true;
    } catch (error) {
        messages.pop();
        messages.pop();
        render();
        if (!extra.keep) {
            $('prompt').value = body;
            fitPrompt();
        }
        showError(error);
        return false;
    } finally {
        unlisten();
        stopStreamPaint();
        sending = false;
        $('send').disabled = false;
    }
}

async function sendResults(list) {
    if (sending || mode !== 'guided')
        return;
    const fresh = list.filter(run => run.state === 'done' && !run.sent);
    if (!fresh.length)
        return;
    for (const run of fresh)
        run.sent = true;
    const include = decision(allow, 'terminal', working.appId) === 'allow';
    const ok = await sendMessage(resultsText(fresh, include), { summary: resultsHeader(fresh), kind: 'results', keep: true });
    if (!ok) {
        for (const run of fresh) {
            run.sent = false;
            run.report = false;
        }
    }
}

async function storeAllow(kind, id, checked) {
    decide(allow, kind, id, checked ? 'allow' : 'deny');
    await host.writeData('context-allow.json', JSON.stringify(allow));
    paintHeader();
}

async function saveLayout(extra) {
    const layout = await loadJson('layout.json', {});
    Object.assign(layout, extra);
    await host.writeData('layout.json', JSON.stringify(layout));
}

function styledCopyHtml(selection) {
    const range = selection.getRangeAt(0);
    const shell = document.createElement('div');
    shell.append(range.cloneContents());
    for (const node of [...shell.querySelectorAll('button, svg')])
        node.remove();
    const host = range.commonAncestorContainer.nodeType === 1
        ? range.commonAncestorContainer
        : range.commonAncestorContainer.parentElement;
    writeCopyStyle(shell, host);
    for (const node of shell.querySelectorAll('*')) {
        node.removeAttribute('class');
        node.removeAttribute('id');
        const live = sourceElement(node, selection);
        if (live)
            writeCopyStyle(node, live);
        else
            node.removeAttribute('style');
    }
    return shell.outerHTML;
}

function writeCopyStyle(node, live) {
    const computed = getComputedStyle(live);
    const parts = [];
    for (const prop of COPY_STYLE) {
        const value = computed.getPropertyValue(prop);
        if (!value)
            continue;
        if (prop === 'font-weight' && (value === '400' || value === 'normal'))
            continue;
        if (prop === 'font-style' && value === 'normal')
            continue;
        if (prop === 'text-decoration-line' && (value === 'none' || value === 'initial'))
            continue;
        parts.push(`${prop}: ${value}`);
    }
    if (parts.length)
        node.setAttribute('style', parts.join('; '));
    else
        node.removeAttribute('style');
}

function sourceElement(clone, selection) {
    const text = clone.textContent || '';
    let best = null;
    let bestLen = Infinity;
    for (const live of document.getElementsByTagName(clone.tagName)) {
        if (!selection.containsNode(live, true))
            continue;
        const liveText = live.textContent || '';
        if (text && liveText !== text && !liveText.includes(text))
            continue;
        if (liveText.length < bestLen) {
            best = live;
            bestLen = liveText.length;
        }
    }
    return best;
}

function applyFont(next) {
    const size = Math.round(Number(next));
    fontSize = Number.isFinite(size) ? Math.min(FONT_MAX, Math.max(FONT_MIN, size)) : FONT_DEFAULT;
    document.documentElement.style.fontSize = `${fontSize}px`;
    $('font-size').textContent = `${fontSize}px`;
    $('font-down').disabled = fontSize <= FONT_MIN;
    $('font-up').disabled = fontSize >= FONT_MAX;
}

function applyScheme(next) {
    scheme = next === 'light' || next === 'dark' ? next : 'default';
    if (scheme === 'default')
        delete document.documentElement.dataset.scheme;
    else
        document.documentElement.dataset.scheme = scheme;
    for (const button of document.querySelectorAll('.style-circle'))
        button.classList.toggle('on', button.dataset.scheme === scheme);
}

function showAccount() {
    $('account-button').hidden = !sessionReady || !signedIn;
    $('sign-in').hidden = !sessionReady || signedIn;
    $('account-button').textContent = profile.name || 'Signed in';
    $('account-name').textContent = profile.name || 'Signed in';
    $('account-email').textContent = profile.email || '';
}

async function applyDock(next) {
    const above = $('above').checked;
    try {
        await host.setPlacement(next, above);
        dockMode = next;
    } catch (error) {
        showError(error);
    }
    paintHeader();
}

async function boot() {
    host.buildInfo().then(text => { $('build-label').textContent = text; }).catch(() => {});
    allow = allowFrom(await loadJson('context-allow.json', null));
    const layout = await loadJson('layout.json', {});
    mode = layout.mode === 'guided' ? 'guided' : 'standard';
    const savedModel = typeof layout.model === 'string' ? layout.model : '';
    submitCtrl = Boolean(layout.submitCtrl);
    $('submit-ctrl').checked = submitCtrl;
    applyScheme(layout.scheme || 'default');
    applyFont(layout.fontSize);
    plainCopy = Boolean(layout.plainCopy);
    $('plain-copy').checked = plainCopy;
    chats = normalizeIndex(await loadJson('chats.json', null));
    const raw = await loadJson('chats.json', { chats: [] });
    if (Array.isArray(raw.chats)) {
        chats.chats = raw.chats.map(chat => ({
            ...normalizeIndex({ chats: [chat] }).chats[0],
            messages: chat.messages || [],
            cacheKey: chat.cacheKey || '',
        })).filter(chat => chat?.id);
    }
    openChat(chats.openId || chats.chats[0]?.id || '');
    try {
        profile = await host.profile();
    } catch (error) {
        showError(error);
        profile = { name: '', email: '' };
    }
    signedIn = Boolean(profile.signedIn);
    sessionReady = true;
    showAccount();
    if (signedIn) {
        const models = await host.models().catch(error => {
            showError(error);
            return [];
        });
        const select = $('model');
        for (const row of models) {
            const option = document.createElement('option');
            option.value = row.slug;
            option.textContent = row.displayName || row.slug;
            select.append(option);
        }
        if ([...select.options].some(option => option.value === savedModel))
            select.value = savedModel;
        model = select.value;
    }
    facts = await host.facts().catch(() => facts);
    const placement = await host.placement().catch(() => ({ mode: 'left', above: true }));
    dockMode = placement.mode || 'left';
    $('above').checked = placement.above !== false;
    const rows = await host.windows().catch(() => []);
    const focused = rows.find(row => row.focused && row.appId !== ASSISTANT_ID) || rows.find(row => row.appId !== ASSISTANT_ID);
    if (focused)
        working = { appId: focused.appId, name: focused.name, title: focused.title, pid: focused.pid };
    await refreshContext();
    stickToBottom();
    setInterval(() => { paintHeader(); checkRuns().catch(showError); }, 150);
    setInterval(() => { refreshClipboard().catch(() => {}); }, 700);
    onClipboard(showClipboard);
    window.addEventListener('focus', () => { refreshClipboard().catch(() => {}); });
}

$('composer').addEventListener('submit', event => {
    event.preventDefault();
    sendMessage($('prompt').value);
});
function fitPrompt() {
    const box = $('prompt');
    if (!box || $('workspace').hidden)
        return;
    if (!box.dataset.base) {
        const saved = box.value;
        box.value = '';
        box.style.height = '';
        const base = box.offsetHeight;
        box.value = saved;
        if (base < 8)
            return;
        box.dataset.base = String(base);
    }
    const base = Number(box.dataset.base);
    const limit = base * 5;
    box.style.height = 'auto';
    const next = Math.min(Math.max(box.scrollHeight, base), limit);
    box.style.height = `${next}px`;
}

$('prompt').addEventListener('input', fitPrompt);
new ResizeObserver(entries => {
    const width = Math.round(entries[0].contentRect.width);
    if (width === Number($('composer').dataset.width || 0))
        return;
    $('composer').dataset.width = String(width);
    fitPrompt();
}).observe($('composer'));
$('prompt').addEventListener('keydown', event => {
    if (event.key !== 'Enter' && event.code !== 'NumpadEnter')
        return;
    const sendNow = submitCtrl ? event.ctrlKey && !event.shiftKey : !event.shiftKey;
    if (!sendNow)
        return;
    event.preventDefault();
    sendMessage($('prompt').value);
});
$('mode').addEventListener('click', event => {
    event.stopPropagation();
    $('mode-menu').hidden = !$('mode-menu').hidden;
});
$('mode-menu').addEventListener('click', async event => {
    const next = event.target.closest('button')?.dataset?.mode;
    if (next !== 'standard' && next !== 'guided')
        return;
    event.stopPropagation();
    $('mode-menu').hidden = true;
    if (next === mode)
        return;
    mode = next;
    await saveLayout({ mode });
    paintHeader();
});
$('chat').addEventListener('change', () => {
    if (!$('chat').value) {
        openChat('');
        return;
    }
    openChat($('chat').value);
});
$('model').addEventListener('change', () => {
    model = $('model').value;
    saveLayout({ model }).catch(showError);
});
async function signIn() {
    setStatus('Waiting for Login to ChatGPT in your browser');
    $('menu').hidden = true;
    try {
        await host.signIn();
    } catch (error) {
        showError(error);
    }
}
$('sign-in').addEventListener('click', signIn);
$('gate-sign').addEventListener('click', signIn);
$('account-button').addEventListener('click', event => {
    event.stopPropagation();
    $('account-card').hidden = !$('account-card').hidden;
});
$('sign-out').addEventListener('click', async () => {
    await host.signOut();
    location.reload();
});
$('menu-button').addEventListener('click', event => {
    event.stopPropagation();
    $('menu').hidden = !$('menu').hidden;
    if ($('menu').hidden)
        $('account-card').hidden = true;
});
$('close-window').addEventListener('click', () => getCurrentWindow().close());
for (const button of document.querySelectorAll('.style-circle')) {
    button.addEventListener('click', async () => {
        applyScheme(button.dataset.scheme);
        await saveLayout({ scheme });
    });
}
$('font-down').addEventListener('click', () => {
    applyFont(fontSize - 1);
    saveLayout({ fontSize }).catch(showError);
});
$('font-up').addEventListener('click', () => {
    applyFont(fontSize + 1);
    saveLayout({ fontSize }).catch(showError);
});
$('dock-left').addEventListener('click', () => applyDock('left'));
$('dock-right').addEventListener('click', () => applyDock('right'));
$('dock-off').addEventListener('click', () => applyDock('off'));
$('above').addEventListener('change', () => applyDock(dockMode));
$('submit-ctrl').addEventListener('change', () => {
    submitCtrl = $('submit-ctrl').checked;
    saveLayout({ submitCtrl }).catch(showError);
});
$('plain-copy').addEventListener('change', () => {
    plainCopy = $('plain-copy').checked;
    saveLayout({ plainCopy }).catch(showError);
});
document.addEventListener('copy', event => {
    const selection = document.getSelection();
    if (!selection || selection.isCollapsed || !selection.rangeCount)
        return;
    const anchor = selection.anchorNode?.nodeType === 1 ? selection.anchorNode : selection.anchorNode?.parentElement;
    if (anchor?.closest('textarea, input'))
        return;
    event.preventDefault();
    event.clipboardData.setData('text/plain', selection.toString());
    if (!plainCopy)
        event.clipboardData.setData('text/html', styledCopyHtml(selection));
    showClipboard({clipboard: selection.toString(), primary: clipboard.primary});
});
$('chart').addEventListener('click', () => {
    if (!$('session').hidden && $('session').querySelector('h3')?.textContent === 'Session') {
        $('session').hidden = true;
        return;
    }
    fillSession();
});
$('term-card').addEventListener('click', () => {
    const on = decision(allow, 'terminal', working.appId || 'none') !== 'allow';
    storeAllow('terminal', working.appId || 'none', on).catch(showError);
});
$('shot-card').addEventListener('click', () => {
    const on = decision(allow, 'screenshot', shotId() || 'none') !== 'allow';
    storeAllow('screenshot', shotId() || 'none', on).catch(showError);
});
$('clip-card').addEventListener('click', () => {
    const on = decision(allow, 'clipboard') !== 'allow';
    storeAllow('clipboard', null, on).catch(showError);
});
function setDetails(open) {
    $('detail-list').hidden = !open;
    $('gear').classList.toggle('on', open);
    $('gear').title = open ? 'Close the context details' : 'Show the context sent to ChatGPT';
    paintHeader();
}
$('gear').addEventListener('click', () => setDetails($('detail-list').hidden));
let userMoved = false;
history.addEventListener('wheel', () => { userMoved = true; }, { passive: true });
history.addEventListener('touchmove', () => { userMoved = true; }, { passive: true });
history.addEventListener('pointerdown', event => {
    if (event.offsetX >= history.clientWidth - 16)
        userMoved = true;
});
history.addEventListener('scroll', () => {
    if (painting || placing || !userMoved)
        return;
    userMoved = false;
    followBottom = nearBottom();
});
document.addEventListener('keydown', event => {
    if (event.key !== 'Escape')
        return;
    if (!$('detail-list').hidden)
        setDetails(false);
    closePromptStats();
});
for (const button of document.querySelectorAll('#detail-list .copy'))
    button.append(copyIcon());
$('detail-list').addEventListener('click', event => {
    const button = event.target.closest('.copy');
    if (!button)
        return;
    event.preventDefault();
    event.stopPropagation();
    const row = button.closest('.ctx-row');
    const image = row.querySelector('img');
    if (image?.src) {
        copyImage(image.src, button);
        return;
    }
    copyText(row.querySelector('.ctx-body')?.textContent || '', button);
});
$('ctx-host').addEventListener('change', () => storeAllow('host', null, $('ctx-host').checked).catch(showError));
$('ctx-packages').addEventListener('change', () => storeAllow('packages', null, $('ctx-packages').checked).catch(showError));
$('ctx-graphics').addEventListener('change', () => storeAllow('graphics', null, $('ctx-graphics').checked).catch(showError));
$('ctx-actions').addEventListener('change', () => storeAllow('terminalInstructions', null, $('ctx-actions').checked).catch(showError));
$('ctx-data').addEventListener('change', () => storeAllow('terminal', working.appId || 'none', $('ctx-data').checked).catch(showError));
$('ctx-shot').addEventListener('change', () => storeAllow('screenshot', shotId() || 'none', $('ctx-shot').checked).catch(showError));
$('ctx-clip').addEventListener('change', () => storeAllow('clipboard', null, $('ctx-clip').checked).catch(showError));
document.addEventListener('pointerdown', () => {
    getCurrentWindow().setFocus().catch(() => {});
});
document.addEventListener('click', event => {
    if (!$('mode').contains(event.target))
        $('mode-menu').hidden = true;
    if (!$('menu').contains(event.target) && event.target !== $('menu-button'))
        $('menu').hidden = true;
    if (!event.target.closest('.prompt-stats') && !event.target.closest('.cache-chip'))
        closePromptStats();
});
onFocus(event => onFocusChange(event).catch(showError));
onPlacement(place => {
    dockMode = place.mode || 'off';
    $('above').checked = place.above !== false;
    paintHeader();
});
onSignedIn(() => location.reload());
onSignInFailed(message => showError(new Error(String(message || 'ChatGPT login failed.'))));
watchHoverCursor();
boot().catch(showError);

function watchHoverCursor() {
    if (document.documentElement.dataset.os !== 'mac')
        return;
    const query = 'button, a, label, summary, select, input, textarea, #resize, .copy, .menu-switch';
    let last = '';
    const publish = () => {
        const zones = [];
        for (const el of document.querySelectorAll(query)) {
            const style = getComputedStyle(el);
            const cursor = style.cursor;
            if (!cursor || cursor === 'auto' || cursor === 'default')
                continue;
            if (style.visibility === 'hidden' || style.display === 'none' || style.pointerEvents === 'none')
                continue;
            const rect = el.getBoundingClientRect();
            if (rect.width < 1 || rect.height < 1)
                continue;
            if (rect.bottom < 0 || rect.right < 0 || rect.top > innerHeight || rect.left > innerWidth)
                continue;
            zones.push({ x: rect.left, y: rect.top, w: rect.width, h: rect.height, cursor });
        }
        const packed = JSON.stringify(zones);
        if (packed === last)
            return;
        last = packed;
        host.hoverZones(zones).catch(() => {});
    };
    publish();
    setInterval(publish, 100);
    document.addEventListener('scroll', publish, true);
    window.addEventListener('resize', publish);
}
