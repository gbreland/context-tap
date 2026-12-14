# Build scripts source this file.
# It puts Node and Cargo on PATH, checks those programs, checks WebKitGTK, and installs the ui packages when ui/node_modules is missing.
if [ "${BASH_SOURCE[0]:-$0}" = "$0" ]; then
  echo "Build scripts source this file." >&2
  exit 1
fi

prepend_path() {
  dir=$1
  if [ -d "$dir" ]; then
    case ":$PATH:" in
      *":$dir:"*) ;;
      *) PATH="$dir:$PATH" ;;
    esac
  fi
}

prepend_path "$HOME/.cargo/bin"
prepend_path "$HOME/.local/bin"
export PATH

if ! command -v npm >/dev/null 2>&1; then
  echo "npm was not found. Install Node.js and add it to PATH." >&2
  return 1
fi
if ! command -v cargo >/dev/null 2>&1; then
  echo "cargo was not found. Install Rust and add it to PATH." >&2
  return 1
fi
if command -v pkg-config >/dev/null 2>&1 && ! pkg-config --exists webkit2gtk-4.1; then
  echo "webkit2gtk-4.1 was not found. Install the Tauri Linux prerequisites (see README)." >&2
  return 1
fi
if [ ! -d ui/node_modules ]; then
  npm --prefix ui install
fi
