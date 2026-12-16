# Verification

Verified on Debian Linux x86-64, Rust/Cargo 1.85.1, Python 3.12, and Chromium 156. Source only; no binaries or toolchains bundled.

- `cargo test --locked`: 21 tests passed (4 parser, 5 inferred-cell engine, 7 legacy terminal, 5 existing DAG).
- `cargo fmt --all --check` and JavaScript syntax check: passed.
- `python3 tests/terminal_smoke.py`: passed with real pseudo-terminal output and NO_COLOR.
- Browser test: `python3 tests/browser.py` after building. It uses Python Playwright, with bundled Chromium installed via `python3 -m playwright install chromium` or an existing browser selected with `CHROMIUM=/path/to/chromium`. Playwright is a test-only dependency.
- Browser coverage includes native execution through the UI, scoped cache reuse after the input file was removed, changing the count from 3 to 2 after a saved edit, subsequent target-only rerun, rich text and separate stderr, compiler diagnostics for wrong Rust types, external-edit conflict, safe literal HTML rendering, cache reset, loopback request guards and no horizontal overflow at a 390px viewport.

Platform verification does not cover macOS, Windows or Safari. Only use trusted local Rust files; request checks are not process isolation.
