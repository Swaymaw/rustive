# Workbench Lab v0.6: design flow

```text
Browser (embedded HTML/CSS/JS)
  ├─ Picker → names-only local navigation → explicit folder/file grant
  ├─ Kernel picker → bounded scan → explicit Cargo.toml registration
  ├─ Edit / move / format / add / delete / undo
  │    → origin + host + token check → resolve granted path
  │    → check revision → parse / atomically replace → retain undo preimage
  └─ Run / Run All → immutable file snapshot
       → standalone or selected Cargo recipe → validate original Rust
       → parse comment boundaries + infer lexical bindings
       → compile wrappers lazily → run ordered Rust cells in worker
       → owned JSON cache + logs → typed response → browser renders text safely
```

## Where the code lives

| Location | Role |
|---|---|
| `src/main.rs` | Dispatches legacy terminals, internal engine and Rust Lab server. |
| `src/lab/mod.rs` | Loopback HTTP, origin/token enforcement, API routing, revision checks and kernel session routing. |
| `src/lab/paths.rs`, `picker.rs`, `files.rs` | Grants, visual file navigation, bounded discovery, non-overwriting file creation and recoverable Trash. |
| `src/lab/registry.rs`, `src/auto/kernel.rs` | Cargo metadata, isolated build recipes, dependency generations and worker builds. |
| `src/lab/history.rs` | Per-file undo on exact known revisions; bounded, session-only preimages. |
| `src/notebook.rs`, `notebook_edit.rs` | Rust-aware delimiter detection, structural edits, Markdown code/comment round-trip. |
| `src/auto/plan.rs`, `src/auto/mod.rs`, `runner.rs` | Dependency inference, compile/run order, cached JSON values and diagnostics. |
| `lab_static/`, `src/lab/theme.rs`, `theme.json` | Workspace, keyboard and pointer interactions, safe previews, styling. |
| `tests/`, `bench/bench.cjs` | Real runtime and Chromium regression tests, synthetic end-to-end API baseline. |

## State boundaries

Persisted: source file, local grants, registered Cargo manifests, theme, and per-root Trash entries. Temporary: compiled workers, cell values, stale previews, undo history and open tabs. Only an explicit grant moves a picker path into the file tree. Discovery lists candidate package manifests, not automatically trusted kernels.
