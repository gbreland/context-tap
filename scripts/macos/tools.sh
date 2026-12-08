# Add local Node and Cargo directories to PATH.
# Source this file from a Mac build script. Do not run it alone.
if [ "${BASH_SOURCE[0]:-$0}" = "$0" ]; then
  echo "Source this file from a build script. Do not run it alone." >&2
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
