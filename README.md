# Workbench Lab v0.5

A local browser workspace for ordinary Rust notebooks. The application server and cell engine are Rust; HTML, CSS and JavaScript ship inside the executable. There is no Python or Node runtime requirement.

## Run

With Rust 1.85+ and a native linker:

```sh
cargo build --locked
./target/debug/rnb lab
```

Open **http://127.0.0.1:8765**. Use **Open Path** to open an absolute path to a Rust file or register a folder. Register **Cargo.toml** separately from the **⋯** menu; the manifest can be in a completely different project. Registration and `theme.json` are saved under `$XDG_CONFIG_HOME/workbench-lab` (or `~/.config/workbench-lab`). Use `--state-dir PATH` or `RNB_HOME` to choose another location.

Try the included demo with registrations preloaded:

```sh
./target/debug/rnb lab --root examples/lab/notebooks \
  --kernel examples/lab/kernels/low/Cargo.toml \
  --kernel examples/lab/kernels/high/Cargo.toml --text-edit
```

Open **measurements.rs**. Run **Report** with each kernel: **low** produces 3 matches and **high** produces 1. A kernel is a build context for a normal Rust program, not a permanently live Rust interpreter. Rust cells still use `// %%`, and unchanged prerequisite results are reused.

## Editing

- Click the highlighted source to edit a cell. Use **rustfmt** to format that draft without saving, **Save** to write, or **Ctrl/⌘+Enter** to save and run. Use **Format notebook** in the workspace menu for the saved file. Install the formatter if necessary: `rustup component add rustfmt`.
- **＋ Cell** appends a new cell. The cell's **⋯** menu can add below or delete. A `*` means the displayed result is stale. Running the loader again refreshes external inputs.
- Folder **⋯** menus create files or folders. File/folder **⋯** menus rename or move to recoverable **Trash**. To restore, open **⋯ → Trash**. File management requires a registered **folder**, not a grant to a single file. Lab never permanently deletes files through the UI.
- Optional `--text-edit` permits editing `.txt` and `.md` with no extra runtime dependency. Otherwise they are read-only. Markdown previews render plain text, headings, lists, emphasis and code without executing HTML.
- **⚙ Settings** edits the persisted theme: colors, fonts, font sizes, line height, sidebar width and corner radius. The included `theme.json` is the default; settings save a user copy in the state directory.

Lab binds to the loopback address only. You can register paths anywhere your account permits, but directories are not served until registered explicitly. **Run only notebooks and Cargo projects you trust.** Lab is not a sandbox or remote service. Cargo kernels build offline using the local Cargo cache. If deps are missing, fetch them for your project first.

See [REQUIREMENTS.md](REQUIREMENTS.md), [design.md](design.md), [plans.md](plans.md) and [VERIFICATION.md](VERIFICATION.md).
