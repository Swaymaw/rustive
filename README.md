# Workbench Lab v0.6

A local, Rust-powered browser notebook for ordinary `.rs` files. Rust remains the source of truth; the browser adds Markdown, inline editing, dependency-aware execution, and Cargo kernels.

## Start

```sh
cargo build --locked
./target/debug/rnb lab examples/lab --port 8765
```

Open **http://127.0.0.1:8765**. Expand **notebooks** and open **measurements.rs**. Use **⋯ → Register Cargo kernel** and select a discovered package or browse to another local manifest. The example has two packages in **kernels/low** and **kernels/high**. Use **Open Path** to pick another local folder or individual notebook; no absolute path needs to be pasted.

No Python or Node is required to run Lab. Install `rustfmt` with `rustup component add rustfmt` to enable Rust formatting. `--port` changes the loopback port; `--state-dir` or `RNB_HOME` selects where registry and theme settings live. For explicit registration from a shell, keep using `--root PATH`, `--notebook FILE` and `--kernel Cargo.toml`. Lab runs trusted local code and is not a sandbox.

## Notebook and editor controls

| Action | Control |
|---|---|
| Edit | Click Rust source or a Markdown cell. Use Tab to indent Rust; formatting and Markdown insertion tools appear in the editor. |
| Advance | **Shift+Enter** saves a current draft and focuses the next cell without running it. |
| Run | **Run** / **Ctrl+Enter** or **⌘+Enter** runs one Rust cell with valid cached prerequisites. |
| Run everything | **Run all** runs every Rust cell once in document order and stops on the first runtime error. Markdown is not executed. |
| Insert / reorder | Hover or focus a cell to show **＋ Rust** and **＋ Markdown** above and below it. The arrows move the cell in the saved file. A reorder can make the Rust invalid if a consumer moves before its producer. |
| Undo | Native undo handles unsaved keystrokes. **↶ Undo** restores saved source for notebook edits, formatting, and cell insertions, moves, or deletions. External edits are never silently overwritten. |
| Other files | Edit visible UTF-8 text even for extensions such as TOML, JSON, YAML and INI. Markdown gets highlighting and preview. Binary files aren't editable. Pass `--read-only-text` to turn off non-Rust editing. |

All changes preserve the `.rs` format. Rust cells use `// %% Title`; Markdown uses `// %% [md] Title` followed by a `/* rnb:markdown` comment. Lab losslessly escapes text that could terminate or nest that comment. The file still compiles with normal Rust tooling, using the chosen Cargo context if it has dependencies.

## Performance baseline

The table below tracks server startup, cold compile/run, warm metadata view, warm selective run, warm Run All, edit-to-result, response size, and idle server RSS. Reproduce with `node bench/bench.cjs` after building; use `RNB_BINARY` to point to a release or alternate binary. See [benchmark.md](benchmark.md) for methodology and limits.

| Metric | 4,096 values | 100,000 values |
|---|---:|---:|
| Startup incl. first HTTP page (n=1) | 48.0 ms | 14.0 ms |
| Cold Run All (n=1) | 19.68 s | 18.91 s |
| Open saved notebook, median / p95 (n=20) | 16.4 / 89.0 ms | 8.5 / 61.1 ms |
| Cached report, median / p95 (n=20) | 42.9 / 88.5 ms | 47.3 / 87.2 ms |
| Warm Run All, median / p95 (n=8) | 79.5 / 151.1 ms | 374.8 / 594.2 ms |
| Threshold edit + report, median (n=3) | 1.33 s | 1.36 s |
| Cached report response, JSON body | 44.4 KiB | 3.3 KiB |
| Idle server RSS after workload | 8.83 MiB | 7.25 MiB |

Measured on one Linux x86-64 cloud host with Rust 1.85.1, a debug build, offline crate sources and fresh worker build directories. Cold Run All includes worker compilation. These are local API measurements, not browser-rendering timings or macOS estimates.

## Documentation

- [REQUIREMENTS.md](REQUIREMENTS.md): acceptance criteria.
- [design-flow.md](design-flow.md): request and execution flow, plus repository map.
- [design.md](design.md): persistence, execution, and safety decisions.
- [plans.md](plans.md): prioritized improvements based on benchmarks and scripted usage.
- [VERIFICATION.md](VERIFICATION.md): test commands and scope.
