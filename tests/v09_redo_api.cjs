"use strict";
const test = require("node:test"), assert = require("node:assert/strict");
const fs = require("node:fs"), os = require("node:os"), path = require("node:path");
const {boot} = require("./lab_support.cjs");

function values(state) {
  return state.cells.map(({id, undo, redo}) => [id, undo, redo]);
}

async function notebook(t, source) {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "workbench-redo-"));
  const file = path.join(tmp, "redo.rs");
  fs.writeFileSync(file, source);
  const lab = await boot(["--state-dir", path.join(tmp, "registry"), "--root", tmp], tmp);
  // Shutdown must precede scratch cleanup, including on Windows.
  t.after(async () => {
    await lab.close();
    fs.rmSync(tmp, {recursive: true, force: true});
  });
  const root = (await lab.api("start")).entries[0].path;
  const name = root + "/redo.rs";
  let state = await lab.api("open", {path: name});
  const request = (action, extra = {}) => lab.api(action, {
    path: name, kernel: state.kernel, revision: state.revision, ...extra,
  });
  async function apply(action, extra) {
    state = await request(action, extra);
    assert.equal(state.ok, true, JSON.stringify(state));
    return state;
  }
  return {file, apply, request, state};
}

test("redo follows a moved and reopened cell, even with duplicate labels; branches clear only their own redo", async t => {
  const {apply, request, file, state: initial} = await notebook(t,
    'fn main() {\n// %% Same\nprintln!("a0");\n// %% Same\nprintln!("b0");\n}\n');
  const [a, b] = initial.cells.map(cell => cell.id);
  assert.deepEqual(values(initial), [[a, false, false], [b, false, false]]);
  await assert.rejects(request("redo_cell", {cell: 1}), /No saved edit.*redo/);
  await apply("save_cell", {cell: 1, source: 'println!("a1");'});
  await apply("save_cell", {cell: 1, source: 'println!("a2");'});
  await apply("save_cell", {cell: 2, source: 'println!("b1");'});
  await apply("undo_cell", {cell: 1});
  let state = await apply("undo_cell", {cell: 1});
  assert.deepEqual(values(state), [[a, false, true], [b, true, false]]);
  state = await apply("save_cell", {cell: 2, source: 'println!("b2");'});
  assert.deepEqual(values(state), [[a, false, true], [b, true, false]]);
  await apply("move_cell", {cell: 2, direction: "up"});
  state = await apply("open");
  assert.deepEqual(values(state), [[b, true, false], [a, false, true]]);
  state = await apply("redo_cell", {cell: 2});
  assert.match(state.cells[1].code, /a1/);
  assert.deepEqual(values(state), [[b, true, false], [a, true, true]]);
  state = await apply("redo_cell", {cell: 2});
  assert.match(state.cells[1].code, /a2/);
  assert.match(state.cells[0].code, /b2/);
  assert.deepEqual(values(state), [[b, true, false], [a, true, false]]);

  await apply("undo_cell", {cell: 1});
  await apply("undo_cell", {cell: 2});
  state = await apply("save_cell", {cell: 2, source: 'println!("a1");'});
  assert.deepEqual(values(state), [[b, true, true], [a, true, true]], "no-op save leaves redo intact");
  state = await apply("save_cell", {cell: 2, source: 'println!("a branch");'});
  assert.deepEqual(values(state), [[b, true, true], [a, true, false]]);

  fs.writeFileSync(file, state.source.replace("a branch", "external"));
  await assert.rejects(request("redo_cell", {cell: 1}), /Source changed on disk/);
  assert.match(fs.readFileSync(file, "utf8"), /external/);
  state = await apply("open");
  assert.deepEqual(state.cells.map(cell => [cell.undo, cell.redo]), [[false, false], [false, false]]);
  await assert.rejects(request("redo_cell", {cell: 1}), /No saved edit.*redo/);
});

test("Markdown redo round-trips the saved content and preserves CRLF", async t => {
  const {apply, file} = await notebook(t,
    "fn main() {\r\n    // %% [md] Same\r\n    // Original\r\n    // %% Same\r\n    println!(\"rust untouched\");\r\n}\r\n");
  await apply("save_markdown", {cell: 1, source: "# Edited 🌲\n\n`hello`"});
  let state = await apply("undo_cell", {cell: 1});
  assert.equal(state.cells[0].markdown, "Original");
  assert.equal(state.cells[0].redo, true);
  state = await apply("redo_cell", {cell: 1});
  assert.equal(state.cells[0].markdown, "# Edited 🌲\n\n`hello`");
  assert.equal(state.cells[0].undo, true);
  assert.equal(state.cells[0].redo, false);
  assert.match(state.cells[1].code, /rust untouched/);
  assert.doesNotMatch(fs.readFileSync(file, "utf8").replaceAll("\r\n", ""), /\n/);
});

test("appending after a compact final cell preserves its redo and marker boundaries", async t => {
  const {apply} = await notebook(t, 'fn main() {\n// %% Original\nprintln!("initial");}\n');
  await apply("save_cell", {cell: 1, source: 'println!("edited");'});
  let state = await apply("undo_cell", {cell: 1});
  assert.match(state.source, /"initial"\);}/);
  state = await apply("add_cell", {cell: 1, where: "below"});
  assert.equal(state.cells.length, 2);
  assert.equal(state.cells[0].redo, true);
  state = await apply("redo_cell", {cell: 1});
  assert.match(state.cells[0].code, /"edited"/);
  state = await apply("undo_cell", {cell: 1});
  assert.match(state.source, /"initial"\);\n\s*\/\/ %% New cell/);
  assert.equal(state.cells.length, 2);
  assert.equal(state.cells[0].redo, true);
});
