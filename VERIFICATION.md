# v0.8 verification

Commands for reproducing the Linux verification (Rust/Cargo 1.85.1, Node, headless Chromium):

- `cargo fmt --all --check` and `node --check lab_static/lab.js`.
- `cargo test --locked`: parser/recovery, sibling-file resolution, cache reuse, isolated type/syntax errors, source line attribution, upstream runtime panic, Run All failure boundary, and original-source equivalence for a valid notebook.
- `cargo build --locked && npm test`: API and Chromium tests, including keyboard append, Shift-click insert, independent saved-cell undo after switching/reordering/running, local compile errors, both new-file shortcuts, workspace scoping, Linux system Trash, Cargo kernels, and the offline Copilot mock.
- `bash scripts/install-smoke.sh`: install outside the extracted source tree and check embedded assets using the installed executable; `cargo package --list --allow-dirty --locked` lists the source package contents without publishing.
- Re-run the locked dependency versions through [OSV](https://osv.dev/). Dec 16, 2026: 86 locked dependency versions (Cargo and npm test tooling) checked. Updated `serde_json` to 1.0.157 in the binary and notebook worker recipes. The rescan returned no vulnerability-class matches and one informational [RustSec maintenance advisory for transitive `chrono`](https://rustsec.org/advisories/RUSTSEC-2026-0543). The current native Trash dependency uses it to write Linux deletion timestamps; do not remove those timestamps to silence the advisory. Prefer a newer Trash implementation after validating its higher Rust minimum and desktop restore flows.

Portability boundaries: no macOS/Windows runtime or hosted CI was executed here. Real Copilot authentication/inference was not tested. The mock verifies the review and forwarding contract, not connectivity or provider behavior. The page handles Cmd/Ctrl+N when the browser delivers it; the alternate chord and explicit Files button cover browser-reserved New Window. These checks do not make the local server a sandbox.

The [v0.6 benchmark](benchmark.md) is a historical baseline, not a v0.8 performance result.
