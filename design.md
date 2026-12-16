# Workbench Lab design notes

## Source and execution

Use a shared comment-cell parser and frontend execution contract. Rust cells remain ordinary statements inside main. Markdown needs to be commented-out Rust, but does not need a block wrapper. New edits use one line comment per Markdown line, plus a narrow `//|` escape if a line would look like a delimiter. A compatibility reader for older Markdown blocks is intentionally retained. The formatter masks Markdown bodies and restores them afterwards to preserve prose and fences.

The process works in the notebook directory for runtime I/O. For file-backed top-level module declarations, generated snapshots rebase module paths to the real sibling files; the source is not rewritten. Modules within the notebook directory are fingerprinted to invalidate affected session outputs. Broad macro-driven module layouts, compile-time includes opened relative to generated wrappers, and arbitrary Cargo scripts are not transparently projected. Use the chosen Cargo package where possible.

## v0.10.1 native Rust engine

[See the architecture and run lifecycle](docs/native-rust.md). The kernel selector or first nonblank source marker selects Native Rust. The standard Cargo path remains available for compatible exports through JSON checkpoints. Both use the normal Rust cell source and preserve the explicit distinction between a single run, a prerequisite run, and Run All.

The native path projects the selected Cargo environment into a notebook-local scratch build. One toolchain and dependency build produce the private shared `__wb_env` Rust dylib and child bootstrap. Actual `rustc` compiles each selected cell module against that same environment. Type witnesses for earlier cells may be compiled but are not called during a selected-cell run. The execution wrapper checks and retrieves typed bindings from worker-owned storage. Editing a cell invalidates its outputs and downstream inputs without scheduling execution, and the worker publishes a new current result only when the selected cell succeeds.

The child's dynamic loader invokes a narrow generated `extern "C"` entry with an opaque state pointer. This is entirely inside the child: the state contains owned `Any` values and type-checked access, and the live Rust values and device allocations never enter the frontend or supervisor. The same-generation runtime keeps loaded modules available so retained values have valid code and destructors. This does not make Rust's ABI stable between unrelated toolchains, support arbitrary shared libraries, or sandbox trusted notebook execution.

The old Candle adapter is no longer an execution path. The replacement is not a claim of unrestricted cross-cell Rust: owning named values is the primary case, and cross-cell lifetime changes, moves, or closure types have experimental boundaries. Crate features and device constructors come from the user's project; Workbench does not install, choose, or emulate a GPU backend.

## Interface

The UI takes cues from the [Colab notebook overview](https://colab.research.google.com/notebooks/basic_features_overview.ipynb): distinct text/code surfaces, a lightweight cell command rail, and an uncluttered outline rather than showing every action as a large box. CSS variables back color and spacing settings. Menus share a single outside-pointer / Escape / mutual-exclusion handler; they do not install per-row document listeners.

Host-native Delete is intentionally reversible when supported. No fallback permanently unlinks items after Trash fails. Legacy Lab Trash is still visible so previous files can be recovered. Copy Path resolves the currently registered file at the server, and falls back to an explicit copy dialog when Clipboard API permission is limited.

## Extensions and release packaging

Use a manifest/version boundary instead of package-specific UI code. Copilot is one built-in manifest, off by default. Provider input is limited to the reviewed excerpt and question; enabling a setting does not authorize sending. The browser never receives arbitrary extension JavaScript and cannot ask the backend to run an arbitrary command. The local trusted command boundary is not a sandbox.

All server assets are embedded at compile time. A Cargo installation supplies a single executable, with separate persistent settings and private scratch workers. The source handoff includes CI, issue templates, contribution and security guidance. No package is published, no external upload is performed by the app without a user action, and the source is licensed under Apache-2.0.


## v0.8 interaction and history

The file remains the source of truth. The browser saves the outgoing draft when moving to another cell. The server tracks an in-memory ID per cell, carries IDs across explicit insert/delete/move operations, and keeps bounded preimages of just that cell’s body. A cell undo changes only its own body and still uses the file revision guard. The separate notebook Undo restores a complete previous file revision. Histories are not stored in the Rust source, cannot undo notebook execution side effects, and reset on server restart. External changes, full-source rewrites or excessive history can invalidate saved undo entries.

The New File action starts in the parent of the active file when that folder is granted, or the first registered folder otherwise. A browser can consume Ctrl/⌘+N before dispatching the event. We do not request fullscreen/keyboard lock; Ctrl/⌘+Alt+N and the Files **＋** button call the same form.

## Standard Cargo execution and diagnostics

For a single Run in the standard kernel, the engine compiles the requested Rust cell and the transitive inputs inferred for it. Items outside `main` are shared and still have to compile. Run All attempts a shared build for a clean notebook, then falls back to ordered isolated runs if that build fails so earlier cells can report results. Independent earlier and later cells do not need to type-check for a selected run. Cached producers may still be included for type-checking, without executing them again if their cached exports suffice. First consumption of an extra binding can require a producer rebuild/rerun.

Compiler span mapping translates generated wrapper locations back to original Rust notebook lines. Failures refer to the source cell when known, or the requested cell if shared code or Cargo has no cell location. Recognizable notebooks keep their cell boundaries through typical malformed statements and unmatched delimiters. Unclosed strings/comments or a damaged outer structure can obscure boundaries; use the full-source editor to fix those. Standalone validation is separate (for example `rustc notebook.rs` for a std-only notebook).

## v0.9 editor and extension lifecycle

The browser keeps local textarea undo and redo stacks while a draft is open. Saved operations use the server's independent, bounded cell stacks and stable in-session IDs with file revision checks. A new save forks only that cell’s history. Both operations intentionally leave notebook-wide undo separate.

Workbench owns a common setup surface: get status, request installation, request login, show a verification code/link, cancel, and enable the extension once ready. The registered extension declares its specific setup routine and provider information; the browser does not know the executable, arguments, credentials, or vendor-specific flow. Setup is not triggered by opening a notebook and is independent of the per-prompt review. A setup workflow may contact the declared provider only when the user starts it.
