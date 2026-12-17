# Workbench Lab design notes

## Source and execution

Use a shared comment-cell parser and frontend execution contract. Rust cells remain ordinary statements inside main. Markdown needs to be commented-out Rust, but does not need a block wrapper. New edits use one line comment per Markdown line, plus a narrow `//|` escape if a line would look like a delimiter. A compatibility reader for older Markdown blocks is intentionally retained. The formatter masks Markdown bodies and restores them afterwards to preserve prose and fences.

The process works in the notebook directory for runtime I/O. For file-backed top-level module declarations, generated cell modules rebase module paths to the real sibling files; the source is not rewritten. Modules within the notebook directory are fingerprinted to invalidate affected session outputs. Broad macro-driven module layouts, compile-time includes opened relative to generated wrappers, and arbitrary Cargo scripts are not transparently projected. Use the chosen Cargo package where possible.

## Native Rust engine

[See the architecture and run lifecycle](native-rust.md). Standalone notebooks and registered Cargo kernels now share one execution engine; the selected kernel chooses the Rust environment, not a runtime mode. Neither a source marker nor a terminal flag is needed. JSON carries requests, text results and status, but no longer checkpoints native values.

The engine projects the selected Cargo environment into a build keyed by the toolchain, projected manifest, lock file and runtime sources. That build produces the shared `__wb_env` Rust dylib and child bootstrap once; it is cached and reused by every session with the same key, and a lock file makes concurrent sessions wait for one build instead of racing. Actual `rustc` compiles each selected cell module against that same environment. Type witnesses for earlier cells may be compiled but are not called by single-cell Run. The execution wrapper takes each input binding out of worker-owned storage into a real local of the right type (inferred from never-called witness closures), runs the cell body inside `catch_unwind`, publishes exports only on success, and stores each input back on its own line whether the body succeeded, returned an error or panicked. Every binding has its own `(cell, name)` slot. Editing a cell invalidates downstream inputs without scheduling execution. Run prerequisites and cell is an explicit dependency walk; Run All is an explicit source-order run.

For inline declarations, `src/auto/declarations.rs` extracts supported outer items from the normal cell, preserving source positions. The worker stages a uniquely named Rust declarations library against the same Cargo environment. It compiles the selected statements with that library and publishes the revision only after a successful Run. A normal consumer never executes the declarations cell to find a missing name. See [the inline declarations design](inline-declaration-design.md) for scope, pinning, type revisions and expected diagnostics.

The child's dynamic loader invokes a narrow generated `extern "C"` entry with an opaque state pointer. This is entirely inside the child: the state contains owned `Any` values and type-checked access. Live values and device allocations never enter the frontend or supervisor. Loaded modules stay available for the worker's lifetime because retained values may still need their code and destructors. This does not promise a stable Rust ABI across unrelated toolchains or sandbox the code.

Because inputs are ordinary locals, the compiler checks moves and borrows exactly as in a single function. When rustc rejects one of the generated store lines (an input the cell moved away, or an export that borrows from the cell), the engine drops that line, recompiles, remembers the reason for that cell and its input shapes, and reports it in plain words to the cell that later needs the value. A moved input is recorded as consumed, so Run prerequisites can recreate it. Closures that capture by reference and some closure signatures remain boundary limitations. Mutable access can change a live imported binding; a subsequent error, source edit or undo cannot roll back an already executed side effect. Project manifests and normal Rust constructors determine GPU use. Workbench does not emulate a GPU backend or silently switch to CPU.

## Interface

The UI takes cues from the [Colab notebook overview](https://colab.research.google.com/notebooks/basic_features_overview.ipynb): distinct text/code surfaces, a lightweight cell command rail, and an uncluttered outline rather than showing every action as a large box. CSS variables back color and spacing settings. Menus share a single outside-pointer / Escape / mutual-exclusion handler; they do not install per-row document listeners.

Host-native Delete is intentionally reversible when supported. No fallback permanently unlinks items after Trash fails. Legacy Lab Trash is still visible so previous files can be recovered. Copy Path resolves the currently registered file at the server, and falls back to an explicit copy dialog when Clipboard API permission is limited.

## Extensions and release packaging

Use a manifest/version boundary instead of package-specific UI code. Copilot is one built-in manifest, off by default. Provider input is limited to the reviewed excerpt and question; enabling a setting does not authorize sending. The browser never receives arbitrary extension JavaScript and cannot ask the backend to run an arbitrary command. The local trusted command boundary is not a sandbox.

All server assets are embedded at compile time. A Cargo installation supplies a single executable, with separate persistent settings and private scratch workers. The source handoff includes CI, issue templates, contribution and security guidance. No package is published, no external upload is performed by the app without a user action, and the source is licensed under Apache-2.0.


## v0.8 interaction and history

The file remains the source of truth. The browser saves the outgoing draft when moving to another cell. The server tracks an in-memory ID per cell, carries IDs across explicit insert/delete/move operations, and keeps bounded preimages of just that cell’s body. A cell undo changes only its own body and still uses the file revision guard. The separate notebook Undo restores a complete previous file revision. Histories are not stored in the Rust source, cannot undo notebook execution side effects, and reset on server restart. External changes, full-source rewrites or excessive history can invalidate saved undo entries.

The New File action starts in the parent of the active file when that folder is granted, or the first registered folder otherwise. A browser can consume Ctrl/⌘+N before dispatching the event. We do not request fullscreen/keyboard lock; Ctrl/⌘+Alt+N and the Files **＋** button call the same form.

## Source mapping and diagnostics

Compiler span mapping translates generated wrapper locations back to the original notebook. Failures refer to the source cell when known, or the requested cell if shared code or Cargo has no cell location. Recognizable notebooks keep their cell boundaries through typical malformed statements and unmatched delimiters. Unclosed strings/comments or a damaged outer structure can obscure boundaries; use the full-source editor to fix those. A whole-file Cargo check remains separate from interactive cell execution.

## v0.9 editor and extension lifecycle

The browser keeps local textarea undo and redo stacks while a draft is open. Saved operations use the server's independent, bounded cell stacks and stable in-session IDs with file revision checks. A new save forks only that cell’s history. Both operations intentionally leave notebook-wide undo separate.

Workbench owns a common setup surface: get status, request installation, request login, show a verification code/link, cancel, and enable the extension once ready. The registered extension declares its specific setup routine and provider information; the browser does not know the executable, arguments, credentials, or vendor-specific flow. Setup is not triggered by opening a notebook and is independent of the per-prompt review. A setup workflow may contact the declared provider only when the user starts it.
