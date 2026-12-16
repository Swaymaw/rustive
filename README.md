# rnb v0.2: run the cell, not the prefix

A terminal notebook for plain Rust files. v0.2 builds a dependency graph from ordinary `cell_*` functions, caches their returned values for the current REPL session, and runs only the target and its missing or invalidated prerequisites.

## Try it

Install Rust 1.85+ and a native linker, then run from the extracted project directory:

```sh
cargo run --locked -- examples/tune.rs
```

```text
rnb> run 4
[run] load
[stdout]
Loading dataset
[run] threshold
[run] count
[run] report
[value report] "3 measurements meet the threshold"
rnb> set threshold 35
[value threshold] 35
rnb> run 4
[reuse] load
[reuse] threshold
[run] count
[run] report
[value report] "2 measurements meet the threshold"
```

The second run does not call `cell_load` or reopen the original data file. Another `run 4` reuses all three inputs in the dependency chain and runs just `report`. Prefer the stable name `run report` if you reorder functions.

## Write a notebook

- A top-level function called `cell_load` defines the cell `load`. Cells are numbered in source order; **execution order comes from dependencies**, not line numbers.
- `fn cell_count(load: Vec<u32>, threshold: u32) -> usize` takes the cached return values of `cell_load` and `cell_threshold`. Parameter names refer to upstream cell IDs; parameter types must match the upstream Rust return types.
- Put normal standalone wiring in `fn main()`. The REPL never calls that original `main`. Use named inputs, not calls between cell bodies. Keep supporting shared functions as ordinary non-cell functions.
- Use concrete, owned JSON-compatible types: e.g. integers, finite floats, strings, vectors, tuples and maps with string keys. Return a tuple if you need multiple values. Temporary borrows *inside* a cell are normal Rust; references or live file handles cannot cross a cell boundary.
- Verify the example still runs without the REPL: `rustc examples/tune.rs -o examples/tune`, then `(cd examples && ./tune)`. The REPL executes relative file paths from the notebook's directory.

```text
cells                       List dependencies and cache status.
run CELL                    Refresh just CELL and its uncached ancestors.
set CELL JSON               Override a no-input cell, without running it.
show CELL                   Preview a cached value without executing.
invalidate CELL             Forget that cell and its descendants.
reset                       Clear all cached values and overrides.
help / quit                 Show commands / exit the session.
```

Overrides are validated against the Rust return type and do not edit the file. A successful override invalidates downstream values; invalid JSON or the wrong type leaves the old value intact. Explicitly running an overridden source cell replaces the override with the source result. Saving an edit invalidates the edited cell and its descendants; changing shared helpers or other shared source clears the cache conservatively. Changes to external data are not tracked: use `invalidate load` to reload the original file on the next run.

## What's retained

This version retains **JSON values, not live Rust objects**. Data is kept in the REPL process for the current session. Needed values are serialized across a worker-process boundary via private temporary files; downstream cells still deserialize their inputs. This avoids repeating a file load or expensive transform, but copying and decoding large datasets still costs time. Input and result blobs have a 64 MiB per-invocation limit. The cache does not survive `quit`. For interactive tuning, keep the REPL open rather than invoking a separate one-shot `rnb file.rs run CELL` each time.

The Rust compiler validates the generated worker, including all cell definitions, after a source edit. A broken unrelated cell can therefore block compilation, but unrelated cells are not executed. A cell's external effects are not rolled back on failure. Only run notebooks you trust: this is not a sandbox. The direct worker defaults to 120 seconds per execution (override with `RNB_CELL_TIMEOUT_SECS`); child-process trees are not isolated. Notebook Cargo dependencies, automatic run-on-edit and arbitrary persistent Rust objects are not supported. The worker uses Cargo offline with the same local crate cache used to build the runner.

v0.1 `// %%` notebooks still work in their original prefix-replay mode. To opt into the graph, split the shared values into `cell_*` functions and pass them explicitly. See [requirements](REQUIREMENTS.md) and [verification](VERIFICATION.md).
