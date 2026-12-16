# Code map and request flow

[![Architecture and lifecycle of native Rust bindings](docs/native-rust.svg)](docs/native-rust.md)

| Location | Role |
|---|---|
| `src/main.rs` | Installed binary dispatches Lab, the terminal frontend and the test engine protocol. |
| `src/lab/mod.rs` | Local HTTP, origin/token validation, revision checks, kernel routing and browser asset delivery. |
| `src/lab/{paths,files,picker,history}.rs` | Workspace grants, native Delete and legacy restore, local browse/discovery, and source undo. |
| `src/auto/{plan,neighbors,kernel}.rs` | Infer dependencies, link file-backed modules and produce scratch Cargo builds. |
| `src/auto/{native_plan,native_session}.rs` | Native Rust module generation, input freshness, and runtime ownership. |
| `src/native/{mod.rs,worker.rs,environment.inc,bootstrap.inc}` | Mode marker, shared Cargo environment and compiler, type-checked slots, and child dynamic loader. |
| `src/notebook*.rs` | Rust-aware delimiter parsing, line-style Markdown and executable-safe migrations. |
| `src/lab/{extensions,theme}.rs` | Explicit extension registry and one-use consent, theme validation. |
| `lab_static/{lab.js,render.mjs,menus.mjs}` | Browser interactions, safe rendering/highlighting, resilient menu dismissal. |
| `extensions/`, `examples/extensions/` | Bundled Copilot manifest and an offline extension example. |
| `tests/`, `scripts/`, `bench/`, `.github/` | Behavior tests, install smoke, baseline measurements and contributor automation. |

Browser action → host/origin/session check → granted-path and revision validation → comment-cell planner → selected engine → display or diagnostic.

- **Standard Cargo path:** build the required Rust slice, read or write compatible checkpoints, and map execution output to source cells.
- **Native Rust path:** project one private Cargo environment per notebook → generate and compile the selected Rust cell module → load and execute its narrow C entry in the child → read owned bindings through type-checked slots and return display or diagnostics. Earlier body witnesses may be compiled for type inference but are not invoked. Raw pointers and native storage stay inside the child. Edits invalidate dependent results but schedule no runs.

Extension action → enabled manifest → show exact input → one-use approval → template or isolated-cwd subprocess → returned suggestion. No automatic application of model output.

A cell edit records a bounded preimage under its in-session cell ID; moving the cell changes its position, not that ID. Saved-cell undo replaces only that body and validates the file revision again. Compile and runtime diagnostics travel through the cell-output response, so the browser doesn’t need to guess where to show them.

The editor routes keyboard and menu actions to the same cell-history endpoints. Pure textarea line edits live in `lab_static/editor.mjs`. Setup flows from the common Settings dialog to the extension registry and the manifest’s setup declaration, then returns status and any one-time verification code. The browser neither stores nor forwards provider credentials.
