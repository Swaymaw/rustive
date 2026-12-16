# Workbench Lab v0.10.1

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
| **Shift+Enter / Shift-click Run** | Shift+Enter saves, runs and advances; it appends a cell at the end. Shift-click Run always inserts a fresh cell below after success. A failure stays on the current cell. Markdown saves/renders and advances without executing. |
| **Ctrl/⌘+Enter** | Run the current Rust cell without advancing. |
| **Run all** | Run Rust cells in source order, stopping at the first failure. The error appears below the cell that produced it. |
| **Run prerequisites and cell** | Native Rust only, in the cell’s **⋯** menu. Explicitly run missing or stale dependencies and then the selected cell. Current prerequisite outputs are reused. |
| **Undo / redo a cell** | Use Ctrl/⌘+Z and Ctrl/⌘+Shift+Z in the editor (Ctrl+Y also redoes), or the cell’s **⋯** menu. Unsaved edits are handled first. Saved history follows the cell across save, run, reorder, and reopening in the same Lab session. Saving a new edit clears redo only for that cell. Notebook toolbar Undo is separate. Neither history reverses execution side effects. |
| **New file** | Ctrl/⌘+N opens the name prompt if the browser delivers the shortcut. If it opens a browser window instead, use Ctrl/⌘+Alt+N or **＋** next to Files. |
| **Open Path / Register Cargo kernel** | Choose files, folders or package manifests independently. |
| **Copy path / Delete…** | Copy the absolute path. Delete asks for confirmation and uses the host OS Trash or Recycle Bin. Restore using the OS. Lab Trash is only for old entries or the existing compatibility API. If native Trash rejects an operation, Lab reports it and does not perform a permanent delete. |
| **Settings** | Adjust the accent, focus, success/error and syntax colors, type, navigation indentation and cell spacing. Enable trusted extensions. |

The terminal uses the same notebook engine: `workbench-lab path/to/notebook.rs cells`, `workbench-lab path/to/notebook.rs run 2`, or `workbench-lab path/to/notebook.rs run-all`. The retired separate prefix-replay and explicit-function DAG implementations aren't included. Compatible earlier ZIPs remain available separately.

## Native Rust sessions

Choose the Cargo kernel entry prefixed **Native Rust ·** to retain owned Rust values across cell runs, including tensors from dependencies such as Candle. Workbench compiles the selected code with Rust against a shared environment for that registered kernel. Editing a consumer does not rerun its producers; stale or missing inputs require an explicit run.

There is no special Workbench build feature or Candle-only syntax. Register your project’s Cargo manifest, then select its Native Rust entry in Lab. The optional `// workbench: native` marker selects this mode for the file, without changing what ordinary Cargo compiles. Original Cargo entries keep JSON snapshots for compatible exports.

Try the [Candle example](examples/candle/src/main.rs) with the [Native Rust quickstart and architecture diagram](docs/native-rust.md). Native mode is experimental: not every way of splitting valid Rust code across cells is supported. GPU execution depends on your own Cargo dependency configuration and compatible hardware. See [verification](VERIFICATION.md) for the tested scope.

## Editor shortcuts

These commands act on the current line or selected lines, as in [VS Code](https://code.visualstudio.com/docs/reference/default-keybindings). The browser can reserve some keys; use the editor’s buttons or cell menu when a shortcut does not reach Lab.

| Shortcut | Action |
|---|---|
| `Ctrl/⌘+Z`, `Ctrl/⌘+Shift+Z` (or `Ctrl+Y`) | Undo / redo in this cell |
| `Ctrl/⌘+S` | Save the current edit |
| `Ctrl/⌘+/` | Toggle `//` comments in Rust |
| `Tab` / `Shift+Tab`; `Ctrl/⌘+]` / `Ctrl/⌘+[` | Indent or outdent Rust |
| `Ctrl+M` (`Ctrl+Shift+M` also works) | Switch Tab between indenting and moving focus |
| `Alt/Option+Shift+↑/↓` | Duplicate selected lines above or below |
| `Ctrl/⌘+Shift+K` | Delete the selected lines |
| `Alt/Option+Shift+F` or `Ctrl+Shift+I` | Preview rustfmt on the current Rust edit |
| `Escape` | Cancel the current edit |
| `Shift+Enter`, `Ctrl/⌘+Enter` | Run and advance, or run in place |

## Work with neighboring files

Try `workbench-lab lab examples/neighbors`, then open **notebook.rs** and use **Run all**. It imports `support/summary.rs`, reads `measurements.txt` and writes `summary.txt` beside the notebook. The working directory for notebook code is the notebook's parent. Supported file-backed top-level modules stay linked to their original file; a Rust helper change makes cached outputs stale. Changes to runtime data are deliberate: rerun the loading cell.

For the standard kernel, a valid Rust-only notebook works directly with `rustc`. Lab compiles the selected cell and its inferred dependencies, plus items shared outside `main`. Unrelated broken cells do not block that run. To update a binding from another cell, rebind it (for example `let score = score + 2;`) rather than mutating it in place, which can leave later cells reading the earlier value. Use a whole-file `rustc` or Cargo check when you want to verify the standalone program. This version keeps Cargo as the route for modules outside the notebook directory or complex workspaces. Compile-time includes should use Cargo or an explicit, well-defined path; see [design.md](design.md).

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

## Checks and contribution

See [CONTRIBUTING.md](CONTRIBUTING.md), [VERIFICATION.md](VERIFICATION.md), [design-flow.md](design-flow.md), and [plans.md](plans.md). The runnable [benchmark harness](bench/bench.cjs) and [v0.6 baseline](benchmark.md) are retained for comparisons. The project is [Apache-2.0 licensed](LICENSE). See [OPEN-SOURCE.md](OPEN-SOURCE.md) for release checks and [THIRD_PARTY.md](THIRD_PARTY.md) for the dependency inventory.

The server binds to loopback. Run only trusted notebooks, Cargo kernels and extensions. This is not an execution sandbox.
