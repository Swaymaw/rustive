# Inline declarations in normal Rust cells

## User workflow

No new buttons, code cell kinds, file syntax, kernel features, or manually maintained helper crate. Imports, declarations and ordinary statements all stay in the editor, in the original cells. The notebook still compiles as an ordinary Rust source file.

```rust
fn main() {
    // %% Define configuration
    use std::path::PathBuf;
    struct Config(PathBuf);
    impl Config {
        fn label(&self) -> String { self.0.display().to_string() }
    }

    // %% Create config
    let config = Config(PathBuf::from("data"));

    // %% Use config
    println!("{}", config.label());
}
```

For notebook runs, publish a declaration cell when explicitly run, not at file-open and not implicitly when a consumer runs. Re-running unchanged declarations can reuse the compiled definitions. Run All publishes declarations starting from the first cell, in visible order. Show source-mapped validation failures on the declaration cell; retain the last successful definitions. A relevant diagnostic should tell the user which declaration/producer to run, not to move code outside main. Nested block declarations retain Rust's local scope.

## Backend contract

The native worker remains one process and existing Cargo dependencies stay shared. Separate the outermost supported Rust items from executable statements with the Rust syntax tree, preserving byte/line offsets; never paste the original statements into the declarations crate. A private generated Rust library supplies one compiler identity for all cells using that revision. Nothing in the on-disk notebook is rewritten. Use unique names for each compiled revision and keep referenced libraries loaded for the lifetime of the worker. Existing typed downcasts remain: a new type revision never interprets the bytes of an old layout. Type-compatible values from std/Cargo can remain resident; values of a changed declaration revision need explicit recreation. Do not promise per-type dependency precision initially: a shared revision can change the identities of sibling notebook-defined types or an entire tuple.

First implementation scope: ordinary imports, structs, inherent and trait impls, and functions with no unsupported path/visibility or macro behavior. Preserve ordinary Rust errors rather than trying to reinterpret duplicate declarations or moves. The active declarations state is updated only after a candidate compiles. Statement runs never replay prior cells; the user retains explicit Run All / Run prerequisites controls. Test both mixed and declaration-only cells, first-use order, edit/remove/undo, invalid edit rollback, source-mapped diagnostics, conflicting names, unchanged source/std/Cargo notebooks, and browser coverage on the ordinary editor. Test actual toolchain/linker support on each advertised OS before release.

## Integration and boundaries

The Linux engine and browser tests exercise explicit publishing, normal cell editing, cross-cell type identity, compiler diagnostics, and explicit recreation after edits. The worker keeps the previous definition after compilation or execution failure. A file cursor in a separate cell advances instead of reopening; no replay or automatic kernel reset is performed. Old results can display a stale marker after a successful declaration revision even if their resident values still work.

One library represents all published declarations. An edit can give other notebook-defined types in the same library a new Rust type identity, even if their own source did not change. Each export has its own slot, so after a declaration edit a consumer that only needs a std or Cargo value from a producer can still read it; only values of notebook-defined types need recreating. Rerunning the producer recreates all of its exports. The first Run after a declaration edit has one additional Rust compilation; unchanged definitions are reused. Workers keep loaded libraries pinned and require an explicit kernel reset at the native module/revision limit.

Existing top-level imports remain visible in generated declarations. The generated library does not clone other notebook top-level values, types or helper functions: define those in a normal cell too, or use an ordinary Cargo dependency. Restricted visibility, cell-local module declarations and macro-generated inherent members are not part of this initial support. Position-sensitive macros and complex relative paths in generated declarations are not guaranteed to match standalone compilation. If you delete or move a declaration cell, rerun definitions from the changed position before using them. Run prerequisites follows value dependencies, not all import/definition names; run the defining cell explicitly or use Run All.

Linux was exercised locally; the macOS and Windows CI jobs are configured but were not run for this ZIP. No change to the Rust edition, notebook format, dependency features, or GPU execution is needed for this fix.
