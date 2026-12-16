# Workbench Lab verification

## v0.10.1 Native Rust

Use a current Rust toolchain and a native linker for the Native Rust checks. The app does not need Node at runtime; its Lab protocol and browser tests do.

```sh
cargo fmt --all --check
cargo test --locked
cargo build --locked
npm ci
npm run browser:install
npm test
```

To exercise the optional **example** dependency, not an application feature:

```sh
cargo fetch --locked --manifest-path examples/candle/Cargo.toml
cargo run --locked --manifest-path examples/candle/Cargo.toml
bash scripts/resident-device-smoke.sh cpu
RNB_TEST_NATIVE_CANDLE=1 node --test --test-concurrency=1 tests/native_browser.cjs
```

The native suite uses Lab’s request protocol. Its fixtures cover an open Rust file and a capturing closure reused through consumer recompilation, a dependency-defined opaque Rust type, and the real Candle matrix consumer. Use scalar equality and producer invocation counts as acceptance checks. The ordinary Cargo example should print 20. A stale or reset dependency should require an explicit run rather than automatically invoking the producer.

Run `bash scripts/install-smoke.sh` and `cargo package --list --allow-dirty --locked` for the source-install and package checks. See [the Native Rust guide](docs/native-rust.md) for how to register a Cargo kernel and select native execution.

### Observed Linux verification

The release passed 14 Rust unit checks and 9 Rust integrations. The standard Node/Chromium run passed all 21 enabled entries; the Candle-only entry was then run with its explicit test environment flag and passed. The source archive also passed the feature-free install and embedded-asset smoke.

On Linux with Rust 1.100.1, the Lab File and capturing-closure test passed: the consumer advanced the same open file across edits, a compiler error did not advance it, and the producer count stayed at one until explicitly requested. The registered Cargo test also retained one opaque counter from a renamed local path dependency across two consumer versions and observed the expected values (12 and 113). The registered Candle test compiled and ran three edited consumers with one producer run; the same live CPU tensor returned 20, 29, and 68. All three targeted Native Rust protocol tests passed without Workbench feature flags.

The terminal `--native --manifest-path` check also matched ordinary Cargo output for an aliased path dependency. The browser regression selected Native Rust from the menu for an unmarked file and executed prerequisites explicitly.

Separate Linux worker checks verified that compilation errors leave live state intact, diagnostics map back to source, retired slots are no longer usable, and a changed Rust toolchain identity is refused instead of loading into the existing worker.

### Hardware and platform scope

CPU verification is Linux-only. Metal and CUDA builds and device execution were not verified on this host. For a hardware smoke on a matching host, run `bash scripts/resident-device-smoke.sh metal:0` or `bash scripts/resident-device-smoke.sh cuda:0`. For an interactive run, enable the corresponding dependency feature in the notebook’s Cargo manifest, fetch the dependencies, use the appropriate Candle device constructor in the source, and select the registered manifest’s Native Rust kernel. Verify the matrix against a native CPU baseline, recompile only the consuming cell, then check that the producer ran once and scalar readback agrees. Keep compilation time, device work, and readback separate in any performance claim. The app does not provide a device shim or CPU fallback.

## Historical releases

The previous v0.10.0 CPU fixture verified a separate Candle-specific adapter. Its feature flags and adapter tests are not checks of the v0.10.1 Native Rust implementation. The earlier [v0.6 benchmark](benchmark.md) is historical and not evidence of current performance. Hosted platform results, native Trash behavior, live Copilot authentication, and CUDA/Metal device results remain separate from local Linux CPU verification.
