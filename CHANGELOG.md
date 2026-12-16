# Changelog

## 0.10.3

- Replace the blanket helper/import diagnostic with inline declaration support in standard Rust cells. Run publishes imports, structs, impls and ordinary helper functions for later cells without adding any UI modes.
- Compile each declaration revision once in the selected native worker environment. Failed edits do not replace published definitions. Live values of old notebook-defined types must be explicitly recreated; unaffected std/Cargo values are not replayed.
- Add engine and browser regressions for mixed cells, aliases, broken edits, explicit recreation and retention of an open file.

## 0.10.2

- Make native Rust sessions the sole cell execution engine in Lab and the terminal. Cargo registrations and standalone notebooks use one kernel path without a source marker or an execution-mode switch.
- Remove JSON per-cell snapshots and the old implicit producer path. Plain Run executes only the selected cell; Run prerequisites and cell and Run All remain explicit actions. Keep older CLI flags and kernel aliases compatible.
- Cover native runtime behavior, Cargo-backed values, and failure modes with regression tests. Install the Playwright package and Chromium before browser tests in the Cargo/Candle CI job.
- Update the native architecture, migration guide, and measured performance report.

## 0.10.1

- Replace the Candle-only adapter with experimental Native Rust sessions. Rust compiles cells against one private dependency environment for the registered Cargo kernel; a dedicated child retains owned values without JSON checkpoints or producer replay.
- Select Native Rust in Lab or opt in with a portable source comment. Original JSON snapshot kernels remain available. Candle is now an example Cargo dependency, not a Workbench build option.
- Document type/lifetime boundaries, device setup through Cargo, and verified release scope.

## 0.10.0

- Opt into native, resident Candle tensors with a first-line notebook comment and an optional Workbench build feature. Unmarked Rust notebooks keep their previous engine.
- Edit and rerun a consumer against a live tensor without automatically replaying producers. Stale or missing inputs require an explicit rerun, and reset discards the session.
- Add CPU and optional Metal/CUDA device selection without silent CPU fallback. Keep GPU pointers and full tensor storage in the backend.
- Document supported operations, Cargo compatibility, the execution lifecycle, and the distinction between verified CPU behavior and GPU hardware checks.

## 0.9.0

- Add per-cell redo for unsaved input and saved history, with VS Code-style line editing keys.
- Let extensions declare installation and sign-in; Workbench hosts a common setup dialog.
- Add in-app installation and GitHub device sign-in for the bundled Copilot extension.
- Document cross-cell mutation limitations and next maintenance priorities.

## 0.8.0

- Run a selected Rust cell without compiling unrelated cells; display diagnostics below the cell that caused them.
- Shift-click Run to insert below after success; Shift+Enter advances, adding a cell at the end.
- Keep independent cell undo across saves, runs, switching cells and reordering during a Lab session.
- Open a new-file name prompt from the keyboard or Files toolbar.
- Provide the selected Rust draft and optional direct dependency source to reviewed Copilot prompts.
- Adopt Apache-2.0 and update the JSON dependency in the application and workers.
