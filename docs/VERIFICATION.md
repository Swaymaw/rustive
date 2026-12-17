# Workbench Lab verification

## v0.11.0

Run locally on macOS 26 (Darwin 25.6.0) arm64, Apple M3 Pro, with rustc 1.94.0, Node 26.8.2 and Playwright Core 1.62.1 with its pinned Chromium headless shell:

- `cargo fmt --all --check` and `cargo clippy --locked --all-targets -- -D warnings`: clean. `cargo +1.85 check --locked --all-targets`: clean (declared MSRV).
- `cargo test --locked`: 32 unit and 14 integration tests passed, repeated on a cold and a warm environment cache. New cases cover moves, macros and mutation of inputs; inputs kept after errors and panics; consumed and borrowed bindings explained to later cells; one environment build shared by concurrent sessions; retry after a failed or abandoned build; idle workers exiting when stdin closes; cancelling a compile without losing the worker; stale scratch sweeping.
- `npm test`: 23 passed, 1 skipped (the Candle scenario, which needs `RNB_TEST_NATIVE_CANDLE=1`). New `tests/lab_server.cjs` checks that the page needs the token, the cookie and API rules, that the tree answers while a cell loops forever, and that Stop ends Run all at that cell. Two scenarios that previously failed on macOS (a `/private` path alias and `Control+Home`) and one that only passed because Linux deleted a file first were fixed in the tests.
- `bash scripts/install-smoke.sh`: passed, including the tokenless-page 403 check.
- The benchmark was rerun with release builds of v0.10.3 and v0.11.0 on the same machine; see [the benchmark](benchmark.md).
- The Candle example on a machine without its crates downloaded: the first run fetched once and built in 76 s, the next took 2 s from the cache. With `CARGO_NET_OFFLINE=true`, a missing crate is reported with a fetch hint.
- Hosted GitHub Actions, Linux, Windows and GPU execution were not run for this version.

## v0.10.3 inline declarations

- Rust 1.100.1 on Linux x64: formatting and locked Rust test suite passed (17 unit and 12 integration tests). A plain `rustc --edition=2021` build and Workbench Run All both printed `output: results` for the shipped inline example.
- New engine regressions: no automatic publication of an unrun definition; mixed imports, struct and statements; cross-cell type identity; original file lines for a rejected edit; last good definition remains usable; explicit recreation after an edit; the same `File` reads subsequent bytes without reopening. Re-running unchanged declarations keeps type identity.
- Browser regression uses the ordinary editor, Save and Run for an inline declaration, checks the incompatible-value diagnostic, and recreates the producer in place. The checked-in workflow still installs dependencies and Chromium before running browser tests. The Cargo alias scenario also uses an inline import. The separately enabled CPU Candle scenario passed with the expected tensor values. The browser tests obtain the package version from metadata and wait for saved Markdown rather than treating the draft preview as persistence.
- From the extracted source ZIP, locked local installation and an out-of-tree smoke verified both the ordinary closure example and the new inline declarations example, with version 0.10.3 in the CLI and embedded UI.
- Previous v0.10.2 timings below and in `bench/results.json` remain baseline measurements, not a new benchmark of declaration edits. An edited declaration adds one native library compile.
- Clippy was unavailable in the local toolchain. Hosted Actions, macOS, Windows and GPU execution were not run here.

## v0.10.2 native-only release

Use a current Rust toolchain and native linker. The app does not need Node at runtime. To exercise the Rust and browser release checks locally:

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets
cargo test --locked
cargo build --locked
npm ci
npm run browser:install
npm test
bash scripts/install-smoke.sh
cargo package --list --allow-dirty --locked
```

### Browser CI dependency fix

The test suite imports `playwright-core` as a **Node package** from the locked dependency graph. Installing Chromium without `npm ci` does not install that package; a job in that state can fail with “Cannot find module 'playwright-core'” before any browser test runs. The Linux browser job runs `npm ci`, installs Chromium and its system libraries with `npx --no-install playwright-core install --with-deps chromium`, fetches the Candle demo dependencies, builds Workbench, then runs `npm test`. The Candle API/client coverage uses the same native-only build and needs no app feature. It can also be run locally:

```sh
cargo fetch --locked --manifest-path examples/candle/Cargo.toml
cargo run --locked --manifest-path examples/candle/Cargo.toml
bash scripts/resident-device-smoke.sh cpu
RNB_TEST_NATIVE_CANDLE=1 node --test --test-concurrency=1 tests/native_browser.cjs
```

### Acceptance checks

- A plain unmarked notebook and a registered Cargo notebook both use the native worker. A plain requested run does not execute missing prerequisites. Explicit prerequisite execution and Run All are distinct actions.
- A consumer can be edited and recompiled without reopening its producer’s file, rebuilding its dependency-defined value or tensor, or rerunning that producer. Compare scalar values and producer counts rather than treating a shape or title as proof.
- A producer change makes dependent values stale, a restart discards live bindings, and a failed compile does not replay other cells. Already executed mutation and I/O are not transactions.
- Compatibility requests are covered separately: existing `--native` and `native:` inputs are accepted; legacy GPU-suffixed markers produce a migration error instead of silently choosing a device.

See [the native guide](native-rust.md) for workspace setup and the [performance report](benchmark.md) for workloads, timings and benchmark scope.

### Observed Linux verification

A direct terminal smoke with a binary reporting version `0.10.2` used an unmarked notebook with three cells. It first refused to run cell 2 without cell 1, then ran all three explicitly in a single session: a mutation from 10 to 13 was visible to a subsequent consumer. The same session sequence with the compatibility `--native` flag produced identical output.

The release verification on Linux x86-64 used Rust 1.100.1, Node 24.24.0, the npm lockfile's Playwright Core 1.62.1, and official Chrome for Testing Headless Shell 151.0.7922.34. The release checks passed 14 Rust unit tests and 10 Rust integrations. The Node runner passed all 22 entries (21 substantive scenarios and the test helper), including native Candle CPU integration and the real browser. Targeted tests also verified implicit nearest-manifest selection for an aliased Cargo dependency and the sole native kernel for a plain unmarked source file. The type-mismatch regression verified an ambiguous producer literal is not coerced or silently replayed; an explicit `usize` annotation and user-run producer repairs it.

The Playwright CDN returned HTTP 403 in the verification environment, so the exact browser build was supplied from Google's official distribution using the local `CHROMIUM` executable override. There was no package-module override. The GitHub workflow keeps the mandatory Playwright/Chromium installation ahead of tests. Its YAML and setup order were checked locally; a hosted GitHub Actions run was not performed here.

### Hardware and platform scope

Local verification is Linux CPU. Mac, Windows, Metal and CUDA should not be inferred from Linux results or from the configured CI matrix. For a device smoke on compatible hardware, run `bash scripts/resident-device-smoke.sh metal:0` or `bash scripts/resident-device-smoke.sh cuda:0`. In interactive projects, enable the backend on the notebook’s Cargo dependency and use the corresponding Rust device constructor. Workbench supplies no CPU fallback. Report driver and toolchain versions and distinguish compilation, device execution, synchronization and readback when benchmarking GPU workloads.

## Historical scope

v0.10.1 offered the native worker alongside a JSON checkpoint engine. v0.10.0 had a separate Candle adapter. Their mode selectors, application feature flags and test reports do not describe v0.10.2. Likewise, earlier platform or extension setup checks are separate from the local native-only release verification.
