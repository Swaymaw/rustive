# Workbench · Rust notebook v0.3

Run ordinary Rust in a browser notebook. Write `// %%` between statements in `fn main()`. No cell functions, hidden annotations or runtime imports in your notebook.

## Start

Install Rust 1.85+ with a native linker and Python 3.10+. From the extracted folder:

```sh
cargo build --locked
python3 serve.py examples/notebook.rs
```

Open **http://127.0.0.1:8765**. Run **Report**, open **Edit source**, change `let threshold = 20;` to `let threshold = 35;`, save, and run **Report** again. The counts change from three to two without reloading the measurements. Reuse is shown next to the run, and cached values are visible below their producing cells.

To open another file, stop the server with Ctrl+C and pass its path to `serve.py`. Use `--port 8766` if the default port is busy. The UI uses only the local server; it does not publish your notebook. Run trusted files only.

## Write cells

```rust
fn main() {
    // %% Load once
    let numbers = vec![4, 12, 30];

    // %% Tune
    let cutoff = 10;

    // %% Display
    let count = numbers.iter().filter(|&&x| x >= cutoff).count();
    println!("## Results\n\n**{count}** values pass.");
}
```

A title after `// %%` is optional. Add helpers and imports outside `main`. A normal Rust compiler can still build the file: `rustc --edition=2021 examples/notebook.rs -o examples/notebook`. To run that example directly, use `(cd examples && ./notebook)` so the input file is in its working directory.

**Browser output** has a Markdown-style view of stdout (headings, lists, bold, italic and code), separate stderr, compiler diagnostics with source locations when available, and previews of cached bindings. The source editor saves only on request and checks whether your file changed on disk first. Use **Reload source** after an external edit, **Invalidate** to refresh a loader whose input changed, or **Reset cache** to forget the session.

## Scope

Use owned, JSON-round-trippable values across cell borders, for example `String`, numbers, tuples and vectors. A borrow or open file handle can be used within a cell but can't be carried across the cache boundary. If you're modifying a cached value, use a new binding in the next cell instead of mutating the earlier cell's state. See [design.md](design.md) for the exact execution model and limitations.

The existing [v0.2 CLI](CLI-v0.2.md) remains available. The legacy terminal command for comment-separated files still uses prefix replay; the **browser** uses the inferred graph. This allows existing CLI scripts to keep their behavior.
