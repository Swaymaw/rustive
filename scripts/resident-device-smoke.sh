#!/usr/bin/env bash
# Verify one backend against the plain Cargo example, with one feature-free Workbench.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd -P)"
cd "$root"
device="${1:-cpu}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/project/src"
cp examples/candle/Cargo.toml examples/candle/Cargo.lock "$tmp/project/"
manifest="$tmp/project/Cargo.toml"
case "$device" in
  cpu) cp examples/candle/src/main.rs "$tmp/project/src/main.rs"; features=() ;;
  cuda:*|metal:*)
    backend="${device%%:*}"
    ordinal="${device#*:}"
    case "$ordinal" in ''|*[!0-9]*) echo "Invalid device ordinal" >&2; exit 2;; esac
    sed -e "s|Device::Cpu|Device::new_$backend($ordinal)?|" examples/candle/src/main.rs > "$tmp/project/src/main.rs"
    sed "s|candle-core = \"=0.11.1\"|candle-core = { version = \"=0.11.1\", features = [\"$backend\"] }|" "$manifest" > "$tmp/cargo.toml"
    mv "$tmp/cargo.toml" "$manifest"
    features=(--features "$backend") ;;
  *) echo "Use cpu, cuda:N or metal:N" >&2; exit 2 ;;
esac
cargo run --quiet --locked --manifest-path "$manifest" "${features[@]}" > "$tmp/cargo.out"
cargo run --quiet --locked -- "$tmp/project/src/main.rs" --native --manifest-path "$manifest" run-all > "$tmp/lab.out"
grep -x '20' "$tmp/lab.out"
diff -u "$tmp/cargo.out" "$tmp/lab.out"
echo "Verified native matmul scalar on $device"
