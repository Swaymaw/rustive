# Verification

Checked from the extracted archive on Debian Linux x86-64, Rust and Cargo 1.85.1, Python 3.12 and real headless Chromium 156.

| Command | Coverage |
|---|---|
| `cargo test --locked` | 21 existing and integration Rust tests: native compilation, parser, inferred output, dependency invalidation, non-replayed load, legacy modes. |
| `python3 tests/lab_registry.py` | 3 real workspace/registry integration tests: virtual workspace members, inherited Rust 2024 edition, renamed path dependency and features, isolation of generated builds, revision and path guards, rejection of unsupported patches. |
| `python3 tests/lab_browser.py` | Real file tree and tabs, inline edits, stale markers, rerun after input deletion, different outputs from different Cargo kernels, kernel-generation rotation after a library edit, path guards and narrow layout. |
| `python3 tests/browser.py` | Regression of the v0.3 single-file browser and rich output. |
| `python3 tests/terminal_smoke.py` | Real PTY formatting and NO_COLOR. |

Browser tests require Python Playwright and Chromium. Install the test browser via `python3 -m playwright install chromium`, or set `CHROMIUM` to a local browser executable. These dependencies are not required to launch the UI. Run `cargo build --locked` first if invoking a Python test directly. This ZIP ships source and test data, not binaries.
