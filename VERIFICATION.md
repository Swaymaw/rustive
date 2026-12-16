# Verification

Test environment: Linux x86-64, Rust/Cargo and rustfmt 1.85-era toolchain, Node 24, headless Chromium. No Python process launches the app or runs this suite.

- `cargo test --locked`: 23 Rust tests cover legacy CLI, Rust parsing, inferred cached cells, revisions, path grants and theme validation.
- `node --test tests/lab_files.cjs tests/lab_kernels.cjs`: tests the actual loopback Rust process, not a mock. Covers create/rename, Trash/Restore, no-overwrite checks, symlink/traversal protection, optional text editing, stale writes, separate workspace kernels with inherited Rust 2024 and aliased path dependencies.
- `node --test tests/lab_browser.cjs`: Chromium path registration across directories, selectable Cargo builds, stale marker behavior, editor highlighting and rustfmt, structural cell changes, Markdown edits, file creation and Trash restoration, theme changes on disk, restart persistence, loopback request guards and narrow viewport layout.
- `cargo fmt --all --check` and `node --check lab_static/lab.js`: format and syntax checks.

Build first with `cargo build --locked`. Node is only for integration tests; the browser test additionally needs Playwright Core (`npm install --no-save playwright-core`) and an installed Chromium executable passed as `CHROMIUM=/path/to/chromium`. If the package is installed outside this project, `PLAYWRIGHT_MODULE` can point to it. The runtime does not need these test dependencies. macOS, Windows and Safari were not exercised in this verification.
