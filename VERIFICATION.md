# v0.2 verification

Tested on Debian Linux x86-64 with Rust/Cargo 1.85.1. The ZIP contains source, sample data and tests; no prebuilt binaries.

- `cargo test --locked`: 16 tests passed (4 legacy parser, 7 legacy CLI, 5 DAG).
- `cargo fmt --all --check`: passed.
- `python3 tests/terminal_smoke.py` after building: passed (ANSI and NO_COLOR on a pseudo-terminal).
- Standalone and REPL paths both ran against the same Rust source.
- The DAG regression test loaded the data once, deleted the source file, changed the threshold via both `set` and a Rust source edit, and continued to calculate new results. The load counter advanced again only after explicit invalidation and restoration of the input file.
- Other checks include a shared ancestor in a diamond dependency, forward references, missing/cyclic/duplicate/hidden dependencies, mismatched Rust edge types, invalid JSON overrides, reset, downstream panic recovery and preservation of upstream cache.

No macOS or Windows runtime verification; no performance benchmark for large JSON payloads.
