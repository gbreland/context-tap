# Build scripts source this file.
# It puts Node and Cargo on PATH, checks those programs, and installs the ui packages when ui/node_modules is missing.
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
prepend_path /opt/homebrew/bin
prepend_path /usr/local/bin
prepend_path /Users/Shared/bin
export PATH

if ! command -v npm >/dev/null 2>&1; then
  echo "npm was not found. Install Node.js and add it to PATH." >&2
  return 1
fi
if ! command -v cargo >/dev/null 2>&1; then
  echo "cargo was not found. Install Rust and add it to PATH." >&2
  return 1
fi
if [ ! -d ui/node_modules ]; then
  npm --prefix ui install
fi
