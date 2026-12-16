# Code map and request flow

[![Architecture and lifecycle of native Rust bindings](docs/native-rust.svg)](docs/native-rust.md)

| Location | Role |
|---|---|
| `src/main.rs` | Installed binary dispatches Lab, the terminal frontend and the test engine protocol. |
| `src/lab/mod.rs` | Local HTTP, origin/token validation, revision checks, kernel routing and browser asset delivery. |
| `src/lab/{paths,files,picker,history}.rs` | Workspace grants, native Delete and legacy restore, local browse/discovery, and source undo. |
| `src/auto/{plan,neighbors,kernel,declarations}.rs` | Infer dependencies, split inline declarations, link modules and project Cargo kernels. |
| `src/auto/{native_plan,native_session}.rs` | Native Rust module generation, input freshness, and runtime ownership. |
| `src/native/{mod.rs,worker.rs,environment.inc,bootstrap.inc}` | Legacy source marker validation, shared Cargo environment and compiler, type-checked slots, and child dynamic loader. |
| `src/notebook*.rs` | Rust-aware delimiter parsing, line-style Markdown and executable-safe migrations. |
| `src/lab/{extensions,theme}.rs` | Explicit extension registry and one-use consent, theme validation. |
| `lab_static/{lab.js,render.mjs,menus.mjs}` | Browser interactions, safe rendering/highlighting, resilient menu dismissal. |
| `extensions/`, `examples/extensions/` | Bundled Copilot manifest and an offline extension example. |
| `tests/`, `scripts/`, `bench/`, `.github/` | Behavior tests, install smoke, baseline measurements and contributor automation. |

Browser action → host/origin/session check → granted-path and revision validation → comment-cell planner → native session → display or diagnostic.

The native path is the same for standalone Rust and registered Cargo dependencies: build one private dependency environment → compile the selected cell module → load and execute its narrow C entry in the worker → read owned, type-checked slots. Earlier body witnesses may be compiled for inference but are not invoked. Native storage and pointers stay in the worker. JSON encodes the app protocol only. Source edits invalidate dependent bindings without scheduling runs; explicit prerequisite and Run All commands choose broader execution.

Normal Rust cell with definitions → syntax split → stage a private declaration library → compile Run against its revision → publish on success. Other cells link the same library; no browser cell kind or execution replay is involved. [Inline declaration design](docs/inline-declaration-design.md).

Extension action → enabled manifest → show exact input → one-use approval → template or isolated-cwd subprocess → returned suggestion. No automatic application of model output.

A cell edit records a bounded preimage under its in-session cell ID; moving the cell changes its position, not that ID. Saved-cell undo replaces only that body and validates the file revision again. Compile and runtime diagnostics travel through the cell-output response, so the browser doesn’t need to guess where to show them.

The editor routes keyboard and menu actions to the same cell-history endpoints. Pure textarea line edits live in `lab_static/editor.mjs`. Setup flows from the common Settings dialog to the extension registry and the manifest’s setup declaration, then returns status and any one-time verification code. The browser neither stores nor forwards provider credentials.
