# Build scripts source this file.
# It adds one to the build number and sets the hamburger label to version (build).
if [ "${BASH_SOURCE[0]:-$0}" = "$0" ]; then
  echo "Build scripts source this file." >&2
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

is_package() {
  case "$1" in
    *.dmg|*.pkg|*.deb|*.rpm|*.exe|*.msi|*.AppImage|*.apk|*.tar.gz|*.tar.zst) return 0 ;;
    *) return 1 ;;
  esac
}

write_hash() {
  file=$1
  if [ ! -f "$file" ]; then
    return
  fi
  if command -v sha256sum >/dev/null 2>&1; then
    hash=$(sha256sum "$file")
    hash=${hash%% *}
  else
    hash=$(shasum -a 256 "$file")
    hash=${hash%% *}
  fi
  printf '%s  %s\n' "$hash" "$(basename "$file")" > "$file.sha256"
  echo "SHA256: $hash"
  echo "Wrote: $file.sha256"
}

report_file() {
  echo "Wrote: $1"
  write_hash "$1"
}

report_build() {
  echo "Context-Tap: $ContextTapMenu"
  path=$1
  if [ -d "$path" ]; then
    found=
    for f in "$path"/*; do
      [ -f "$f" ] || continue
      if is_package "$f"; then
        report_file "$f"
        found=1
      fi
    done
    if [ -n "$found" ]; then
      return
    fi
  fi
  report_file "$path"
}
