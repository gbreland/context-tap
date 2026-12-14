import test from 'node:test';
import assert from 'node:assert/strict';

import { ageLabel, elapsedLabel } from '../src/logic/age.js';
import { allocateTokens, contextComposition, imageTokens, pngSize, splitSent } from '../src/logic/context-mix.js';
import { isPowerShellHost } from '../src/logic/shell-app.js';
import { allowFrom, clipboardText, decide, decision, freshLines, splitFresh } from '../src/logic/context.js';
import { commandUnits, withEnter } from '../src/logic/insert.js';
import { GUIDED_TEXT, TERMINAL_ACTION_TEXT, isTerminalAction, linkSpans, markdownBlocks, shellFromLang } from '../src/logic/markdown.js';
import { clientForWindow, parentPid, parseActivePane, parseClients } from '../src/logic/tmux-parse.js';
import { closesGuidedSet, commandBody, groupExpect, groupName, hiddenScript, hookLine, markedScript, normalizeShell, parseRun, reportsResult, ZSH_HELPER } from '../src/logic/guided.js';

test('parent pid and tmux client match', () => {
    assert.equal(parentPid('123 (bash) S 45 123 123'), 45);
    assert.equal(parentPid('123 (tmux: client) S 9 1 1'), 9);
    const stats = new Map([
        [50, '50 (tmux) S 40 0 0'],
        [40, '40 (bash) S 10 0 0'],
        [10, '10 (ptyxis) S 1 0 0'],
    ]);
    const match = clientForWindow(
        parseClients('50\tmain\t1\tfocused'),
        10,
        pid => stats.get(pid) || '',
    );
    assert.equal(match.session, 'main');
});

test('active pane parser', () => {
    const pane = parseActivePane('%1\t0\t/tmp\tbash\t/dev/pts/1\t9\tone\n%2\t1\t/home\tzsh\t/dev/pts/2\t10\ttwo');
    assert.equal(pane.id, '%2');
    assert.equal(pane.command, 'zsh');
});

test('guided send waits for the last command', () => {
    assert.equal(closesGuidedSet('echo one', 'echo two', 'echo one\necho two'), false);
    assert.equal(closesGuidedSet('echo two', 'echo two', 'echo one\necho two'), true);
    assert.equal(closesGuidedSet('echo one\necho two', 'echo two', 'echo one\necho two'), true);
    assert.equal(closesGuidedSet('echo two', '', ''), false);
    const failed = {state: 'done', code: 1, matched: null, body: 'echo one'};
    assert.equal(reportsResult(failed, 'echo two', 'echo one\necho two'), true);
    assert.equal(reportsResult({state: 'done', code: 0, matched: null, body: 'echo one'}, 'echo two', 'echo one\necho two'), false);
    assert.equal(reportsResult({state: 'done', code: 0, matched: false, body: 'echo one'}, 'echo two', 'echo one\necho two'), true);
    assert.equal(reportsResult({state: 'done', code: 0, matched: null, body: 'echo two'}, 'echo two', 'echo one\necho two'), true);
});

test('zsh hook watches the prompt', () => {
    assert.equal(hookLine('zsh'), ' source ~/.local/share/context-tap/g.zsh');
    assert.match(ZSH_HELPER, /precmd_functions/);
    assert.match(ZSH_HELPER, /\$\{left:-1\}/);
    assert.doesNotMatch(ZSH_HELPER, /PROMPT_COMMAND/);
});

test('command groups keep a heredoc together', () => {
    const units = commandUnits('cat <<EOF\nhello\n\nEOF\n\necho next');
    assert.equal(units.length, 2);
    assert.match(units[0], /hello/);
});

test('assistant text links', () => {
    const spans = linkSpans('See [the page](https://example.com/a?b=1). Also https://example.com/x.');
    assert.deepEqual(spans, [
        {type: 'text', text: 'See '},
        {type: 'link', label: 'the page', href: 'https://example.com/a?b=1'},
        {type: 'text', text: '. Also '},
        {type: 'link', label: 'https://example.com/x', href: 'https://example.com/x'},
        {type: 'text', text: '.'},
    ]);
    const coded = linkSpans('Run `https://example.com` now');
    assert.equal(coded.length, 1);
    assert.equal(coded[0].type, 'text');
    const blocked = linkSpans('[click](javascript:alert(1))');
    assert.equal(blocked[0].type, 'text');
});

test('terminal action blocks and guided markers', () => {
    const blocks = markdownBlocks('```bash terminal-action\n# Look\nls\n```');
    assert.equal(isTerminalAction(blocks[0].lang), true);
    assert.equal(groupName(commandUnits(blocks[0].text)[0]), 'Look');
    assert.equal(groupExpect('# expect: ok\ntrue'), 'ok');
    assert.equal(commandBody('# Look\n# expect: ok\nls'), 'ls');
    const parsed = parseRun('▶ CT_START abcd1234  Look\nfiles\n✔ CT_DONE abcd1234  exit 0  1s', 'abcd1234');
    assert.equal(parsed.code, 0);
    assert.equal(parsed.output, 'files');
    const script = markedScript('abcd1234', 'Upgrade', 'bash', "sudo dnf upgrade --refresh --assumeno 2>&1 | tail -100");
    assert.equal(script.includes('\n'), false);
    assert.match(script, /^printf '\\033\[1A/);
    assert.match(script, /stty echo/);
    const hidden = hiddenScript('abcd1234', 'Upgrade', 'bash', 'echo hi');
    assert.match(hidden, /^stty -echo\n/);
    assert.match(script, /eval 'sudo dnf upgrade --refresh --assumeno 2>&1 \| tail -100'/);
    assert.match(script, /CT_DONE %s/);
    assert.match(script, /"\$m" abcd1234/);
    const quoted = markedScript('abcd1234', 'Say', 'bash', "echo 'hi'");
    assert.match(quoted, /eval 'echo '\\''hi'\\'''/);
    const command = 'Add-Content -Path "$env:USERPROFILE\\.ssh\\config" -Value "`r`nHost 13.185.103.45`r`n"';
    const ps = markedScript('abcd1234', 'Configure the new server', 'powershell', command);
    assert.equal(ps.includes(command), true);
    assert.equal(ps.includes('__ct_t=$SECONDS'), false);
    assert.equal(ps.includes('eval '), false);
    assert.match(ps, /CT_START abcd1234/);
    assert.match(ps, /CT_DONE abcd1234/);
    assert.equal(normalizeShell('powershell.exe'), 'powershell');
    assert.equal(normalizeShell('ssh'), 'bash');
    assert.equal(shellFromLang('powershell terminal-action'), 'powershell');
    assert.equal(shellFromLang('bash terminal-action'), 'bash');
    assert.equal(shellFromLang('zsh terminal-action'), 'zsh');
    assert.equal(isTerminalAction('powershell terminal-action'), true);
    assert.equal(isTerminalAction('fish terminal-action'), true);
    assert.equal(isTerminalAction('bash terminal-action script'), false);
    assert.equal(TERMINAL_ACTION_TEXT.includes('One fence is one Run button'), true);
    assert.equal(TERMINAL_ACTION_TEXT.includes('A blank line stays inside that fence'), true);
    assert.equal(GUIDED_TEXT.includes('Open a new fence for each group'), true);
    assert.equal(TERMINAL_ACTION_TEXT.includes('every group is its own fence'), true);
    assert.equal(GUIDED_TEXT.includes('every group is its own fence'), true);
});

test('a fence stays one block', () => {
    const raw = [
        '```bash terminal-action',
        'echo one',
        '',
        'echo two',
        '```',
        '```bash terminal-action',
        'echo three',
        '```',
    ].join('\n');
    const code = markdownBlocks(raw).filter(block => block.type === 'code');
    assert.equal(code.length, 2);
    assert.equal(code[0].text.includes('echo one'), true);
    assert.equal(code[0].text.includes('\n\necho two'), true);
    assert.equal(code[1].text, 'echo three');
    assert.equal(commandBody(code[0].text).includes('echo one'), true);
    assert.equal(commandBody(code[0].text).includes('echo two'), true);
});

test('context allow and fresh terminal text', () => {
    const allow = allowFrom(null);
    assert.equal(decision(allow, 'host'), 'allow');
    decide(allow, 'screenshot', 'app', 'deny');
    assert.equal(decision(allow, 'screenshot', 'app'), 'deny');
    assert.equal(decision(allow, 'clipboard'), 'deny');
    decide(allow, 'clipboard', null, 'allow');
    assert.equal(decision(allow, 'clipboard'), 'allow');
    assert.equal(clipboardText('linux', 'copy', 'select'), 'Clipboard:\ncopy\n\nPrimary selection:\nselect');
    assert.equal(clipboardText('linux', '', 'select'), 'Primary selection:\nselect');
    assert.equal(clipboardText('mac', 'copy', 'select'), 'Clipboard:\ncopy');
    assert.deepEqual(splitFresh('abc', 'abcdef'), { sent: 'abc', fresh: 'def', changed: true });
});

test('terminal send mark keeps only new lines', () => {
    const first = Array.from({ length: 100 }, (_, i) => `line ${i}`);
    const second = [...first.slice(2), 'line 100', 'line 101'];
    const step = freshLines(first, second.join('\n'));
    assert.equal(step.fresh, 'line 100\nline 101');
    assert.deepEqual(step.lines, second);

    const prompt = ['out a', 'out b', '[root@web ~]#'];
    const typed = ['out a', 'out b', '[root@web ~]# ls', 'file1', '[root@web ~]#'];
    assert.equal(freshLines(prompt, typed.join('\n')).fresh, '[root@web ~]# ls\nfile1\n[root@web ~]#');

    assert.equal(freshLines(second, `${second.join('\n')}\n  \n`).fresh, '');
    assert.equal(freshLines(['alpha', 'beta', 'gamma'], 'one\ntwo').fresh, 'one\ntwo');
    assert.equal(freshLines([], 'one\ntwo').fresh, 'one\ntwo');
    assert.equal(freshLines('', 'one\r\ntwo  ').fresh, 'one\ntwo');
});

test('powershell is a terminal host', () => {
    assert.equal(isPowerShellHost('Windows PowerShell', ''), true);
    assert.equal(isPowerShellHost('PowerShell', 'C:\\Users\\me'), true);
    assert.equal(isPowerShellHost('pwsh.exe', ''), true);
    assert.equal(isPowerShellHost('Windows Terminal', 'C:\\Users\\me'), true);
    assert.equal(isPowerShellHost('Notepad', 'notes'), false);
    assert.equal(isPowerShellHost('Google Chrome', 'PowerShell docs'), false);
});

test('context composition uses the latest prompt', () => {
    const header = Buffer.alloc(24);
    header[0] = 0x89;
    header.write('PNG', 1);
    header.writeUInt32BE(13, 8);
    header.write('IHDR', 12);
    header.writeUInt32BE(1920, 16);
    header.writeUInt32BE(1080, 20);
    assert.deepEqual(pngSize(header.toString('base64')), {width: 1920, height: 1080});
    assert.equal(imageTokens(1920, 1080), 1105);
    const sent = 'list files\n\nFocused terminal: sh\n\n```\nls\n```\n\napplication: terminal';
    const parts = splitSent(sent, 'list files');
    assert.equal(parts.request, 'list files'.length);
    assert.ok(parts.terminal > parts.other);
    const messages = [
        {role: 'user', text: 'list files', sentText: sent, inputTokens: 20},
        {role: 'assistant', text: 'done'},
        {role: 'user', text: 'next', inputTokens: 1000, context: {instructions: 400, request: 4, terminal: 8000, other: 40, shotTokens: 0}},
    ];
    const mix = contextComposition(messages, 10);
    assert.equal(mix.total, 1000);
    assert.equal(mix.rows.reduce((sum, row) => sum + row.tokens, 0), 1000);
    const terminal = mix.rows.find(row => row.key === 'terminal');
    const history = mix.rows.find(row => row.key === 'history');
    const shot = mix.rows.find(row => row.key === 'screenshot');
    assert.ok(terminal.tokens > history.tokens);
    assert.equal(shot.tokens, 0);
    const shares = allocateTokens({instructions: 1, history: 1}, 3);
    assert.equal(shares.reduce((sum, row) => sum + row.tokens, 0), 3);
});

test('age label and enter', () => {
    assert.equal(ageLabel(1), 'Seconds ago');
    assert.equal(elapsedLabel(1000), '1 second');
    assert.equal(withEnter('ls'), 'ls\n');
});
