# Workbench Lab acceptance

## v0.10.3 acceptance

1. Write imports, structs, implementations and helpers in normal Rust cells, with no Setup UI, new markers, or manual helper package. Support cells mixing declarations and executable statements.
2. Running definitions publishes a shared native revision. Running or editing another cell must not replay the definition or any producer. Failing edits leave the last good definitions available.
3. Reject a typed read of an incompatible old value; explicitly recreate its producer. Preserve independent compatible values and the existing native worker. Keep source as normal Rust.
4. Exercise both the editor’s regular Run action and the engine, including mixed cells, edited methods, failure diagnostics and ordinary Cargo dependencies. Run the installation smoke using the included inline-declaration example.

## v0.10.2 acceptance

1. Every standalone notebook and registered Cargo kernel uses the same native session machinery in Lab and the CLI. Neither default construction nor a missing marker uses the retired JSON checkpoint engine. Kernel keys are canonical without a mode prefix; accept old prefixed keys and the old terminal flag when supplied.
2. Single-cell Run never executes a prerequisite. An explicit prerequisite run reuses ready producers and evaluates missing or stale ones. Run All is an explicit complete execution, stops at the first failure, and preserves prior successful outputs from that run.
3. Keep owned values in the native worker and use checked types when retrieving them. Source changes invalidate dependent values; restart discards the session. A mutation through a live binding is real and is not reversed by saving or undoing source.
4. Keep ordinary Rust source executable by its own Cargo project. The old GPU marker must fail with guidance to configure the project's own Cargo dependency and Rust device constructor, not a CPU fallback.
5. Verify the native-only runtime, Lab API and browser, and package install without treating Linux CPU checks as proof of GPU or other platform support. Install browser test dependencies and Chromium before launching tests. Report a reproducible benchmark with cold, warm and edited-cell timing separated.

## Historical v0.10.1 native Rust acceptance

1. Store owned values in a dedicated notebook worker. Compile user Rust against the registered, shared dependency build without an operation allowlist, Candle-specific Workbench features, or serialization of native values.
2. A selected run never executes producers implicitly. Editing a producer marks dependents stale. Explicit prerequisite execution is separate and reuses current inputs; restart discards the live session.
3. Keep the existing JSON snapshot kernel selectable. Any generated C ABI entry remains private to the worker, and retrieving a native binding verifies its type.
4. Verify normal Rust dependency inputs, the Candle example as ordinary Cargo source, and state reuse under consumer edits. Document tested platforms and limitations without implying arbitrary cross-cell move, closure or lifetime support.

## Historical v0.10.0 additions

1. An explicit marker selects a notebook-local resident Candle session. Existing Cargo/checkpoint behavior remains unchanged for unmarked notebooks and the default build.
2. Run the matrix producer once, then repeatedly edit and run only the consumer. Verify numeric values and run counts, not just a shape or preview. Editing the producer must not cause hidden work or allow a stale result to pass as current. Explicitly rerunning the changed producer must change the first result from 20 to 32.
3. Unknown operations and unavailable backends must fail with useful diagnostics, not fall back to CPU, execute unrelated Rust, or replay prerequisites. Keep the first adapter surface narrow and avoid cross-cell aliasing or mutation.
4. Keep tensor storage under the selected device and across consumer edits. Only preview values and state metadata may leave Lab. Reset or device change must discard prior live bindings.
5. Preserve normal Cargo compatibility for the example source, include an accessible architecture diagram, and separate tested CPU behavior from GPU hardware acceptance requirements.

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
