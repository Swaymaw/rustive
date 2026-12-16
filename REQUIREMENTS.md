# Workbench Lab acceptance

## v0.9 additions

- **Cell redo:** Cmd/Ctrl+Shift+Z and the cell menu redo within the same cell. Unsaved history is local to the draft; saved history survives reopening/reordering in the same session and rejects external changes. New edits clear only that cell’s redo. Standard line-editing actions have README shortcuts.
- **Extension-owned setup:** An extension can declare a managed install and sign-in protocol. Workbench provides one reusable Settings flow with consent, status, optional verification link/code, cancellation and activation. Install and sign-in never send a cell, ask for a password/token, or run at startup.
- **Managed Copilot:** Fetch and verify the pinned official native helper on supported hosts. Launch documented device sign-in directly from Lab, require the provider’s secure credential store, and leave account approval to GitHub. Notebook prompts still require their own review.
- **Roadmap:** Record cross-cell mutation semantics, extension lifecycle and test gaps, editor accessibility and performance follow-up.

## Retained v0.8 behavior

1. **Run and continue.** Shift-clicking Run executes the selected Rust cell, then creates and focuses a new Rust cell directly below it. Shift+Enter runs and advances to the existing next cell, or appends and focuses a fresh cell at the end. Markdown saves and renders without code execution. A failed run never creates a cell.
2. **Undo where you are editing.** Each cell has an independent, bounded history of saved changes that follows it when reordered and survives focus changes, saves, runs and reopening during the same Lab session. Undo in an editor reverts unsaved input first; the cell menu explicitly undoes the last saved edit to that cell. Never overwrite an external revision. Keep notebook-level Undo separate for layout actions.
3. **Isolate failures.** Running a cell compiles it and its inferred dependencies, plus shared code; unrelated cells, including ones with recoverable syntax errors, must not block it. The cell that fails to compile or run displays its own error, using original notebook lines. Run All stops at the first failure and keeps prior results. A whole-file check outside Lab remains useful for standalone Rust compatibility.
4. **New file shortcut.** A delivered Cmd/Ctrl+N opens a name-only prompt; support Cmd/Ctrl+Alt+N when browser chrome consumes the primary shortcut and provide a Files toolbar button. Use the active file’s parent if granted, otherwise a registered root. Never overwrite an existing file.
5. **Copilot.** Use the same opt-in extension path. Offer selected Rust source and helpful scoped dependency context, review the exact prompt before forwarding, and never apply a suggestion automatically. Test with a mocked CLI; no credentials in tests.
6. **Release handoff.** Include Apache-2.0 license text and Cargo SPDX metadata. Verify tests, standalone installation, source archive and dependency license inventory. Flag checks that need hosted CI or a real provider. Do not publish or push.
