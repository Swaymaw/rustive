"use strict";

const $ = (id) => document.getElementById(id);
const token = document.querySelector('meta[name="rnb-token"]').content;
let snapshot = null;
let busy = false;
let draftBase = "";
const number = (n) => String(n).padStart(2, "0");

function element(tag, klass, text) {
  const node = document.createElement(tag);
  if (klass) node.className = klass;
  if (text !== undefined) node.textContent = text;
  return node;
}
function button(text, klass, action) {
  const node = element("button", klass, text);
  node.addEventListener("click", action);
  node.disabled = busy;
  return node;
}
// Deliberately no HTML passthrough, links, images or scriptable attributes.
// Supports a small subset of Markdown using text nodes and fixed elements.
function inline(node, text) {
  const tokens = /(`[^`\n]+`|\*\*[^*\n]+\*\*|\*[^*\n]+\*)/g;
  let end = 0;
  for (const m of text.matchAll(tokens)) {
    node.append(document.createTextNode(text.slice(end, m.index)));
    if (m[0][0] === "`") node.append(element("code", "", m[0].slice(1,-1)));
    else if (m[0].startsWith("**")) node.append(element("strong", "", m[0].slice(2,-2)));
    else node.append(element("em", "", m[0].slice(1,-1)));
    end = m.index + m[0].length;
  }
  node.append(document.createTextNode(text.slice(end)));
}
function rich(text) {
  const node = element("div", "rich");
  const clean = text.replace(/\x1b\[[0-?]*[ -/]*[@-~]/g, "").replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/g,"");
  let fence = null, list = null, paragraph = [];
  const flush = () => {
    if (!paragraph.length) return;
    const p = element("p");
    inline(p, paragraph.join("\n"));
    node.append(p);
    paragraph = [];
  };
  for (const line of clean.split("\n")) {
    if (line.startsWith("```")) {
      flush(); list = null;
      if (fence === null) fence = [];
      else { node.append(element("pre", "", fence.join("\n"))); fence = null; }
      continue;
    }
    if (fence !== null) { fence.push(line); continue; }
    const head = line.match(/^(#{1,6})\s+(.+)$/);
    const item = line.match(/^\s*([-*]|\d+\.)\s+(.+)$/);
    if (head) {
      flush(); list = null;
      const h = element("h" + Math.min(5, head[1].length + 2));
      inline(h, head[2]); node.append(h);
    } else if (item) {
      flush();
      const tag = item[1].endsWith(".") ? "OL" : "UL";
      if (list?.tagName !== tag) { list = element(tag.toLowerCase()); node.append(list); }
      const li = element("li"); inline(li, item[2]); list.append(li);
    } else if (!line.trim()) { flush(); list = null; }
    else { list = null; paragraph.push(line); }
  }
  flush();
  if (fence !== null) node.append(element("pre", "", fence.join("\n")));
  return node;
}
function result(heading, content, type, formatted=false) {
  const box = element("div", "output " + type);
  box.append(element("div", "output-label", heading));
  box.append(formatted ? rich(content) : element("pre", "", content));
  return box;
}
function render(state) {
  $("title").textContent = state.name || "Notebook";
  $("diagnostics").hidden = !state.diagnostics;
  $("diagnostics").open = Boolean(state.error);
  $("diagnostic-text").textContent = state.diagnostics || "";
  $("outline").replaceChildren();
  $("cells").replaceChildren();
  const byNumber = new Map((state.cells || []).map(c => [c.number, c]));
  for (const cell of state.cells || []) {
    const status = cell.output?.error ? "failed" : cell.cached ? "cached" : "idle";
    const anchor = element("a");
    anchor.href = "#cell-" + cell.number;
    anchor.append(element("span", "", number(cell.number)), element("b", "", cell.label), element("i", "dot "+status));
    $("outline").append(anchor);
    const card = element("article", "card");
    card.id = "cell-" + cell.number;
    const head = element("div", "card-head"), title = element("div", "cell-title"), actions = element("div","actions");
    title.append(element("span", "number", number(cell.number)), element("h2", "", cell.label));
    actions.append(element("span", "chip "+status, {failed:"Failed",cached:"Cached",idle:"Ready"}[status]));
    if (cell.cached) actions.append(button("Invalidate", "quiet", () => invoke("invalidate", cell.number)));
    const run = button("▶ Run", "primary", () => invoke("run", cell.number));
    run.setAttribute("aria-label", "Run " + cell.label);
    actions.append(run);
    head.append(title, actions); card.append(head);
    const deps = cell.deps.map(i => byNumber.get(i)?.label || number(i));
    card.append(element("p", "meta", "Line " + cell.line + "  ·  " + (deps.length ? "Uses " + deps.join(", ") : "No dependencies")
      + (cell.exports.length ? "  ·  Stores " + cell.exports.join(", ") : "")));
    const code = element("pre", "source-code");
    const body = cell.code.replace(/^\s*\/\/ %%[^\n]*(?:\n|$)/,"").replace(/\s+$/,"");
    const common = Math.min(...body.split("\n").filter(l => l.trim()).map(l => l.match(/^\s*/)[0].length));
    code.textContent = Number.isFinite(common) ? body.split("\n").map(l => l.slice(common)).join("\n") : "(empty cell)";
    card.append(code);
    const outputs = element("div", "results");
    if (cell.output?.stdout) outputs.append(result("OUTPUT", cell.output.stdout, "stdout", true));
    if (cell.output?.stderr) outputs.append(result("STDERR", cell.output.stderr, "stderr"));
    if (cell.output?.error) outputs.append(result("EXECUTION ERROR", cell.output.error, "stderr"));
    if (cell.values) outputs.append(result("CACHED VALUES", JSON.stringify(cell.values, null, 2), "values"));
    if (outputs.childElementCount) card.append(outputs);
    $("cells").append(card);
  }
}
function dirty() { return !$("editor").hidden && $("source").value !== draftBase; }
function setBusy(value) {
  busy = value;
  document.querySelectorAll("button").forEach(b => { b.disabled = value; });
  $("source").readOnly = value;
}
function showError(text) {
  $("error").hidden = !text;
  $("error").textContent = text || "";
}
function useSource(state) {
  $("source").value = state.source || "";
  draftBase = $("source").value;
}
async function invoke(action, cell) {
  if (busy) return;
  if (action === "state" && dirty() && !window.confirm("Discard unsaved source edits?")) return;
  if (action === "reset" && !window.confirm("Clear cached values and output for this session?")) return;
  if (action === "run" && dirty()) { showError("Save your source edits before running a cell."); return; }
  setBusy(true); showError("");
  $("status").textContent = action === "run" ? "Checking Rust and running cell " + number(cell) + "…" : "Reading the notebook…";
  try {
    const body = {action, revision:snapshot?.revision, cell};
    if (action === "save") body.source = $("source").value;
    const response = await fetch("/api", {method:"POST", headers:{"Content-Type":"application/json","X-Rnb-Token":token}, body:JSON.stringify(body)});
    const state = await response.json();
    if (!response.ok) throw new Error(state.error || "Notebook request failed.");
    snapshot = state;
    if (action === "state" || action === "save") useSource(state);
    render(state);
    if (!state.ok) { showError(state.error); $("status").textContent = "Notebook needs attention."; return; }
    if (state.activity?.length) {
      $("status").textContent = state.activity.map(a => ({ran:"Ran ",reused:"Reused ",failed:"Failed "}[a.status] + number(a.cell))).join("  ·  ");
    } else if (action === "save") $("status").textContent = "Saved to disk.";
    else if (action === "reset") $("status").textContent = "Session cache cleared.";
    else if (action === "invalidate") $("status").textContent = "Invalidated cell " + number(cell) + " and its dependents.";
    else $("status").textContent = (state.cells?.length || 0) + " cells  ·  " + (state.cells?.filter(c=>c.cached).length || 0) + " cached";
  } catch (error) {
    showError(error.message); $("status").textContent = "Notebook needs attention.";
  } finally {
    setBusy(false);
  }
}
$("reload").addEventListener("click", () => invoke("state"));
$("reset").addEventListener("click", () => invoke("reset"));
$("save").addEventListener("click", () => invoke("save"));
$("edit").addEventListener("click", () => {
  $("editor").hidden = false; $("edit").setAttribute("aria-expanded", "true"); $("source").focus();
});
$("close").addEventListener("click", () => {
  if (dirty() && !window.confirm("Discard unsaved source edits?")) return;
  if (snapshot) useSource(snapshot);
  $("editor").hidden = true; $("edit").setAttribute("aria-expanded", "false"); $("edit").focus();
});
$("source").addEventListener("keydown", (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key === "s") { e.preventDefault(); invoke("save"); }
});
invoke("state");
