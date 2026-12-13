# Set the build number and the hamburger text.
# Source this file from a build script. Do not run it alone.
if [ "${BASH_SOURCE[0]:-$0}" = "$0" ]; then
  echo "Source this file from a build script. Do not run it alone." >&2
  exit 1
fi

stamp_dir=$(CDPATH= cd -- "$(dirname "${BASH_SOURCE[0]}")" && pwd)
repo_root=$(CDPATH= cd -- "$stamp_dir/../.." && pwd)
cargo_toml="$repo_root/src-tauri/Cargo.toml"
version=$(sed -n 's/^version = "\([^"]*\)".*/\1/p' "$cargo_toml" | head -n 1)
if [ -z "$version" ]; then
  echo "Cargo.toml has no version." >&2
  return 1
fi

build_file="$repo_root/src-tauri/.build-number"
build=0
if [ -f "$build_file" ]; then
  raw=$(tr -d '[:space:]' < "$build_file")
  case "$raw" in
    ''|*[!0-9]*) ;;
    *) build=$raw ;;
  esac
fi
build=$((build + 1))
printf '%s\n' "$build" > "$build_file"
export CONTEXT_TAP_BUILD=$build
ContextTapMenu="$version ($build)"
export ContextTapMenu
