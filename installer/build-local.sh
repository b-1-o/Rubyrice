#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

export PATH="$HOME/.cargo/bin:$PATH"

if ! command -v cargo >/dev/null 2>&1; then
    echo "Cargo is missing. Run installer/bootstrap-cachyos.sh first." >&2
    exit 1
fi

cargo check --workspace
cargo build --release --workspace

DEST="$HOME/.local/bin"
install -d "$DEST"
install -m 755 target/release/ruby-shell "$DEST/ruby-shell"
install -m 755 target/release/ruby-greeter "$DEST/ruby-greeter"

echo
echo "Built preview binaries:"
echo "  $DEST/ruby-shell"
echo "  $DEST/ruby-greeter"
echo
echo "No startup files or login services were changed."
