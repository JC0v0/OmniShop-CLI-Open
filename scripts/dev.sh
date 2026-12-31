#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

setup=false
test_cli=false
for option in "$@"; do
  case "$option" in
    --setup) setup=true ;;
    --test) test_cli=true ;;
    *) echo "Usage: bash scripts/dev.sh [--setup] [--test]" >&2; exit 2 ;;
  esac
done

case "$(uname -s)" in
  Darwin) os=macos; suffix=dylib; hash=(shasum -a 256) ;;
  Linux) os=linux; suffix=so; hash=(sha256sum) ;;
  *) echo "Expected macOS or Linux" >&2; exit 1 ;;
esac
case "$(uname -m)" in
  x86_64) arch=x64 ;;
  arm64|aarch64) arch=arm64 ;;
  *) echo "Unsupported CPU" >&2; exit 1 ;;
esac
asset="libsqlcipher-$os-$arch.$suffix"
lib="native/$asset"
expected=$(awk -v file="$asset" '$2 == file {print $1}' native/SHA256SUMS)
[[ $expected =~ ^[0-9a-f]{64}$ ]] || { echo "Invalid native/SHA256SUMS" >&2; exit 1; }
verify() {
  [[ -f "$1" && ! -L "$1" && "$("${hash[@]}" "$1" | awk '{print $1}')" == "$expected" ]] ||
    { echo "SQLCipher verification failed: $1" >&2; exit 1; }
}
if [[ ! -e "$lib" && ! -L "$lib" ]]; then
  "$setup" || { echo "Missing SQLCipher. Run bash scripts/dev.sh --setup" >&2; exit 1; }
  tmp=$(mktemp native/sqlcipher.XXXXXXXX)
  trap 'rm -f -- "$tmp"' EXIT
  curl -fsSL --proto '=https' --proto-redir '=https' --retry 3 --max-time 120 \
    "https://github.com/JC0v0/OmniShop-CLI-Open/releases/download/sqlcipher-4.22.0-r1/$asset" -o "$tmp"
  verify "$tmp"
  mv -n "$tmp" "$lib"
fi
verify "$lib"

if "$setup"; then
  cargo fetch --locked
  npm ci --ignore-scripts --no-audit --no-fund
  node node_modules/playwright-core/cli.js install chromium
fi
export CARGO_TARGET_DIR="$PWD/target"
cargo build --release --locked --offline --bin omnishop
cp target/release/omnishop ./omnishop
if "$test_cli"; then
  cargo test --release --locked --offline
  python3 -I tests/sqlcipher.py "$lib"
fi
echo "Ready: $PWD/omnishop"
