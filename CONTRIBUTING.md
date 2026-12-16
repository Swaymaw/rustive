# Contributing

Use a stable Rust toolchain (minimum 1.85 on Linux), Git, and a native linker. The app does not need Node; the browser test suite does. Open issues with a small, synthetic Rust file and versions of Lab, rustc, the browser and the host OS. Avoid customer data, account tokens and absolute private paths.

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets
cargo test --locked
cargo build --locked
npm ci
npm run browser:install
npm test
```

All notebooks use the native runtime. Test with one consistent local Rust toolchain and a native linker. Exercise a registered Cargo kernel, verify that editing a consumer does not rerun its producer, and check stale and restart behavior. Candle and its GPU libraries belong to the example or notebook project, not the app. Keep platform/GPU validation claims separate from the Linux CPU suite. See [the native engine guide](docs/native-rust.md).

The Node suite imports `playwright-core`, which is installed by `npm ci`. Chromium is a separate download; use `npm run browser:install` locally (or `npx --no-install playwright-core install --with-deps chromium` on Linux CI) before running browser tests. A browser being present alone does not make the Node package available.

Use `CHROMIUM` to point to an existing browser and `PLAYWRIGHT_MODULE` for an already installed Playwright Core. Use a disposable state directory for tests or screenshots. Test OS Trash using isolated fixtures and keep native behavior platform-specific. Copilot tests must use the mock, not a real account. Changes to extension permissions or notebook source formats should include an explicit migration/test. See [design-flow.md](design-flow.md) and [EXTENSIONS.md](EXTENSIONS.md) for entry points.

The supplied CI checks Rust across Linux, macOS and Windows and runs the browser tests on Linux. No workflow publishes or deploys anything. Contributions are made under the [Apache License 2.0](LICENSE). Submit only changes you have the right to contribute; keep third-party notices. See [release checks](OPEN-SOURCE.md) before distributing prebuilt binaries or publishing a crate.
