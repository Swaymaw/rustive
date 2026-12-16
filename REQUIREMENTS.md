# Rust notebook v0.1 requirements

1. The source of truth is one ordinary UTF-8 .rs file, independently compilable with rustc. The runner must not edit it or require macros/imports.
2. Standalone `// %% optional title` comments can delimit cells between complete, direct statements of a single top-level `fn main`. Ignore lookalikes inside strings, block comments, multiline expressions, nested blocks and macros.
3. A terminal REPL can list and run cells. Re-read the file on each command so editing and rerunning needs no restart.
4. Running cell N compiles and runs cells 1 through N as one program, including any implicit preamble. Preserve helpers outside main, borrow/move/shadowing semantics, and source line numbers. Do not run later cells to resolve inference.
5. Distinguish stdout, stderr and compiler diagnostics as readable, optionally colored terminal text. Preserve the session after failures and time out a stuck direct child.
6. Verify the same sample via plain rustc and through the CLI; prove that later cells do not execute. Test scope, lexical boundaries, Unicode, inference, compiler diagnostics, reload and panic recovery.

Not part of this version: a persistent VM, automatic dependency tracking, external notebook crates or relative includes/modules, HTML/images, expression injection, or execution of untrusted Rust.
