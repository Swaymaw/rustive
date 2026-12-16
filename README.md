# rnb: plain Rust, notebook-style

A small Rust REPL for **trusted, single-file** notebooks. The notebook is an ordinary .rs file. No notebook runtime, annotation macros, or imports are needed in that file. See [requirements](REQUIREMENTS.md) and [verification](VERIFICATION.md).

## Try it

Install Rust 1.85 or newer and a native linker. From this directory:

```sh
cargo run --locked -- examples/basics.rs
```

At the prompt:

```text
rnb> cells
rnb> run 2
[stdout]
value=4
[stderr]
n=2
rnb> quit
```

Or use `cargo run --locked -- examples/basics.rs run 2` for separate stdout/stderr streams, without REPL headings. The same source compiles directly: `rustc examples/basics.rs -o basics`. Running that binary also prints `later`, from cell 3.

## Write cells

Inside a top-level `fn main()`, place a standalone `// %%` comment (optionally followed by a space and title) between complete statements. Code before the first delimiter becomes a preamble if it contains statements. Items outside main remain available in every run. Rich text in v0.1 means styled terminal sections for stdout, stderr and compiler diagnostics, not HTML or images. Disable ANSI colors with `NO_COLOR=1`.

## What one run does

The [syn parser](https://docs.rs/syn/2.0.117/syn/) finds the spans of direct statements in main. The runner looks for delimiters only between those spans, then blanks later main-body bytes without removing line breaks. It writes that prefix to a temporary file, invokes native rustc (edition 2021), remaps the scratch filename in diagnostics and runs the executable with the notebook directory as its working directory. The original source is never overwritten. Edit it in another terminal or editor and use `run N` again.

**This is prefix replay, not a persistent kernel.** Earlier cells print, write files and perform their other side effects again on each run. Rust also type-checks that shorter program in isolation. For example, `let mut xs = Vec::new();` may need `let mut xs: Vec<u8> = Vec::new();` if a later cell first establishes the type. Full-file syntax must parse before cells can be located; type errors after the selected cell generally do not stop a valid prefix. Compiler debug information/builds are not cached.

This does **not** sandbox Rust. Only run code you trust. Child stdin is closed, a directly running program is stopped after five seconds, and output is truncated per stream. The limit does not contain descendants or prevent other side effects. Relative `mod foo;`, `include!`, or Cargo dependencies inside notebooks, interactive stdin, persistent state, and automatic reactivity are not supported. Other platforms have not been tested.
