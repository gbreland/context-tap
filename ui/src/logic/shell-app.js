// Windows consoles that can use psmux. The name is the process description.
export function isPowerShellHost(name, title) {
    const app = String(name || '').toLowerCase();
    const tab = String(title || '').toLowerCase();
    if (shellName(app))
        return true;
    return !app && shellName(tab);
}

function shellName(text) {
    return text.includes('powershell')
        || text.includes('pwsh')
        || text.includes('windows terminal')
        || text.includes('windowsterminal');
}
