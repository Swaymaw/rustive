# v0.3 design

## User-facing decisions

- **One artifact.** The saved `.rs` file is the notebook. `// %%` is an ordinary comment and the only delimiter. There is no generated code in the user's file, no companion notebook format, and no requirement to write functions for individual cells.
- **Select a cell, not a prefix.** The outline lists direct dependencies and the run status shows which cells actually ran or were reused. Edits are explicit: Save writes to disk; Run executes the saved source. Reload is safe for users who prefer editing in their own editor.
- **Separate output from code.** Stdout is rendered with a small text-only Markdown subset. Stderr and compiler diagnostics have their own panels, and the values used by later cells get an inspectable JSON preview. Text printed by Rust never becomes raw HTML; no Markdown link, image, or arbitrary HTML execution is supported.
- **Local execution.** The service binds to 127.0.0.1 and one selected file, with origin, host and per-session request checks. Python's standard library serves the UI and forwards commands to a long-lived Rust controller. The UI needs no CDN, third-party JavaScript, Python web packages or account. This is deliberately not a hosted runner and does not sandbox code. Do not expose it through a public proxy.

## Parsing and type inference

1. Parse the actual Rust file. Recognize standalone delimiter comments only in the gaps between complete, direct statements in one top-level `fn main()`. The parser ignores lookalikes in raw strings, nested block comments, macros and expressions. Statements before the first delimiter are the preamble.
2. Record the top-level `let` bindings, including destructuring. Resolve reads to the last earlier cell that introduced the name, respecting common Rust scopes and shadowing. Only a binding read by a later cell becomes a cached export of its producing cell. Macro token scanning is conservative; it handles format-string captures but is not a full Rust macro expander.
3. On a run, check that the exact saved snapshot type-checks as a standalone Rust file. Then generate one typed closure per cell in a private worker. Each closure contains the original statements, loads only the prior bindings it uses, and returns a tuple of its exported bindings. A generic cache-read function uses the producer closure's Rust return type as a type witness. That ties the consumer to the actual inferred type without invoking the producer or guessing types in the parser.
4. For a requested cell, run missing ancestors in source order and then run the requested cell. Already cached ancestors aren't executed. A successful worker returns values as JSON. State lives in a private temporary directory and is scoped to the server session. No native Rust objects are retained between worker processes.

A full notebook can be valid Rust while an extracted cell cannot be cached. In particular, cross-cell borrowed values, ownership that depends on shared live objects, and mutation of earlier bindings are not replayed as global state. Use an owned value or introduce a new binding instead. The tool reports the distinction between an original-code compiler error and a generated-wrapper/cache-boundary error. Code that depends on source-location macros, custom macro expansion, or unusual lexical effects can require refactoring. Put module-level helpers and imports outside main; relative modules/includes and external notebook Cargo crates aren't part of the single-file mode. Use direct `rustc` or normal Cargo for programs outside this subset.

## Invalidation and tradeoffs

Changing a cell's code, inferred inputs or exports clears its cached value and downstream values, not unrelated ancestors. Changing shared code or the number of cells clears the cache conservatively. Explicitly running a cell recomputes it and marks its descendants stale. Files read by Rust are not watched; invalidate the loader to pick up changes. Runtime side effects aren't rolled back. Failed runs do not create cache entries.

Snapshotting avoids the original I/O and compute, but a consumer still decodes its cached inputs. Results are capped at 64 MiB per cell, with a smaller display preview. The default cell timeout is 120 seconds; set `RNB_CELL_TIMEOUT_SECS` to change it. Terminal shutdown clears the session. The first run after a source edit recompiles the worker; unsupported code in an unrelated cell can prevent compilation even though that cell is not executed. A resident typed worker with shared-memory blobs would be a better fit for much larger datasets, but would make edits and cache compatibility substantially more complicated.

## Verification targets

- Same file compiles without notebook tooling.
- Markers inside literals, comments, nested scopes and multiline expressions do not split cells.
- Compiler-inferred tuples and vectors survive the boundary; lexical shadowing is respected.
- An edited report can run after the original input file has been removed; an unrelated cell is not run.
- Browser runs show clean rich output, values, diagnostic failures, explicit saving and cache state.
- Foreign origin/host/token requests do not start execution; the editor does not overwrite a source revision it didn't load.
