# v0.9 verification

Reproduce the Linux checks with Rust/Cargo 1.85.1, Node and headless Chromium:

- `cargo fmt --all --check`, `node --check lab_static/lab.js`, and `node --check lab_static/editor.mjs`.
- `cargo test --locked`: notebook parser and recovery, isolated type/syntax errors, cache behavior, cell-local runtime diagnostics, and setup parser guards.
- `cargo build --locked && npm test`: includes both saved and unsaved cell redo, separate histories across reorder and file reopen, source revision conflicts, keyboard controls, extension installation/sign-in UI and activation/cancel state, and mock Copilot prompt review.
- `bash scripts/install-smoke.sh` and `cargo package --list --allow-dirty --locked`: confirm the application and embedded editor assets load from a clean source install, without publishing.
- On Dec 16, 2026, [OSV](https://osv.dev/) matched no vulnerability-class advisories in 94 locked Rust and browser test dependency versions. The existing informational [chrono maintenance notice](https://rustsec.org/advisories/RUSTSEC-2026-0543) remains; the current Trash dependency uses it for Linux deletion timestamps.

The official Linux x64 Copilot release installed through the managed setup API, passed its pinned size and SHA-256 checks, and was exercised with `--version` and `login --help`. The macOS arm64 and Windows x64 archives also matched their pinned SHA-256 values and expected executable members; those binaries were not executed. Managed sign-in tests use a fake provider, not a live GitHub login. A real successful login requires the host’s secure credential store and an eligible account. macOS/Windows paths are declared, but hosted CI and native sign-in/Trash were not executed. The [v0.6 benchmark](benchmark.md) is historical; no v0.9 performance claim is made.
