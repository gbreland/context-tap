# Install scripts source this file.
# It copies the chosen app and the extension into your home folder.
if [ "${BASH_SOURCE[0]:-$0}" = "$0" ]; then
  echo "Install scripts source this file." >&2
  exit 1
fi

script_dir=$(CDPATH= cd -- "$(dirname "${BASH_SOURCE[0]}")" && pwd)
repo=$(CDPATH= cd -- "$script_dir/../.." && pwd)
shell_dir="$repo/shell"
binary=${CONTEXT_TAP_BINARY:?}
hint=${CONTEXT_TAP_BUILD_HINT:?}
if [ ! -x "$binary" ]; then
  echo "Build the app first: $hint" >&2
  return 1
fi

uuid=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["uuid"])' "$shell_dir/metadata.json")
data="${XDG_DATA_HOME:-$HOME/.local/share}"
config="${XDG_CONFIG_HOME:-$HOME/.config}"
ext="$data/gnome-shell/extensions/$uuid"
apps="$data/applications"
services="$data/dbus-1/services"
autostart="$config/autostart"
app="$HOME/.local/lib/context-tap"
launch="$app/bin/context-tap"

replace_dir() {
  if [ -L "$1" ]; then
    rm -f "$1"
  elif [ -d "$1" ]; then
    rm -rf "$1"
  fi
}

mkdir -p "$(dirname "$ext")" "$apps" "$services" "$autostart"

replace_dir "$ext"
mkdir -p "$ext"
cp "$shell_dir"/*.js "$shell_dir/metadata.json" "$ext/"
replace_dir "$app"
mkdir -p "$app/data" "$app/libexec"
cp -R "$repo/bin" "$app/"
cp "$binary" "$app/libexec/context-tap"
chmod +x "$app/libexec/context-tap"
cp -R "$repo/data/icons" "$app/data/"
chmod +x "$app/bin/context-tap"

icons="$data/icons/hicolor"
python3 - "$repo/data/icons/hicolor" "$icons" <<'PY'
import pathlib, shutil, sys
source, dest = map(pathlib.Path, sys.argv[1:])
for png in source.glob('*x*/apps/*.png'):
    target = dest / png.relative_to(source)
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(png, target)
text = (source / 'index.theme').read_text()
current = (dest / 'index.theme').read_text() if (dest / 'index.theme').exists() else ''
if 'Directories=' not in current or len(current) < len(text):
    (dest / 'index.theme').write_text(text)
    raise SystemExit
header, _, body = text.partition('\n\n')
wanted = header.split('Directories=', 1)[1].split('\n', 1)[0].split(',')
have = current.split('Directories=', 1)[1].split('\n', 1)[0].split(',')
missing = [name for name in wanted if name not in have]
if not missing:
    raise SystemExit
sections = body.split('\n\n')
extra = [part for part in sections if part.startswith('[') and part.split(']', 1)[0][1:] in missing]
updated = current.replace('Directories=' + ','.join(have), 'Directories=' + ','.join(have + missing), 1)
(dest / 'index.theme').write_text(updated.rstrip() + '\n\n' + '\n\n'.join(extra) + '\n')
PY
if command -v gtk-update-icon-cache >/dev/null; then
  gtk-update-icon-cache -f "$icons" >/dev/null || true
fi

write_entry() {
  awk -v exec="$1" '
    /^Exec=/ { print "Exec=" exec; next }
    { print }
  ' "$2" > "$3"
}
write_entry "$launch" "$repo/data/org.contexttap.ContextTap.desktop" "$apps/org.contexttap.ContextTap.desktop"
write_entry "$launch" "$repo/data/org.contexttap.ContextTap.service" "$services/org.contexttap.ContextTap.service"
write_entry "$launch --autostart" "$repo/data/autostart.desktop" "$autostart/org.contexttap.ContextTap.desktop"

python3 - "$uuid" <<'PY'
import ast, subprocess, sys
uuid = sys.argv[1]
def get(key):
    raw = subprocess.check_output(['gsettings', 'get', 'org.gnome.shell', key], text=True).strip()
    return [] if raw.startswith('@as') else ast.literal_eval(raw)
def put(key, items):
    value = '[' + ', '.join("'" + i.replace('\\', '\\\\').replace("'", "\\'") + "'" for i in items) + ']'
    subprocess.check_call(['gsettings', 'set', 'org.gnome.shell', key, value])
enabled = get('enabled-extensions')
if uuid not in enabled:
    put('enabled-extensions', enabled + [uuid])
disabled = get('disabled-extensions')
if uuid in disabled:
    put('disabled-extensions', [i for i in disabled if i != uuid])
PY

printf 'Installed %s.\n' "$uuid"
printf 'Log out, then log in. GNOME loads the extension and starts Context Tap.\n'
