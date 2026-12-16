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

Use `CHROMIUM` to point to an existing browser and `PLAYWRIGHT_MODULE` for an already installed Playwright Core. Use a disposable state directory for tests or screenshots. Test OS Trash using isolated fixtures and keep native behavior platform-specific. Copilot tests must use the mock, not a real account. Changes to extension permissions or notebook source formats should include an explicit migration/test. See [design-flow.md](design-flow.md) and [EXTENSIONS.md](EXTENSIONS.md) for entry points.

The supplied CI checks Rust across Linux, macOS and Windows and runs the browser tests on Linux. No workflow publishes or deploys anything. Please settle the [license decision](LICENSE-DECISION.md) before accepting public contributions or publishing the package.
