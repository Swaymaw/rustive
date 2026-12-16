# Workbench Lab v0.4

A local, JupyterLab-style workspace for ordinary Rust notebooks. Browse files, keep notebooks in tabs, choose a Cargo kernel, and click directly on a cell to edit it. Separate cells with `// %%` in `fn main()`; Lab generates the wrappers and infers dependencies and types.

## Start the demo

Install Rust 1.85+ with a native linker and Python 3.11+. In the extracted project:

```sh
cargo build --locked
python3 lab.py examples/lab
```

Open **http://127.0.0.1:8765**. In **Files**, expand **notebooks** and open **measurements.rs**.

1. Choose **threshold_profile · kernels/low** and run **Report** (3 values meet cutoff 20).
2. Choose **threshold_profile · kernels/high** and run **Report** (1 value meets cutoff 40). This is the same saved notebook running with a different compiled library.
3. Click the **Threshold** cell's code, change `cutoff()` to `35`, then choose **Save** or press **Ctrl/⌘+Enter** to save and run the cell. Run **Report** again. It reuses the loaded measurements and reports 2. A `*` marks old results until validated by a successful rerun.

To open your own workspace, use `python3 lab.py /path/to/workspace`. The nearest package `Cargo.toml` is selected by default; **Standalone Rust** uses plain `rustc` for scripts without crate dependencies. Lab kernels register package manifests, not virtual workspace roots. Under **⋯**, rescan manifests, reload a file edited elsewhere, or restart the selected notebook session. To reread changed external data, simply run its loader cell; downstream results become stale.

Cargo builds run offline using your local Cargo cache. For a project with new registry dependencies, run `cargo fetch --manifest-path /path/to/Cargo.toml` yourself first. Lab is local and single-user: only open trusted workspaces and don't expose the server publicly.

- [design.md](design.md): registry, generated kernels, inline edits, and validity model.
- [different.md](different.md): where this differs from a full Jupyter kernel or an exact Cargo project build.
- [VERIFICATION.md](VERIFICATION.md): repeatable tests and verified scope.

The single-file browser from v0.3 remains available with `python3 serve.py examples/notebook.rs`. The original terminal modes are unchanged.
