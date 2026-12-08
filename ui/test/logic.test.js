import test from 'node:test';
import assert from 'node:assert/strict';

import { ageLabel, elapsedLabel } from '../src/logic/age.js';
import { isPowerShellHost } from '../src/logic/shell-app.js';
import { allowFrom, decide, decision, splitFresh } from '../src/logic/context.js';
import { commandUnits, withEnter } from '../src/logic/insert.js';
import { isTerminalAction, linkSpans, markdownBlocks } from '../src/logic/markdown.js';
import { clientForWindow, parentPid, parseActivePane, parseClients } from '../src/logic/tmux-parse.js';
import { closesGuidedSet, commandBody, groupExpect, groupName, hookLine, parseRun, ZSH_HELPER } from '../src/logic/guided.js';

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
});

test('context allow and fresh terminal text', () => {
    const allow = allowFrom(null);
    assert.equal(decision(allow, 'host'), 'allow');
    decide(allow, 'screenshot', 'app', 'deny');
    assert.equal(decision(allow, 'screenshot', 'app'), 'deny');
    assert.deepEqual(splitFresh('abc', 'abcdef'), { sent: 'abc', fresh: 'def', changed: true });
});

test('powershell is a terminal host', () => {
    assert.equal(isPowerShellHost('Windows PowerShell', ''), true);
    assert.equal(isPowerShellHost('PowerShell', 'C:\\Users\\me'), true);
    assert.equal(isPowerShellHost('pwsh.exe', ''), true);
    assert.equal(isPowerShellHost('Windows Terminal', 'C:\\Users\\me'), true);
    assert.equal(isPowerShellHost('Notepad', 'notes'), false);
    assert.equal(isPowerShellHost('Google Chrome', 'PowerShell docs'), false);
});

test('age label and enter', () => {
    assert.equal(ageLabel(1), 'Seconds ago');
    assert.equal(elapsedLabel(1000), '1 second');
    assert.equal(withEnter('ls'), 'ls\n');
});
