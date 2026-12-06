import {
    BASH_HELPER, FISH_HELPER, commandBody, commandOutput, consoleDone, consoleStart, expectOk,
    groupExpect, groupName, hookLine, markerDone, markerStart, parseRun, parseStatus,
    promptCount, resultsHeader, resultsText, runTip, wrapGroup,
} from '../src/guided.js';

function assert(cond, message) {
    if (!cond)
        throw new Error(message);
}

const group = `# Check HTTPS response
curl -sk -o /dev/null -w '%{http_code}\\n' https://localhost
# expect: ^200$
`;

assert(groupName(group) === 'Check HTTPS response', groupName(group));
assert(groupExpect(group) === '^200$', groupExpect(group));
assert(groupName('# expect: ^200$\nls') === '', 'expect is not a name');

const bash = wrapGroup('3f9a1c2b', group, 'bash');
assert(bash.startsWith(' '), 'history skips a leading space');
assert(bash.includes("__ct_s 3f9a1c2b 'Check HTTPS response'"), bash);
assert(bash.includes('}; __ct_d 3f9a1c2b $?'), bash);
assert(bash.includes("curl -sk"), 'group lines stay');

const fish = wrapGroup('3f9a1c2b', group, 'fish');
assert(fish.includes('guided.fish'), fish);
assert(fish.includes('begin\n'), fish);
assert(fish.includes('end; __ct_d 3f9a1c2b $status'), fish);

const quoted = wrapGroup('aabbccdd', "# it's done\ntrue\n", 'bash');
assert(quoted.includes("'it'\\''s done'"), quoted);

const echoed = " type __ct_s >/dev/null 2>&1 || . ~/.local/share/context-tap/guided.sh; __ct_s 3f9a1c2b 'Check HTTPS response'; {";
assert(parseRun(echoed, '3f9a1c2b').state === 'running', 'an echoed command must not match');

const okText = `${echoed}
# Check HTTPS response
curl
# expect: ^200$
▶ CT_START 3f9a1c2b  Check HTTPS response
200
✔ CT_DONE 3f9a1c2b  exit 0  0s
`;
const ok = parseRun(okText, '3f9a1c2b');
assert(ok.state === 'done' && ok.code === 0 && ok.seconds === 0, JSON.stringify(ok));
assert(ok.output === '200', JSON.stringify(ok.output));

const badText = `▶ CT_START a41b07ee  Find the SSL virtual host
grep: missing
✘ CT_DONE a41b07ee  exit 2  0s
`;
const bad = parseRun(badText, 'a41b07ee');
assert(bad.state === 'done' && bad.code === 2, JSON.stringify(bad));
assert(bad.output === 'grep: missing', JSON.stringify(bad.output));

assert(expectOk('200', '^200$') === true, 'regex match');
assert(expectOk('503', '^200$') === false, 'regex miss');
assert(expectOk('503', '[') === null, 'invalid regex is no check');
assert(expectOk('503', '') === null, 'blank regex is no check');

const lostStart = `503
✔ CT_DONE 5e2290ab  exit 0  1s
`;
const lost = parseRun(lostStart, '5e2290ab');
assert(lost.state === 'done' && lost.output === '503' && lost.seconds === 1, JSON.stringify(lost));
const colored = '\u001b[1;36m▶ CT_START abcdef01  Check\u001b[0m\n200\n\u001b[1;32m✔ CT_DONE abcdef01  exit 0  1s\u001b[0m\n';
const coloredRun = parseRun(colored, 'abcdef01');
assert(coloredRun.state === 'done' && coloredRun.code === 0 && coloredRun.output === '200', JSON.stringify(coloredRun));
assert(parseRun(okText, '00000000').state === 'running', 'unknown id');
assert(parseRun(okText, 'not-an-id').state === 'running', 'bad id');

const long = 'x'.repeat(9000);
const report = resultsText([{
    name: 'Check',
    state: 'done',
    code: 0,
    seconds: 3,
    matched: false,
    expect: '^200$',
    output: long,
}], true);
assert(report.includes('output did not match ^200$'), report);
assert(report.includes('x'.repeat(8000)) && !report.includes('x'.repeat(8001)), 'output limit');
assert(!resultsText([{
    name: 'Check', state: 'done', code: 2, seconds: 0, matched: null, output: 'secret',
}], false).includes('secret'), 'output stays out when the terminal check is off');
assert(resultsText([{name: 'Check', state: 'lost', output: ''}], false).includes('no done line'), 'no done line');
const shown = commandBody(`# Check the home directory
# expect: ^/home/gbreland$
pwd
`);
assert(shown === 'pwd', shown);
const before = 'gbreland@fedora:~$';
const after = 'gbreland@fedora:~$ uname -m\nx86_64\ngbreland@fedora:~$';
assert(commandOutput(before, after, 'uname -m') === 'x86_64', commandOutput(before, after, 'uname -m'));
assert(parseStatus('abcdef01 0\n')?.code === 0, 'status');
const start = markerStart('3f9a1c2b', 'Check the home directory', 'bash');
const done = markerDone('3f9a1c2b', 'bash');
assert(start.includes('\\033[1;36m') && start.includes('3f9a1c2b') && !start.includes('pwd'), start);
assert(done.includes('CT_DONE') && done.includes('$?') && done.includes('\\033[2K'), done);
assert(!markerDone('3f9a1c2b', 'fish').includes('$?'), 'fish uses status');
const painted = consoleStart('0e2852b2', 'Test terminal output');
assert(painted.startsWith('\n') && painted.includes('\x1b[1;36m▶ CT_START 0e2852b2  Test terminal output'), painted);
assert(!painted.includes('printf') && !painted.includes('__ct_t'), painted);
assert(promptCount('uname -m') === 1, 'one prompt');
assert(promptCount('echo one\necho two') === 2, 'two prompts');
assert(promptCount('echo one\n\necho two') === 3, 'blank line is a prompt');
assert(promptCount('echo one &&\necho two') === 1, 'and-and is one prompt');
assert(promptCount('echo "a\nb"') === 1, 'quoted newline is one prompt');
assert(promptCount('if true; then\necho hi\nfi') === 1, 'if block is one prompt');
assert(promptCount('cat <<EOF\nhello\nEOF') === 1, 'heredoc is one prompt');
const joined = "(set -o pipefail; systemctl list-unit-files --type=service --state=enabled --no-pager | sed -n '1,60p' &&\nsystemctl --user list-unit-files --type=service --state=enabled --no-pager | sed -n '1,60p')";
assert(promptCount(joined) === 1, `joined command counts as one prompt: ${promptCount(joined)}`);
const good = consoleDone('0e2852b2', 0, 0);
const failed = consoleDone('0e2852b2', 1, 2);
assert(good.includes('\x1b[1;32m✔ CT_DONE 0e2852b2  exit 0  0s'), good);
assert(failed.includes('\x1b[1;31m✘ CT_DONE 0e2852b2  exit 1  2s'), failed);
const seen = parseRun(`${painted}\nuname -m\nx86_64\n${good}`, '0e2852b2');
assert(seen.state === 'done' && seen.code === 0 && seen.seconds === 0, JSON.stringify(seen));
assert(BASH_HELPER.includes('shells/$$.pending') && BASH_HELPER.includes('shells/$$.status'), BASH_HELPER);
assert(FISH_HELPER.includes('shells/$fish_pid.pending') && FISH_HELPER.includes('shells/$fish_pid.status'), FISH_HELPER);
assert(BASH_HELPER.includes('read -r id left'), 'helper counts prompts');
assert(BASH_HELPER.includes('${left:-1}') && BASH_HELPER.includes('$((left - 1))'), BASH_HELPER);
assert(!BASH_HELPER.includes('IFS='), 'helper keeps field splitting');
assert(hookLine('bash') === ' . ~/.local/share/context-tap/g.sh', hookLine('bash'));
assert(!hookLine('bash').includes('printf'), 'hook line stays short');
const tip = runTip({name: 'Check', state: 'done', code: 0, seconds: 0, matched: true, expect: '^x86_64$'});
assert(tip.includes('Success · 0s') && tip.includes('Success requires exit code 0 and a match for ^x86_64$'), tip);
const failTip = runTip({name: 'Check', state: 'done', code: 0, seconds: 1, matched: false, expect: '^x86_64$'});
assert(failTip.includes('Failure · 1s') && failTip.includes('Output did not match ^x86_64$'), failTip);
const exitTip = runTip({name: 'Check', state: 'done', code: 100, seconds: 3, matched: null, expect: ''});
assert(exitTip.includes('Failure · 3s') && exitTip.includes('Exit 100') && exitTip.includes('Success requires exit code 0'), exitTip);
assert(resultsHeader([{state: 'done', code: 0, seconds: 6}]) === 'Results · Exit 0 · 6s', 'header');
assert(resultsHeader([{state: 'done', code: 2, seconds: null}]) === 'Results · Exit 2', 'header without seconds');

print('guided tests passed');
