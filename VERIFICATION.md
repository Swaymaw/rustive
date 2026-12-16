# v0.7 verification

Verified on Linux with Rust/Cargo 1.85.1, Node, and Chromium. Commands and test dependencies are documented in [CONTRIBUTING.md](CONTRIBUTING.md).

- `cargo fmt --all --check` and browser JavaScript syntax checks.
- `cargo test --locked`: Rust parser, Markdown/legacy migration, module resolution, cache and engine tests. Retired prefix-replay / v0.2 named-function tests are not part of this release.
- Integration suites in `tests/*.cjs`: browser keyboard/run-and-advance, stale/cached output, outside-click menu dismissal and Escape, Copy Path, system Trash on isolated Linux data, Markdown, real manifests, sibling module changes, and extension controls.
- `bash scripts/install-smoke.sh`: install via Cargo and launch the installed binary from an unrelated directory. No frontend build step is required.
- Copilot is validated through a fake CLI that asserts restrictive flags, captures precisely the reviewed prompt, and verifies one-time approval. No GitHub login, network call or subscription was used. macOS Finder Trash, Windows Recycle Bin and hosted GitHub Actions were not run here. The CI matrix is included for the owner to run after creating a public or private repository.

Previous measurements remain in [benchmark.md](benchmark.md) as a v0.6 baseline; no new v0.7 performance claim is made.
