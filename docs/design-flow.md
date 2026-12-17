# Code map and request flow

[![Architecture and lifecycle of native Rust bindings](native-rust.svg)](native-rust.md)

| Location | Role |
|---|---|
| `src/main.rs` | Installed binary dispatches Lab, the terminal frontend and the test engine protocol. |
| `src/lab/server.rs` | Loopback HTTP, access token and cookie, origin checks, assets, a small request thread pool and shutdown. |
| `src/lab/mod.rs` | Typed browser actions, revision checks, kernel routing and per-session locking; Interrupt bypasses all locks. |
| `src/lab/format.rs` | rustfmt for whole notebooks and single cells with Markdown masked. |
| `src/lab/{paths,files,picker,history}.rs` | Workspace grants, native Delete and legacy restore, local browse/discovery, and source undo. |
| `src/auto/{plan,neighbors,kernel,declarations}.rs` | Infer dependencies, split inline declarations, link modules and project Cargo kernels. |
| `src/auto/{native_plan,native_session,diagnostics}.rs` | Generated cell modules (take inputs, run the body under `catch_unwind`, store exports and inputs back), compiler feedback on rejected store lines, binding availability and user-facing messages. |
| `src/native/{mod.rs,worker.rs,environment.inc,bootstrap.inc}` | Legacy source marker validation, the cached shared Cargo environment and compiler, per-binding type-checked slots, and the child loader that reads requests from stdin. |
| `src/runner.rs` | Scratch directories (and sweeping ones left by dead processes), the cache root, and cancellable bounded subprocess capture. |
| `src/notebook*.rs`, `src/syntax.rs` | Rust-aware delimiter parsing, line-style Markdown, executable-safe migrations and shared syntax helpers. |
| `src/lab/{extensions,theme}.rs` | Explicit extension registry and one-use consent, theme validation. |
| `lab_static/{lab.js,editor.mjs,render.mjs,menus.mjs}` | Browser interactions and Stop, textarea line editing, safe rendering/highlighting, resilient menu dismissal. |
| `extensions/`, `examples/extensions/` | Bundled Copilot manifest and an offline extension example. |
| `tests/`, `scripts/`, `bench/`, `.github/` | Behavior tests, install smoke, baseline measurements and contributor automation. |

Browser action → host/origin/token check (`server.rs`) → typed action → granted-path and revision validation under the short Lab lock → comment-cell planner → native session under its own lock → display or diagnostic. A long cell therefore holds only its session; the tree, other notebooks and Interrupt keep working.

The native path is the same for standalone Rust and registered Cargo dependencies: find or build the cached dependency environment (one build per toolchain and dependency set, guarded by a lock file) → compile the selected cell module → load and execute its narrow C entry in the worker → take inputs from owned, type-checked slots and store them back. Earlier body witnesses may be compiled for inference but are not invoked. Native storage and pointers stay in the worker. JSON encodes the app protocol only. Source edits invalidate dependent bindings without scheduling runs; explicit prerequisite and Run All commands choose broader execution.

Normal Rust cell with definitions → syntax split → stage a private declaration library → compile Run against its revision → publish on success. Other cells link the same library; no browser cell kind or execution replay is involved. [Inline declaration design](inline-declaration-design.md).

Extension action → enabled manifest → show exact input → one-use approval (under the Lab lock) → template or isolated-cwd subprocess (outside it) → returned suggestion. No automatic application of model output.

A cell edit records a bounded preimage under its in-session cell ID; moving the cell changes its position, not that ID. Saved-cell undo replaces only that body and validates the file revision again. Compile and runtime diagnostics travel through the cell-output response, so the browser doesn’t need to guess where to show them.

The editor routes keyboard and menu actions to the same cell-history endpoints. Pure textarea line edits live in `lab_static/editor.mjs`. Setup flows from the common Settings dialog to the extension registry and the manifest’s setup declaration, then returns status and any one-time verification code. The browser neither stores nor forwards provider credentials.
