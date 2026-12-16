# v0.3 acceptance criteria

| Need | Expected test |
|---|---|
| Ordinary Rust file | Native rustc compiles the same file; no notebook imports or cell functions. |
| Comment boundaries | Only standalone `// %%` comments between direct statements in main delimit cells. |
| Inferred outputs | Compiler inference, typed cache reads, destructuring, and binding shadowing stay correct. |
| Selective rerun | Delete original input after the first run and edit a threshold; the report still changes without the loader running. |
| Clear errors | Distinguish invalid Rust from legal Rust that cannot cross the value-cache boundary. |
| Browser UI | Open, run, see rich text and diagnostics, edit/save, reload, invalidate, and reset. |
| Local and deliberate | Select one file, bind to loopback, reject outside requests, avoid stale overwrites and raw HTML. |
| Preserve past workflows | v0.1 and v0.2 terminal tests still pass. |

See [design.md](design.md) for choices, constraints and scope.
