# Workbench Lab v0.10.3

A local, Rust-powered browser notebook for ordinary Rust source files. Workbench is a single installable Rust application; Python and Node are not runtime requirements.

![Workbench Lab notebook showing Rust cells and executed output](docs/assets/workbench-lab-cells.png)

## Install and use

Install Rust 1.85+ and a native linker, then run this from the extracted project:

```sh
cargo install --path . --locked
workbench-lab lab ~/path/to/notebooks --port 8765
```

Open **http://127.0.0.1:8765**. If `workbench-lab` isn't on your PATH, add Cargo's bin directory (usually `~/.cargo/bin`). This is a source-local install, not a registry release. Do not substitute `cargo install rnb`: that command installs an [unrelated crate](https://crates.io/crates/rnb). There is no background system service. `cargo install` installs for the current account; once on PATH it runs from any folder. No workspace files are modified by installation.

| Control                               | Behavior                                                                                                                                                                                                                                                                                                                                                              |
| ------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Shift+Enter / Shift-click Run**     | Shift+Enter saves, runs and advances; it appends a cell at the end. Shift-click Run always inserts a fresh cell below after success. A failure stays on the current cell. Markdown saves/renders and advances without executing.                                                                                                                                      |
| **Ctrl/⌘+Enter**                      | Run the current Rust cell without advancing.                                                                                                                                                                                                                                                                                                                          |
| **Run all**                           | Run Rust cells in source order, stopping at the first failure. The error appears below the cell that produced it.                                                                                                                                                                                                                                                     |
| **Run prerequisites and cell**        | In the cell’s **⋯** menu. Run missing or stale dependencies and then the selected cell. Current prerequisite outputs are reused.                                                                                                                                                                                                                                      |
| **Undo / redo a cell**                | Use Ctrl/⌘+Z and Ctrl/⌘+Shift+Z in the editor (Ctrl+Y also redoes), or the cell’s **⋯** menu. Unsaved edits are handled first. Saved history follows the cell across save, run, reorder, and reopening in the same Lab session. Saving a new edit clears redo only for that cell. Notebook toolbar Undo is separate. Neither history reverses execution side effects. |
| **New file**                          | Ctrl/⌘+N opens the name prompt if the browser delivers the shortcut. If it opens a browser window instead, use Ctrl/⌘+Alt+N or **＋** next to Files.                                                                                                                                                                                                                  |
| **Open Path / Register Cargo kernel** | Choose files, folders or package manifests independently.                                                                                                                                                                                                                                                                                                             |
| **Copy path / Delete…**               | Copy the absolute path. Delete asks for confirmation and uses the host OS Trash or Recycle Bin. Restore using the OS. Lab Trash is only for old entries or the existing compatibility API. If native Trash rejects an operation, Lab reports it and does not perform a permanent delete.                                                                              |
| **Settings**                          | Adjust the accent, focus, success/error and syntax colors, type, navigation indentation and cell spacing. Enable trusted extensions.                                                                                                                                                                                                                                  |

The terminal uses the same notebook engine: `workbench-lab path/to/notebook.rs cells`, `workbench-lab path/to/notebook.rs run 2`, or `workbench-lab path/to/notebook.rs run-all`. The retired separate prefix-replay and explicit-function DAG implementations aren't included. Compatible earlier ZIPs remain available separately.

## Native sessions are the only execution mode

Open an ordinary `.rs` notebook; no source marker or mode selection is required. Choose **Standalone Rust** for the standalone environment or register a Cargo manifest and choose that kernel by name. Workbench compiles the requested cell against the selected environment and keeps its owned values in the notebook worker’s memory. Editing or running a consumer does not silently rerun its producers. For stale or missing inputs, run the producer yourself or choose **Run prerequisites and cell** explicitly.

Since v0.10.2, the old JSON checkpoint engine is no longer included. Existing saved source and Cargo registrations still work, but old checkpoints are not live state; rerun producers in the new session. JSON still carries UI requests and results, not native values. Older `--native` CLI flags and `native:` kernel-key prefixes are accepted for compatibility; neither selects a separate engine. The CLI can use a project’s dependencies with `--manifest-path Cargo.toml`.

Try the [Candle example](examples/candle/src/main.rs) with the [native quickstart and architecture diagram](docs/native-rust.md). The native engine is still experimental at arbitrary cross-cell boundaries. It can retain mutable Rust objects, which means running a consumer can change an earlier value. Source edits and undo do not roll those changes back. See [verification](VERIFICATION.md) for the tested scope and the [performance report](benchmark.md) for the measured workloads.

## Define a struct in a normal cell

Try [the inline declarations notebook](examples/inline-declarations/notebook.rs). Use ordinary `// %%` cells inside `main`. Run the cell defining the imports, struct and methods, then the cell creating an instance, then the cell using it. A normal cell can combine definitions and statements. There is no Setup cell or helper crate to create. **Run** publishes the definitions; saving or undoing source does not apply them.

A successful edit creates a new shared revision. Rerun the cells that create values of old notebook-defined types; unrelated native values can stay live. A failed edit leaves the last good definitions in effect. Nothing replays automatically. See [semantics and limitations](docs/inline-declaration-design.md).

## Editor shortcuts

These commands act on the current line or selected lines, as in [VS Code](https://code.visualstudio.com/docs/reference/default-keybindings). The browser can reserve some keys; use the editor’s buttons or cell menu when a shortcut does not reach Lab.

| Shortcut                                     | Action                                        |
| -------------------------------------------- | --------------------------------------------- |
| `Ctrl/⌘+Z`, `Ctrl/⌘+Shift+Z` (or `Ctrl+Y`)   | Undo / redo in this cell                      |
| `Ctrl/⌘+S`                                   | Save the current edit                         |
| `Ctrl/⌘+/`                                   | Toggle `//` comments in Rust                  |
| `Tab` / `Shift+Tab`; `Ctrl/⌘+]` / `Ctrl/⌘+[` | Indent or outdent Rust                        |
| `Ctrl+M` (`Ctrl+Shift+M` also works)         | Switch Tab between indenting and moving focus |
| `Alt/Option+Shift+↑/↓`                       | Duplicate selected lines above or below       |
| `Ctrl/⌘+Shift+K`                             | Delete the selected lines                     |
| `Alt/Option+Shift+F` or `Ctrl+Shift+I`       | Preview rustfmt on the current Rust edit      |
| `Escape`                                     | Cancel the current edit                       |
| `Shift+Enter`, `Ctrl/⌘+Enter`                | Run and advance, or run in place              |

## Work with neighboring files

Try `workbench-lab lab examples/neighbors`, then open **notebook.rs** and use **Run all**. It imports `support/summary.rs`, reads `measurements.txt` and writes `summary.txt` beside the notebook. The working directory for notebook code is the notebook's parent. Supported file-backed top-level modules stay linked to their original file; a Rust helper change makes cached outputs stale. Changes to runtime data are deliberate: rerun the loading cell.

A valid Rust-only notebook works directly with `rustc`. Lab compiles the selected cell against the shared environment. Earlier bodies may be checked as type witnesses, but they do not run. Unrelated broken cells do not block an isolated run. Changes to a file cursor, mutable value, or other side effect are real and can persist until that value is regenerated or the session restarts. Use a whole-file `rustc` or Cargo check when you want to verify standalone behavior. This version keeps Cargo as the route for modules outside the notebook directory or complex workspaces. Compile-time includes should use Cargo or an explicit, well-defined path; see [design.md](design.md).

## Markdown and extensions

New Markdown is plain Rust line comments, so the source stays tidy:

```rust
// %% [md] Notes
// ## Results
// Use **Run all** to reproduce.
```

A text line that would look like another delimiter uses `//|`. Older block-style Markdown is readable and migrates when edited. Rustfmt does not re-indent the stored prose.

Try the offline extension with `workbench-lab lab examples/neighbors --extensions-dir examples/extensions`, then enable **Local outline** in Settings and use a cell's **⋯** menu. Copilot uses the same extension interface. It is disabled by default. In **Settings → Extensions → GitHub Copilot**, choose **Set up → Install and sign in**. Workbench installs the extension’s pinned official CLI locally on supported hosts, then shows a one-time code and a link to GitHub. Complete [GitHub’s device sign-in](https://docs.github.com/en/copilot/how-tos/copilot-cli/set-up-copilot-cli/authenticate-copilot-cli) there. Workbench does not collect your password or token. No separate manual CLI setup is required on supported hosts. Your GitHub.com account and organization policies still determine access. The host needs its normal secure credential store; Workbench does not fall back to plaintext credentials on a headless machine.

To use Copilot, open it from a cell’s **⋯** menu, review the exact prompt and choose **Send reviewed prompt to GitHub**. Dependency source is optional, and outputs are suggestions, never automatic edits. Live authenticated Copilot was not tested. See [EXTENSIONS.md](EXTENSIONS.md) for the contribution schema and platform details.

## Native performance

On the measured Linux x64 host, a warm consumer edit and rerun over a resident 100,000-integer vector took **239 ms median / 440 ms p95**, including compilation and local HTTP. None of the 40 warm edits across the two fixtures reran its producer. See the [methodology and results](benchmark.md) and [raw timings](bench/results.json); these are not macOS, GPU, or cross-version speedup figures.

## Checks and contribution

See [CONTRIBUTING.md](CONTRIBUTING.md), [VERIFICATION.md](VERIFICATION.md), [design-flow.md](design-flow.md), and [plans.md](plans.md). See the [native performance report](benchmark.md) for the benchmark workflow, measurements, and scope. The project is [Apache-2.0 licensed](LICENSE). See [OPEN-SOURCE.md](OPEN-SOURCE.md) for release checks and [THIRD_PARTY.md](THIRD_PARTY.md) for the dependency inventory.

The server binds to loopback. Run only trusted notebooks, Cargo kernels and extensions. This is not an execution sandbox.
