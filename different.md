# Differences and known limits

### A Cargo kernel is a projected package build, not arbitrary `cargo run`

Lab supports packages in Rust editions 2018, 2021 and 2024, host builds, normal direct dependencies, default features, package libraries, and ordinary workspace inheritance. It does not select custom feature sets, alternate profiles or cross targets in the UI. A virtual workspace has selectable member packages, not its own executable kernel. A binary-only package can supply dependencies; it does not export its internal bin code as a library.

The generated notebook binaries are new Cargo targets. Their lockfile can resolve differently from the original because notebook transport is a new dependency; the project lockfile is only a seed. Package-specific build-script outputs, unusual `CARGO_MANIFEST_DIR` consumers, workspace lints/profiles, package metadata, compile-time `include!` paths, and `cfg` assumptions in bin targets may behave differently. Git/alternate-registry direct dependencies and workspace `[patch]`/`[replace]` are rejected explicitly in this version rather than flattened incorrectly. Some Cargo configs can force incompatible targets or wrappers; start with the standalone kernel or use a simple workspace member library. Local dependencies must be within the opened workspace for the directly projected graph. Build scripts and program I/O are not confined by the browsing root.

### Asterisk does not certify all external state

The asterisk means code/dependencies or the chosen kernel changed, or a new validation failed. There is no background filesystem watcher; reload a file or run a cell to check revisions. Non-Rust inputs such as datasets, environment changes, Cargo build-script assets and untracked transitive file reads are not fingerprinted comprehensively. Rerun the reader cell or restart the notebook session when those inputs change. If the server restarts or an idle session is evicted, its temporary caches are gone. Closing a tab is not a destructive file action.

### A session is not a Python-style live interpreter

Each worker run still crosses a serialization boundary. Owned tuple/vector/string/scalar values work; live borrows, file handles, GUI objects and arbitrary trait objects cannot be carried between cells. A legal source can fail the generated wrapper because of this or because the conservative parser cannot infer arbitrary macro-dependent code. Imports and helper items belong outside `main`. Worker compilation checks the complete source, so unrelated invalid code can prevent a run. Cached data may still be expensive to decode. Neither serializing small examples nor passing browser tests proves large-workload throughput.

### What is out of scope

No multi-user hosting, code sandbox, terminals, image widgets, session persistence across server restarts, file creation/rename/delete in the browser, or editor for non-Rust files. Linux and Chromium were tested; macOS, Windows and Safari were not.
