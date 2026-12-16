# v0.6 verification

Linux x86-64, Rust 1.85.1, Node 24, real headless Chromium. The app itself is Rust-only. No macOS, Windows, Safari or human usability test is claimed.

- `cargo test --locked`: 25 Rust tests, including Markdown comment escape/Unicode, implicit-preamble moves, the cell parser, inferred outputs, dependency validation, cache reuse, legacy terminals, source revisions and theme safety.
- `node --test tests/lab_files.cjs tests/lab_kernels.cjs tests/v06_operations.cjs`: three real-server scenarios for scoped file operations, authored Cargo contexts, non-default port, Markdown round-trip, Run All failure stop, text editing and external-change-safe Undo.
- `node --test tests/lab_browser.cjs tests/v06_browser.cjs`: two real Chromium browser scenarios. Previous release regression: external kernel selection, syntax highlight and rustfmt, cells, text/Markdown, Trash and restore, themes, narrow layout and restart. New interactions: visual path picker and discovered manifests, Shift+Enter saving and advancing without execution, live Markdown preview, Markdown within the Rust source, ordered Run All, arrows, Undo of edit/move/insert, and an arbitrary UTF-8 extension.
- `cargo fmt --all --check`, `node --check lab_static/lab.js` and the reproducible [benchmark](benchmark.md).

Build with `cargo build --locked` before Node tests. For the browser tests supply Chromium with `CHROMIUM=/path/to/chromium` and install Playwright Core (`npm install --no-save playwright-core`), or set `PLAYWRIGHT_MODULE` to an existing module. These are verification dependencies, not app runtime dependencies.
