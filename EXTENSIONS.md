# Workbench extension manifest v1

Extensions contribute named cell actions. This is deliberately smaller than a browser plug-in or MCP host: no DOM execution, source mutation, hidden notebook reads, UI injection, background callbacks or automatic provider calls.

## Install an extension locally

1. Create a directory, for example `~/.config/workbench-lab/extensions/my-tool`.
2. Put `lab-extension.json` inside it. Launch Lab with `--extensions-dir ~/.config/workbench-lab/extensions`. Repeat the flag for another trusted root. Lab never searches an opened notebook directory for extensions.
3. Enable the extension in **Settings**. The boolean is persisted under `extensions.<id>` in `theme.json`; enablement does not send anything.
4. From a cell menu select the action, edit the excerpt, and **Review prompt**. The returned approval is single-use and expires after five minutes. The output is rendered as text and can be copied manually.

## Manifest

```json
{
  "version": 1,
  "id": "notes",
  "name": "Notes",
  "description": "Show a local note from the selected cell.",
  "runner": {"kind": "template", "template": "## Note\n\n{{input}}"}
}
```

The offline [outline example](examples/extensions/outline/lab-extension.json) also shows how to contribute an action without any executable. Template variables are `{{input}}` and `{{question}}`. For a process-based action, the declared program must be a file within that extension's own folder:

```json
{"kind":"command","program":"my-helper","args":["--input","{input}","--question","{question}"]}
```

Place an executable there (or use a native `.exe` on Windows). Arguments are passed directly, not through a shell. Whole-argument slots are `{input}`, `{question}` and `{prompt}`; the process's stdout is its UTF-8 response. Lab applies bounded input/output and runtime limits. The process starts in a private empty working directory with a limited environment. **It is not sandboxed** and runs with the local account's OS permissions. Install command extensions only when their authors and binaries are trusted. A process may itself use the network; its manifest should disclose that.

## GitHub Copilot

The [bundled manifest](extensions/copilot.json) uses the exact same registry, preview dialog, ticket and process runner. Install the official [GitHub Copilot CLI](https://docs.github.com/en/copilot/how-tos/copilot-cli/install-copilot-cli) separately and sign in there before enabling the switch. Open the action from a Rust cell's menu. By default, the editable excerpt contains the selected cell (including its unsaved draft) and the labels and imported bindings of its direct upstream cells from the last saved source. **Add direct dependency source** appends their saved source to the excerpt and invalidates any previous review. Indirect dependencies, unrelated cells, files, caches and outputs are not automatically included. Edit or redact the excerpt before reviewing. Suggestions target the selected cell body and are never applied automatically.

Lab passes the exact reviewed prompt to the local CLI. It escapes literal at signs in the context and question so the CLI cannot interpret them as inline file attachments. It requests prompt-only operation with [CLI tool restrictions](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference); Lab grants no shell, read, write or URL permissions, and disables built-in MCP servers and computer use for that run. This is not an OS sandbox: trust the CLI and its user-level configuration. No account tokens are requested in the browser or inherited from the Lab environment. Provider CLI versions and policies can change; a rejected flag or auth error is reported instead of falling back to broader permissions. The contract is tested with a mock executable, not with a paid, authenticated account.

## Compatibility

Schema version, IDs and allowed fields are validated. Turn incompatible changes into a new manifest version. Start with a template, then add an executable only if needed. Use synthetic fixtures and never request secrets or credential files in examples.
