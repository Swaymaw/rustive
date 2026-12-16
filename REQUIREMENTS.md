# v0.2 acceptance criteria

| Requirement | How it is checked |
| --- | --- |
| Plain Rust remains the source format | Compile and execute the same notebook directly with rustc, with no runner import in the notebook. |
| Selecting cell 4 is graph-based | Run only the selected cell and transitive prerequisites; an unrelated cell that would panic is never called. |
| Upstream work is reused | Count file loads and remove the source file after the first execution. Later runs and parameter edits must still succeed. |
| Interactive experimentation | Set a typed JSON override, rerun, observe changed results, and show cached values without execution. Reject invalid overrides without throwing away the last valid value. |
| Scoped invalidation | Only a changed cell and its descendants are invalidated on a cell edit; external resources can be refreshed explicitly. |
| Native Rust type checks | Detect graph cycles, missing references and direct hidden calls; rustc rejects incompatible input/output types on an edge. |
| REPL recovers from failure | Keep healthy upstream values after a downstream panic. Display standard output, standard error, diagnostics and returned values separately. |
| No surprise upgrade | Continue to support comment-delimited v0.1 notebooks and document the difference in execution. |

Out of scope: arbitrary cross-cell Rust object lifetimes, cache persistence across process restarts, implicit dependencies on files or ambient state, automatic reactivity, inline HTML or a browser editor.
