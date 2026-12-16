# Workbench Lab v0.7

A local, Rust-powered browser notebook for ordinary Rust source files. Workbench is a single installable Rust application; Python and Node are not runtime requirements.

## Install and use

Install Rust 1.85+ and a native linker, then run this from the extracted project:

```sh
cargo install --path . --locked
workbench-lab lab ~/path/to/notebooks --port 8765
```

Open **http://127.0.0.1:8765**. If `workbench-lab` isn't on your PATH, add Cargo's bin directory (usually `~/.cargo/bin`). This is a source-local install, not a registry release. Do not substitute `cargo install rnb`: that command installs an [unrelated crate](https://crates.io/crates/rnb). There is no background system service. `cargo install` installs for the current account; once on PATH it runs from any folder. No workspace files are modified by installation.

| Control | Behavior |
|---|---|
| **Shift+Enter** | Save, run the current Rust cell, and advance after success. Failed Rust stays focused. Markdown saves/renders and advances without executing. |
| **Ctrl/⌘+Enter** | Run the current Rust cell without advancing. |
| **Run all / Undo** | Run Rust cells once in source order, or undo a saved source edit. Undo cannot reverse a running cell's side effects. |
| **Open Path / Register Cargo kernel** | Choose files, folders or package manifests independently. |
| **Copy path / Delete…** | Copy the absolute path. Delete asks for confirmation and uses the host OS Trash or Recycle Bin. Restore using the OS. Lab Trash is only for old entries or the existing compatibility API. If native Trash rejects an operation, Lab reports it and does not perform a permanent delete. |
| **Settings** | Adjust the accent, focus, success/error and syntax colors, type, navigation indentation and cell spacing. Enable trusted extensions. |

The terminal uses the same notebook engine: `workbench-lab path/to/notebook.rs cells`, `workbench-lab path/to/notebook.rs run 2`, or `workbench-lab path/to/notebook.rs run-all`. The retired separate prefix-replay and explicit-function DAG implementations aren't included. Compatible earlier ZIPs remain available separately.

## Work with neighboring files

Try `workbench-lab lab examples/neighbors`, then open **notebook.rs** and use **Run all**. It imports `support/summary.rs`, reads `measurements.txt` and writes `summary.txt` beside the notebook. The working directory for notebook code is the notebook's parent. Supported file-backed top-level modules stay linked to their original file; a Rust helper change makes cached outputs stale. Changes to runtime data are deliberate: rerun the loading cell.

For Rust-only use, the same source works directly with `rustc`. This version keeps Cargo as the route for modules outside the notebook directory or complex workspaces. Compile-time includes should use Cargo or an explicit, well-defined path; see [design.md](design.md).

## Markdown and extensions

New Markdown is plain Rust line comments, so the source stays tidy:

```rust
// %% [md] Notes
// ## Results
// Use **Run all** to reproduce.
```

A text line that would look like another delimiter uses `//|`. Older block-style Markdown is readable and migrates when edited. Rustfmt does not re-indent the stored prose.

Try the offline extension with `workbench-lab lab examples/neighbors --extensions-dir examples/extensions`, then enable **Local outline** in Settings and use a cell's **⋯** menu. Copilot uses the same extension interface. It is disabled by default and uses the official, separately installed and authenticated GitHub Copilot CLI. You review the exact prompt and choose **Send reviewed prompt to GitHub**; results are suggestions, never automatic edits. Live authenticated Copilot was not tested. See [EXTENSIONS.md](EXTENSIONS.md).

## Checks and contribution

See [CONTRIBUTING.md](CONTRIBUTING.md), [VERIFICATION.md](VERIFICATION.md), [design-flow.md](design-flow.md), and [plans.md](plans.md). The runnable [benchmark harness](bench/bench.cjs) and [v0.6 baseline](benchmark.md) are retained for comparisons. Review [LICENSE-DECISION.md](LICENSE-DECISION.md) before publishing: no public license has been selected.

The server binds to loopback. Run only trusted notebooks, Cargo kernels and extensions. This is not an execution sandbox.
