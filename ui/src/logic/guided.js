export const HELPER_DIR = '~/.local/share/context-tap';

export const BASH_HELPER = `__ct_prompt() {
  local code=$?
  local dir="$HOME/.local/share/context-tap"
  local pending="$dir/shells/$$.pending"
  [ -f "$pending" ] || return 0
  local id left
  read -r id left < "$pending" || return 0
  if [ "\$code" -ne 0 ]; then
    rm -f "\$pending"
    printf '%s %s\\n' "\$id" "\$code" > "\$dir/shells/\$\$.status"
    return 0
  fi
  left=\${left:-1}
  left=\$((left - 1))
  if [ "\$left" -gt 0 ]; then
    printf '%s %s\\n' "\$id" "\$left" > "\$pending"
    return 0
  fi
  rm -f "\$pending"
  printf '%s %s\\n' "\$id" "\$code" > "\$dir/shells/\$\$.status"
}

if [ -z "\${__ct_hook:-}" ]; then
  __ct_hook=1
  if [ -n "\${PROMPT_COMMAND:-}" ]; then
    PROMPT_COMMAND="__ct_prompt; \$PROMPT_COMMAND"
  else
    PROMPT_COMMAND=__ct_prompt
  fi
fi
mkdir -p "\$HOME/.local/share/context-tap/shells"
echo \$\$ > "\$HOME/.local/share/context-tap/shells/\$\$"
if [ "\${COLUMNS:-80}" -lt 70 ]; then
  printf '\\033[2A\\033[J'
else
  printf '\\033[1A\\033[2K'
fi
`;

export const FISH_HELPER = `if functions -q __ct_prompt
    functions -e __ct_prompt
end
function __ct_prompt --on-event fish_prompt
    set code $status
    set pending $HOME/.local/share/context-tap/shells/$fish_pid.pending
    if not test -f $pending
        return
    end
    set line (string trim < $pending)
    set id (string split ' ' -- $line)[1]
    set left (string split ' ' -- $line)[2]
    if test $code -ne 0
        rm -f $pending
        printf '%s %s\\n' $id $code > $HOME/.local/share/context-tap/shells/$fish_pid.status
        return
    end
    if test -z "$left"
        set left 1
    end
    set left (math $left - 1)
    if test $left -gt 0
        printf '%s %s\\n' $id $left > $pending
        return
    end
    rm -f $pending
    printf '%s %s\\n' $id $code > $HOME/.local/share/context-tap/shells/$fish_pid.status
end

mkdir -p $HOME/.local/share/context-tap/shells
printf '%s\\n' $fish_pid > $HOME/.local/share/context-tap/shells/$fish_pid
if test "$COLUMNS" -lt 70
    printf '\\033[2A\\033[J'
else
    printf '\\033[1A\\033[2K'
end
`;

export const ZSH_HELPER = `__ct_prompt() {
  local code=$?
  local dir="$HOME/.local/share/context-tap"
  local pending="$dir/shells/$$.pending"
  [[ -f "$pending" ]] || return 0
  local id left
  read -r id left < "$pending" || return 0
  if [[ "$code" -ne 0 ]]; then
    rm -f "$pending"
    printf '%s %s\\n' "$id" "$code" > "$dir/shells/$$.status"
    return 0
  fi
  left=\${left:-1}
  left=\$((left - 1))
  if [[ "$left" -gt 0 ]]; then
    printf '%s %s\\n' "$id" "$left" > "$pending"
    return 0
  fi
  rm -f "$pending"
  printf '%s %s\\n' "$id" "$code" > "$dir/shells/$$.status"
}

if [[ -z \${__ct_zsh:-} ]]; then
  __ct_zsh=1
  precmd_functions+=(__ct_prompt)
fi
mkdir -p "$HOME/.local/share/context-tap/shells"
echo $$ > "$HOME/.local/share/context-tap/shells/$$"
if [[ \${COLUMNS:-80} -lt 70 ]]; then
  printf '\\033[2A\\033[J'
else
  printf '\\033[1A\\033[2K'
fi
`;

const OUTPUT_LIMIT = 8000;

export function makeRunId() {
    let id = '';
    for (let i = 0; i < 8; i += 1)
        id += '0123456789abcdef'[Math.floor(Math.random() * 16)];
    return id;
}

export function groupName(text) {
    for (const line of String(text ?? '').split('\n')) {
        const match = line.trim().match(/^#\s+(.*)$/);
        if (!match)
            continue;
        if (/^expect\s*:/i.test(match[1].trim()))
            continue;
        const name = match[1].trim();
        if (name)
            return name;
    }
    return '';
}

export function groupExpect(text) {
    for (const line of String(text ?? '').split('\n')) {
        const match = line.trim().match(/^#\s*expect\s*:\s*(.*)$/i);
        if (match && match[1].trim())
            return match[1].trim();
    }
    return '';
}

export function commandBody(text) {
    const name = groupName(text);
    const kept = [];
    let skippedName = !name;
    for (const line of String(text ?? '').replaceAll('\r\n', '\n').replaceAll('\r', '\n').split('\n')) {
        const trimmed = line.trim();
        if (/^#\s*expect\s*:/i.test(trimmed))
            continue;
        if (!skippedName && trimmed.replace(/^#\s+/, '') === name) {
            skippedName = true;
            continue;
        }
        kept.push(line);
    }
    const body = kept.join('\n').trim();
    return body || String(text ?? '').trim();
}

export function hookLine(shell = 'bash') {
    if (shell === 'fish')
        return ` source ${HELPER_DIR}/g.fish`;
    if (shell === 'zsh')
        return ` source ${HELPER_DIR}/g.zsh`;
    return ` . ${HELPER_DIR}/g.sh`;
}

export function closesGuidedSet(body, lastBody, wholeBody) {
    const run = String(body ?? '').trim();
    if (!run)
        return false;
    if (lastBody && run === String(lastBody).trim())
        return true;
    return Boolean(wholeBody) && run === String(wholeBody).trim();
}

export function reportsResult(run, lastBody, wholeBody) {
    if (!run || run.state !== 'done')
        return false;
    if (run.code !== 0 && run.code != null)
        return true;
    if (run.matched === false)
        return true;
    return closesGuidedSet(run.body, lastBody, wholeBody);
}

function scanLine(line, state) {
    let quote = state.quote;
    let paren = state.paren;
    let varDepth = state.varDepth;
    let escape = false;
    let word = '';
    let tail = '';
    let heredoc = '';
    const stack = state.stack;

    function endWord() {
        if (!word)
            return;
        const token = word;
        word = '';
        if (quote)
            return;
        if (token === 'if' || token === 'case' || token === 'while' || token === 'for' || token === 'until')
            stack.push(token);
        else if (token === 'fi' && stack[stack.length - 1] === 'if')
            stack.pop();
        else if (token === 'esac' && stack[stack.length - 1] === 'case')
            stack.pop();
        else if (token === 'done' && ['while', 'for', 'until'].includes(stack[stack.length - 1]))
            stack.pop();
    }

    for (let i = 0; i < line.length; i += 1) {
        const ch = line[i];
        if (escape) {
            escape = false;
            word += ch;
            tail += ch;
            continue;
        }
        if (quote) {
            if (ch === '\\' && quote === '"') {
                escape = true;
                continue;
            }
            if (ch === quote)
                quote = '';
            continue;
        }
        if (ch === '\\') {
            escape = true;
            continue;
        }
        if (ch === "'" || ch === '"') {
            endWord();
            quote = ch;
            continue;
        }
        if (ch === '#') {
            endWord();
            break;
        }
        if (ch === '(') {
            endWord();
            paren += 1;
            tail += ch;
            continue;
        }
        if (ch === ')') {
            endWord();
            if (paren)
                paren -= 1;
            tail += ch;
            continue;
        }
        if (ch === '{') {
            endWord();
            if (line[i - 1] === '$')
                varDepth += 1;
            else
                stack.push('{');
            tail += ch;
            continue;
        }
        if (ch === '}') {
            endWord();
            if (varDepth)
                varDepth -= 1;
            else if (stack[stack.length - 1] === '{')
                stack.pop();
            tail += ch;
            continue;
        }
        if (ch === '<' && line[i + 1] === '<') {
            endWord();
            const match = line.slice(i + 2).match(/^-?\s*['"]?([A-Za-z_][A-Za-z0-9_]*)['"]?/);
            if (match) {
                heredoc = match[1];
                i += 1 + match[0].length;
            }
            tail += ' ';
            continue;
        }
        if (/[A-Za-z0-9_]/.test(ch)) {
            word += ch;
            tail += ch;
            continue;
        }
        endWord();
        tail += ch;
    }
    endWord();
    return {quote, paren, varDepth, heredoc, tail};
}

export function promptCount(body) {
    const text = String(body ?? '').replace(/\r\n/g, '\n').replace(/\r/g, '\n').replace(/\n$/, '');
    if (!text.trim())
        return 1;
    let prompts = 0;
    let quote = '';
    let paren = 0;
    let varDepth = 0;
    let heredoc = '';
    const stack = [];
    for (const line of text.split('\n')) {
        if (heredoc) {
            if (line.trim() === heredoc) {
                heredoc = '';
                if (!quote && paren === 0 && varDepth === 0 && stack.length === 0) {
                    prompts += 1;
                    continue;
                }
            }
            continue;
        }
        const slash = /\\$/.test(line) && !/\\\\$/.test(line);
        const source = slash ? line.slice(0, -1) : line;
        const state = scanLine(source, {quote, paren, varDepth, stack});
        quote = state.quote;
        paren = state.paren;
        varDepth = state.varDepth;
        if (state.heredoc)
            heredoc = state.heredoc;
        const open = Boolean(
            quote || heredoc || paren || varDepth || stack.length || slash
            || /(?:&&|\|\||\|)\s*$/.test(state.tail));
        if (!open)
            prompts += 1;
    }
    return Math.max(1, prompts);
}

function consoleLabel(name) {
    const label = String(name || 'Command').replace(/[\u0000-\u001f\u007f]/g, ' ').trim();
    return label.slice(0, 80) || 'Command';
}

export function consoleStart(id, name) {
    return `\n\x1b[1;36m▶ CT_START ${id}  ${consoleLabel(name)}\x1b[0m\n`;
}

export function consoleDone(id, code, seconds) {
    const exit = Number.isFinite(Number(code)) ? Number(code) : 0;
    const ok = exit === 0;
    const secs = Math.max(0, Math.round(Number(seconds) || 0));
    const color = ok ? '32' : '31';
    const mark = ok ? '✔' : '✘';
    return `\r\x1b[2K\x1b[1;${color}m${mark} CT_DONE ${id}  exit ${exit}  ${secs}s\x1b[0m\n`;
}

export function parseStatus(text) {
    const match = String(text ?? '').trim().match(/^([0-9a-f]{8})\s+(\d+)$/);
    if (!match)
        return null;
    return {id: match[1], code: Number(match[2])};
}

export function commandOutput(before, after, command) {
    const prev = plainText(before).replace(/\s+$/, '');
    const next = plainText(after).replace(/\s+$/, '');
    let added = next.startsWith(prev) ? next.slice(prev.length) : next;
    added = added.replace(/^\n+/, '');
    const commands = String(command ?? '').split('\n').map(line => line.trim()).filter(Boolean);
    const kept = [];
    let started = false;
    for (const line of added.split('\n')) {
        const trimmed = line.trim();
        const echo = commands.some(cmd =>
            trimmed === cmd || trimmed.endsWith(` ${cmd}`) || trimmed.endsWith(`$ ${cmd}`));
        if (!started && (echo || trimmed === ''))
            continue;
        started = true;
        kept.push(line);
    }
    while (kept.length && kept[kept.length - 1].trim() === '')
        kept.pop();
    if (kept.length) {
        const last = kept[kept.length - 1].trim();
        if (/^[^#\n]*[@:][^#\n]*[#$%>]\s*$/.test(last) || /^[#$%>]\s*$/.test(last))
            kept.pop();
    }
    return kept.join('\n').trim();
}

function successRule(run) {
    if (run?.expect)
        return `Success requires exit code 0 and a match for ${run.expect}`;
    return 'Success requires exit code 0';
}

export function runTip(run) {
    const lines = [];
    if (run?.name)
        lines.push(run.name);
    const rule = successRule(run);
    if (run?.state === 'running')
        lines.push('Running', rule);
    else if (run?.state === 'done') {
        const ok = run.code === 0 && run.matched !== false;
        lines.push(run.seconds != null ? `${ok ? 'Success' : 'Failure'} · ${run.seconds}s` : (ok ? 'Success' : 'Failure'));
        if (run.code !== 0 && run.code != null)
            lines.push(`Exit ${run.code}`);
        if (run.matched === false)
            lines.push(`Output did not match ${run.expect}`);
        lines.push(rule);
    } else
        lines.push(rule);
    return lines.filter(Boolean).join('\n');
}

function shellQuote(value) {
    return `'${String(value).replaceAll("'", "'\\''")}'`;
}

export function markerStart(id, name, shell = 'bash') {
    const label = shellQuote(name || 'Command');
    const paint = `printf '\\r\\033[2K\\033[1;36m▶ CT_START %s  %s\\033[0m\\n' ${id} ${label}`;
    if (shell === 'fish')
        return ` set -g __ct_t (date +%s); ${paint}`;
    return ` __ct_t=$SECONDS; ${paint}`;
}

export function markerDone(id, shell = 'bash') {
    if (shell === 'fish') {
        return ` set __ct_code $status; if test $__ct_code -eq 0; set c 32; set m '✔'; else; set c 31; set m '✘'; end; set __ct_secs (math (date +%s) - $__ct_t); printf '\\r\\033[2K\\033[1;%sm%s CT_DONE %s  exit %s  %ss\\033[0m\\n' $c $m ${id} $__ct_code $__ct_secs`;
    }
    return ` __ct_code=$?; if [ "$__ct_code" -eq 0 ]; then c=32 m='✔'; else c=31 m='✘'; fi; printf '\\r\\033[2K\\033[1;%sm%s CT_DONE %s  exit %s  %ss\\033[0m\\n' "$c" "$m" ${id} "$__ct_code" "$((SECONDS-__ct_t))"`;
}

export function normalizeShell(name) {
    const base = String(name ?? '').trim().toLowerCase().replace(/^.*[\\/]/, '').replace(/^-/, '').replace(/\.exe$/, '');
    if (base === 'fish' || base === 'zsh' || base === 'bash')
        return base;
    if (base === 'powershell' || base === 'pwsh')
        return 'powershell';
    return 'bash';
}

function psQuote(value) {
    return `'${String(value ?? '').replaceAll("'", "''")}'`;
}

function withRowClear(tail) {
    const marker = '000000';
    const prefix = `$__ct_l=${marker}; $__ct_w=[Math]::Max(1,$Host.UI.RawUI.WindowSize.Width); $__ct_r=[Math]::Ceiling(($__ct_l+$__ct_w)/$__ct_w); foreach($__ct_i in 1..$__ct_r){Write-Host ([char]27+'[1A'+[char]13+[char]27+'[2K') -NoNewline}; `;
    const total = prefix.length + tail.length;
    return prefix.replace(marker, String(total).padStart(marker.length, '0')) + tail;
}

function markedPowerShell(id, name, body) {
    const label = psQuote(name || 'Command');
    const shown = body ? `Write-Host ${psQuote(body)}; ` : '';
    const start = `$__ct_t=Get-Date; $__ct_prev=$LASTEXITCODE; Write-Host ([char]27+'[1;36m▶ CT_START ${id}  '+${label}+[char]27+'[0m')`;
    const done = `if ($LASTEXITCODE -ne $__ct_prev) { $__ct_code = $LASTEXITCODE } elseif ($?) { $__ct_code = 0 } else { $__ct_code = 1 }; $__ct_secs=[int]((Get-Date)-$__ct_t).TotalSeconds; $__ct_m=if ($__ct_code -eq 0) {'✔'} else {'✘'}; $__ct_c=if ($__ct_code -eq 0) {'32'} else {'31'}; Write-Host ([char]27+'[1;'+$__ct_c+'m'+$__ct_m+' CT_DONE ${id}  exit '+$__ct_code+'  '+$__ct_secs+'s'+[char]27+'[0m')`;
    return withRowClear(`${start}; ${shown}${body}; ${done}`);
}

export function markedScript(id, name, shell, body) {
    const text = String(body ?? '').replace(/\r\n/g, '\n').replace(/\r/g, '\n').replace(/\n$/, '');
    if (shell === 'powershell')
        return markedPowerShell(id, name, text);
    const quoted = shellQuote(text);
    const shown = text ? `printf '%s\\n' ${quoted}; ` : '';
    const arm = shell === 'fish' ? 'stty echo' : `stty echo; trap 'stty echo' EXIT`;
    const hide = `printf '\\033[1A\\r\\033[2K\\033[1B\\r\\033[2K'`;
    return `${hide}; ${arm}; ${markerStart(id, name, shell)}; ${shown}eval ${quoted}; ${markerDone(id, shell)}`;
}

export function hiddenScript(id, name, shell, body) {
    const script = markedScript(id, name, shell, body);
    if (shell === 'powershell')
        return script;
    return `stty -echo\n${script}`;
}

export function wrapGroup(id, text, shell = 'bash') {
    const name = shellQuote(groupName(text) || 'Command');
    const body = String(text ?? '').replaceAll('\r\n', '\n').replaceAll('\r', '\n').replace(/\n$/, '');
    if (shell === 'fish') {
        return ` type -q __ct_s; or source ${HELPER_DIR}/guided.fish; __ct_s ${id} ${name}; begin\n${body}\nend; __ct_d ${id} $status\n`;
    }
    return ` type __ct_s >/dev/null 2>&1 || . ${HELPER_DIR}/guided.sh; __ct_s ${id} ${name}; {\n${body}\n}; __ct_d ${id} $?\n`;
}

function plainText(text) {
    return String(text ?? '')
        .replace(/\u001b\[[0-9;]*[A-Za-z]/g, '')
        .replace(/\r/g, '');
}

export function parseRun(text, id) {
    const none = {state: 'running', code: null, seconds: null, output: ''};
    if (!/^[0-9a-f]{8}$/.test(id))
        return none;
    const src = plainText(text);
    const done = new RegExp(`^[✔✘] CT_DONE ${id}\\s+exit\\s+(\\d+)\\s+(\\d+)s\\s*$`, 'm').exec(src);
    if (!done)
        return none;
    const start = new RegExp(`^▶ CT_START ${id}\\b.*$`, 'm').exec(src);
    let output = '';
    if (start && start.index < done.index) {
        const after = start.index + start[0].length;
        output = src.slice(after, done.index).replace(/^\n/, '').replace(/\n$/, '');
    } else {
        output = src.slice(0, done.index).replace(/\n$/, '');
    }
    return {
        state: 'done',
        code: Number(done[1]),
        seconds: Number(done[2]),
        output,
    };
}

export function expectOk(output, regex) {
    const source = String(regex ?? '').trim();
    if (!source)
        return null;
    try {
        return new RegExp(source, 'm').test(String(output ?? ''));
    } catch {
        return null;
    }
}

export function resultsHeader(runs) {
    const list = runs ?? [];
    if (list.length === 1) {
        const run = list[0];
        if (run.state !== 'done')
            return 'Results · no done line';
        let text = `Results · Exit ${run.code}`;
        if (run.seconds != null)
            text += ` · ${run.seconds}s`;
        return text;
    }
    return `Results · ${list.length} groups`;
}

export function resultsText(runs, includeOutput) {
    const chunks = [];
    for (const run of runs ?? []) {
        const lines = [`# ${run.name || 'Command'}`];
        if (run.state === 'done') {
            lines.push(`exit ${run.code}${run.seconds != null ? ` · ${run.seconds}s` : ''}`);
            if (run.matched === false)
                lines.push(`output did not match ${run.expect}`);
            else if (run.matched === true)
                lines.push('output matched');
            if (includeOutput && run.output)
                lines.push(String(run.output).slice(-OUTPUT_LIMIT));
        } else {
            lines.push('no done line');
            if (includeOutput && run.output)
                lines.push(String(run.output).slice(-OUTPUT_LIMIT));
        }
        chunks.push(lines.join('\n'));
    }
    return chunks.join('\n\n');
}
