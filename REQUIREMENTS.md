# Workbench Lab v0.5 acceptance criteria

| Feature | Acceptance check |
|---|---|
| Rust-only runtime | Run `rnb lab` from an empty working directory; built-in UI and API start without Python, Node, or a frontend build. |
| Independent path registry | Register an absolute notebook file, an unrelated folder, and Cargo.toml files elsewhere; reopen them after server restart. Opening a single file does not grant sibling access. |
| Real kernels | One notebook runs under two separately registered manifests and produces different results. Rerun with cached ancestors, and keep v0.4 stale-result behavior. |
| Rust editing | Render Rust tokens in both read-only and inline editor surfaces. Run actual rustfmt for a draft and a whole notebook; draft formatting does not write until saved. |
| Cells | Add an ordinary comment-delimited cell and delete one with confirmation; source changes are reversible in a text editor, revision-checked, and the resulting notebook still parses. |
| File operations | Create Rust, text and Markdown files and folders in registered folders; rename without overwriting, move unwanted entries to recoverable Trash, and restore without overwriting a replacement. Refuse traversal, symlinks and edits outside granted paths. |
| Optional text editing | `--text-edit` enables revision-checked editing for `.txt` and `.md` files without an extra dependency. Without it these files are read-only. |
| Theme | Settings edit validated fonts, sizes and colors. Save as `theme.json` and restore on restart. Bad values are rejected without corrupting the saved theme. |
| Regression and notes | Existing Rust cell engine and Cargo checks still pass. Browser integration exercises the new workflows. `plans.md` describes possible upgrades separately from shipped behavior. |
