# Changelog

## 0.11.0

### Notebook behavior

- Values from earlier cells are ordinary locals inside a cell: moves, macros (`assert_eq!`, `vec!`), method calls and mutation all work. Each binding has its own slot, so recreating one value no longer invalidates its siblings.
- A cell that fails or panics keeps its inputs and publishes nothing. A value moved away by a cell is reported by name with the cell that consumed it; a value that borrows from its cell stays usable there and later cells get a plain explanation instead of a generated-code compiler error.
- **■ Stop** interrupts a running compile (values kept) or cell (worker reset). Run all stops at the interrupted cell. `WORKBENCH_CELL_TIMEOUT` optionally limits cell run time; by default there is no limit.
- The Lab serves requests on several threads: the file tree, other notebooks and Stop stay responsive while a cell runs. A provider call from an extension no longer blocks the Lab.

### Performance and resources

- Compiled dependency environments are cached per toolchain and dependency set (`WORKBENCH_CACHE_DIR`, default in the OS cache directory) and shared by sessions, notebooks and restarts. A second session's first cell drops from about 1.9 s to about 0.6 s in the benchmark. Unused entries are pruned after 30 days.
- Idle workers no longer poll: requests arrive over a pipe and a worker exits when its Lab exits, including on Windows. Scratch directories left by crashed processes are removed at startup.
- A Cargo kernel whose crates are not downloaded yet no longer fails with an offline resolution error: the build stays offline, and only when Cargo reports something missing does Workbench run one `cargo fetch` for the host target. `CARGO_NET_OFFLINE=true` keeps it fully offline.
- The worker calls the toolchain's `rustc` directly instead of going through the rustup proxy for every cell.

### Security

- The page requires the access token printed in the terminal (or the same-site cookie set from it). Previously any local page load received the token.

### Contributors

- `WORKBENCH_DUMP_DIR` writes generated cell modules for debugging. Shared syntax helpers replace several duplicated parsers. Lab actions are a typed enum; HTTP lives in `src/lab/server.rs`.
- CI caches builds, cancels superseded runs, denies clippy warnings, checks the 1.85 MSRV, audits advisories and runs browser tests on macOS too. Browser tests no longer assume Linux paths or key bindings; test files are named by feature.
- Design and release documents moved to `docs/`. The benchmark separately reports empty-cache and cached-environment cold starts.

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
