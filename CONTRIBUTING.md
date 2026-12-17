# Contributing

Use a stable Rust toolchain (minimum 1.85), Git, and a native linker. The app does not need Node; the browser test suite does. Open issues with a small, synthetic Rust file and versions of Lab, rustc, the browser and the host OS. Avoid customer data, account tokens and absolute private paths.

## Check a change

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked          # the browser tests use target/debug/workbench-lab
npm ci
npm run browser:install       # once: downloads Chromium for playwright-core
npm test
bash scripts/install-smoke.sh # optional: install and run from outside the checkout
```

CI runs the same steps: formatting and clippy (warnings are errors), a `cargo check` on the minimum Rust version, Rust tests on Linux, macOS and Windows, browser tests on Linux and macOS, and a RustSec advisory check. No workflow publishes or deploys anything.

The first test run compiles a notebook dependency environment; later runs and parallel tests reuse it from `target/test-env-cache` (override with `WORKBENCH_CACHE_DIR`). Delete that directory if you change `src/native/environment.inc` or `bootstrap.inc` and want to see a cold build; the cache key already includes both files.

## Where things are

Start with the [code map](docs/design-flow.md). In short:

- `src/notebook.rs`, `src/syntax.rs`: cell parsing and the shared syntax helpers.
- `src/auto/`: dependency inference (`plan.rs`), generated cell modules (`native_plan.rs`), session state and messages (`native_session.rs`), compiler diagnostics (`diagnostics.rs`).
- `src/native/`: the worker process, shared dependency environment and its cache.
- `src/lab/`: browser actions (`mod.rs`), HTTP and access control (`server.rs`), files, history, extensions.
- `lab_static/`: the browser UI. `tests/*.cjs` drive it through Playwright; `tests/support/lab.cjs` starts a Lab for a test.

## Debugging generated code

Set `WORKBENCH_DUMP_DIR=/some/dir` to write each generated cell module (`cell-<n>-<skipped>.rs`, where `<skipped>` counts dropped store lines) before it is compiled. Cell code becomes a closure: inputs are taken from the worker's typed slots into ordinary locals, the body runs inside `catch_unwind`, and each export and each input is stored back on its own line. When rustc rejects one of those store lines (a moved input, or an export that borrows from the cell), Workbench drops that line, recompiles, and remembers why, so the user gets a precise message instead of an error inside generated code. `tests/auto.rs` has end-to-end cases for each of these paths.

## Guidelines

All notebooks use the native runtime. Exercise a registered Cargo kernel, verify that editing a consumer does not rerun its producer, and check stale, Stop and restart behavior. Candle and its GPU libraries belong to the example or notebook project, not the app. Keep platform/GPU validation claims separate from the CPU suite. See [the native engine guide](docs/native-rust.md).

Use `CHROMIUM` to point to an existing browser and `PLAYWRIGHT_MODULE` for an already installed Playwright Core. Use a disposable state directory for tests or screenshots. Test OS Trash using isolated fixtures and keep native behavior platform-specific. Copilot tests must use the mock, not a real account. Changes to extension permissions or notebook source formats should include an explicit migration/test. Name new test files by feature, not by release.

Contributions are made under the [Apache License 2.0](LICENSE). Submit only changes you have the right to contribute; keep third-party notices. See [release checks](docs/OPEN-SOURCE.md) before distributing prebuilt binaries or publishing a crate.
