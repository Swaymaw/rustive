#!/usr/bin/env bash
set -euo pipefail
tmp="$(mktemp -d)"
pid=""
cleanup() { if [ -n "$pid" ]; then kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; fi; rm -rf "$tmp"; }
trap cleanup EXIT
root="$(pwd -P)"
cargo install --path "$root" --locked --debug --root "$tmp/install"
binary="$tmp/install/bin/workbench-lab"
if [ -f "$binary.exe" ]; then binary="$binary.exe"; fi
mkdir "$tmp/outside"
cd "$tmp/outside"
"$binary" --version
"$binary" lab --help
printf 'fn main() {\n    // %%%% Install check\n    println!("ok");\n}\n' > install-check.rs
"$binary" install-check.rs cells | grep 'Install check'
printf 'fn main() {\n// %%%% Producer\nlet f = move |x:i32| x + 2;\n// %%%% Consumer\nprintln!("{}", f(18));\n}\n' > native-check.rs
"$binary" native-check.rs run-all | grep -x '20'
cp "$root/examples/inline-declarations/notebook.rs" inline-check.rs
"$binary" inline-check.rs run-all | grep -x 'output: results'
# Check embedded UI assets from the installed executable, outside its checkout.
if command -v curl >/dev/null 2>&1; then
  "$binary" lab --state-dir "$tmp/state" --port 0 > "$tmp/server.log" 2>&1 &
  pid=$!
  url=""
  for _ in $(seq 1 50); do
    url="$(sed -n 's/^Open \(http:\/\/127\.0\.0\.1:[0-9]*\/?token=[0-9a-f]*\).*/\1/p' "$tmp/server.log" | head -1)"
    if [ -n "$url" ]; then break; fi
    sleep 0.2
  done
  if [ -z "$url" ]; then cat "$tmp/server.log"; exit 1; fi
  origin="${url%%/?token=*}"
  # The page is only served with the printed access token.
  status="$(curl -s -o /dev/null -w '%{http_code}' "$origin/")"
  [ "$status" = "403" ] || { echo "tokenless page returned $status"; exit 1; }
  curl -fsS "$url" > "$tmp/page.html"
  grep 'Workbench Lab' "$tmp/page.html"
  version="$("$binary" --version | awk '{print $NF}')"
  grep -F "class=\"version-tag\">$version<" "$tmp/page.html"
  curl -fsS "$origin/render.mjs" > "$tmp/render.mjs"
  grep 'export function paint' "$tmp/render.mjs"
  curl -fsS "$origin/editor.mjs" > "$tmp/editor.mjs"
  grep 'export function lineEdit' "$tmp/editor.mjs"
fi
