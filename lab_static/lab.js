"use strict";
const $ = id => document.getElementById(id);
const number = n => String(n).padStart(2,"0");
const token = document.querySelector('meta[name="rnb-token"]').content;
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
const tabs = new Map();
let active = null;
let kernels = [];
let busy = false;
let draft = null;

const current = () => tabs.get(active);
const status = text => { $("status").textContent = text; };
function error(text) {
  $("error").hidden = !text;
  $("error").textContent = text || "";
}
async function api(action, payload={}) {
  const response = await fetch("/api", {method:"POST",headers:{"Content-Type":"application/json","X-Rnb-Token":token},
    body:JSON.stringify({action,...payload})});
  const answer = await response.json();
  if (!response.ok) throw new Error(answer.error || "Request failed.");
  return answer;
}
async function task(message, fn) {
  if (busy) return;
  busy=true; error(""); status(message); updateControls();
  try { await fn(); }
  catch (e) { error(e.message); status("Needs attention"); }
  finally { busy=false; updateControls(); }
}
function updateControls() {
  document.querySelectorAll("button,select").forEach(node=>{ node.disabled=busy; });
  const tab=current();
  $("kernel").disabled=busy || !tab?.rust;
  $("reload").disabled=busy || !tab;
  $("restart").disabled=busy || !tab?.rust;
  const editor=document.querySelector("textarea");
  if (editor) editor.readOnly=busy;
}
function allowDiscard() {
  if (draft && draft.value !== draft.original && !window.confirm("Discard unsaved cell edits?")) return false;
  draft=null; return true;
}
function renderTabs() {
  const wrap=$("tabs");
  wrap.replaceChildren();
  for (const [path,tab] of tabs) {
    const node=element("div","tab"+(path===active?" active":""));
    const open=button(tab.name,"",()=>openPath(path,tab.kernel));
    if (path===active) open.setAttribute("aria-current","page");
    open.title=path;
    const close=button("×","",()=>{
      if (active===path && !allowDiscard()) return;
      tabs.delete(path);
      if (active===path) {
        active=null;
        const next=[...tabs.keys()].at(-1);
        if (next) openPath(next,tabs.get(next).kernel);
        else render();
      } else renderTabs();
    });
    close.setAttribute("aria-label","Close "+tab.name);
    node.append(open,close); wrap.append(node);
  }
  document.querySelectorAll("#tree button[data-path]").forEach(node=>node.classList.toggle("chosen",node.dataset.path===active));
}
function tree(rows) {
  const ul=element("ul");
  for (const row of rows) {
    const li=element("li");
    const choose=button("","",()=>{});
    choose.dataset.path=row.path;
    const icon=element("span","icon",{folder:"▸",rust:"rs",manifest:"◉",file:"·"}[row.kind]);
    choose.append(icon,element("span","name",row.name)); choose.title=row.path;
    if (row.kind==="folder") {
      choose.setAttribute("aria-expanded","false");
      choose.addEventListener("click",async()=>{
        if (choose.getAttribute("aria-expanded")==="true") {
          li.querySelector("ul")?.remove(); choose.setAttribute("aria-expanded","false"); icon.textContent="▸"; return;
        }
        await task("Reading folder…",async()=>{
          const data=await api("tree",{path:row.path});
          li.append(tree(data.entries)); choose.setAttribute("aria-expanded","true"); icon.textContent="▾";
          status(data.entries.length+" items");
        });
      });
    } else choose.addEventListener("click",()=>openPath(row.path));
    li.append(choose); ul.append(li);
  }
  return ul;
}
async function scan(which="start") {
  await task("Reading workspace…",async()=>{
    const data=await api(which);
    kernels=data.kernels;
    $("tree").replaceChildren(tree(data.entries));
    render();
    status(kernels.length+" kernels available");
  });
}
function kernelMenu(tab) {
  const select=$("kernel"); select.replaceChildren();
  if (!tab?.rust) select.append(element("option","","Select a Rust file"));
  for (const k of (tab?.rust?kernels:[])) {
    const option=element("option","",k.name); option.value=k.id; select.append(option);
  }
  if (tab?.rust) select.value=tab.kernel;
  $("kernel-indicator").textContent = tab?.rust ? tab.kernel_name || "Local kernel" : "Local session";
}
function receive(state) {
  const previous=tabs.get(state.path);
  state.rust=!("preview" in state);
  if (previous?.kernel && state.kernel !== previous.kernel) {
    // Display old results only as stale previews under a different kernel;
    // never pass these browser values back to the engine as cache entries.
    for (const c of state.cells || []) {
      const old=previous.cells?.find(p=>p.number===c.number && p.label===c.label);
      if (!c.cached && !c.last && old?.last) { c.last=old.last; c.stale=true; }
    }
  }
  tabs.set(state.path,state); active=state.path;
  render();
  if (!state.ok) { error(state.error); status("Needs attention"); }
  else if (state.activity?.length) status(state.activity.map(a=>({reused:"Reused",ran:"Ran",failed:"Failed"}[a.status])+" "+number(a.cell)).join("  ·  "));
  else status(state.rust ? (state.cells?.length || 0)+" cells" : "Text preview");
}
async function openPath(path,kernel) {
  if (!allowDiscard()) return;
  await task("Opening "+path+"…",async()=>{
    const remembered=tabs.get(path)?.kernel;
    receive(await api("open",{path,kernel:kernel||remembered}));
  });
}
function affected(number) {
  if (!draft || draft.value===draft.original || draft.path!==active) return false;
  const dirty=new Set([draft.number]);
  for (const c of current()?.cells || []) if (c.deps.some(d=>dirty.has(d))) dirty.add(c.number);
  return dirty.has(number);
}
function editableText(cell,tab) {
  return tab.source.slice(cell.edit_from,cell.edit_to).replaceAll("\r\n","\n");
}
function startEdit(cell,full=false) {
  if (draft && draft.number===cell?.number && draft.path===active) return;
  if (!allowDiscard()) return;
  const tab=current();
  const initial=full ? tab.source.replaceAll("\r\n","\n") : editableText(cell,tab);
  draft={path:active,number:cell?.number,from:full?0:cell.edit_from,to:full?tab.source.length:cell.edit_to,
    original:initial,value:initial,revision:tab.revision,full};
  render();
  const edit=document.querySelector("textarea"); edit?.focus();
  edit?.setSelectionRange(0,0);
}
function editorNode() {
  const wrap=element("div");
  const area=element("textarea");
  area.setAttribute("aria-label",draft.full?"Rust source":"Cell Rust source");
  area.spellcheck=false; area.value=draft.value;
  area.rows=Math.max(4,Math.min(16,area.value.split("\n").length+1));
  area.addEventListener("input",()=>{
    draft.value=area.value;
    document.querySelectorAll(".cell[data-number]").forEach(el=>{
      const mark=el.querySelector(".stale-mark");
      mark.hidden=!(el.dataset.stale==="true" || affected(Number(el.dataset.number)));
    });
    status("Unsaved edit · * result is not current");
  });
  area.addEventListener("keydown",e=>{
    if (e.key==="Escape") { e.preventDefault(); draft=null; render(); return; }
    if ((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==="s") { e.preventDefault(); save(); }
    if ((e.ctrlKey||e.metaKey)&&e.key==="Enter"&&draft.number) { e.preventDefault(); run(draft.number); }
  });
  const controls=element("div","editor-controls");
  controls.append(element("span","hint","Ctrl/⌘ Enter: save and run"),button("Cancel","",()=>{draft=null;render();}),
    button("Save","control-save",save));
  wrap.append(area,controls);
  return wrap;
}
async function commitDraft() {
  if (!draft) return true;
  const tab=current(), edit=draft;
  if (edit.value===edit.original) { draft=null; return true; }
  let body=edit.value;
  if (!edit.full && edit.to<tab.source.length && /\/\/ %%/.test(tab.source.slice(edit.to,edit.to+40)) && !body.endsWith("\n")) body+="\n";
  const source=tab.source.slice(0,edit.from)+body+tab.source.slice(edit.to);
  const answer=await api("save",{path:active,kernel:tab.kernel,revision:edit.revision,source});
  draft=null;
  receive(answer);
  if (answer.ok) status("Saved");
  return answer.ok;
}
async function save() {
  await task("Saving source…",async()=>{await commitDraft();render();});
}
async function run(n) {
  await task("Running cell "+number(n)+"…",async()=>{
    if (!(await commitDraft())) return;
    const tab=current();
    receive(await api("run",{path:active,kernel:tab.kernel,revision:tab.revision,cell:n}));
  });
}
function renderCell(cell,tab) {
  const card=element("article","cell");
  card.dataset.number=cell.number; card.dataset.stale=String(Boolean(cell.stale));
  const head=element("div","cell-head"), heading=element("h2");
  heading.append(element("span","n",number(cell.number)),document.createTextNode(cell.label));
  const mark=element("span","stale-mark","*"); mark.hidden=!(cell.stale||affected(cell.number));
  mark.setAttribute("aria-label","Result is not current"); mark.title="Result is not current";
  heading.append(mark);
  const go=button("Run","run",()=>run(cell.number));
  go.setAttribute("aria-label","Run "+cell.label);
  if (cell.deps.length) go.title="Depends on cells "+cell.deps.map(number).join(", ");
  head.append(heading,go); card.append(head);
  if (draft?.path===active && draft?.number===cell.number) card.append(editorNode());
  else {
    const source=button("","cell-code",()=>startEdit(cell));
    source.setAttribute("aria-label","Edit "+cell.label);
    const raw=editableText(cell,tab).replace(/\s+$/,"");
    const indent=Math.min(...raw.split("\n").filter(l=>l.trim()).map(l=>l.match(/^\s*/)[0].length));
    source.append(element("pre","",Number.isFinite(indent)?raw.split("\n").map(l=>l.slice(indent)).join("\n"):"(empty cell)"));
    card.append(source);
  }
  const outputs=element("div","outputs"+(cell.stale?" stale":""));
  const out=cell.cached?cell.output:(cell.last?.output||cell.output);
  const val=cell.cached?cell.values:cell.last?.values;
  if (out?.stdout) outputs.append(result("OUTPUT",out.stdout,"stdout",true));
  if (out?.stderr) outputs.append(result("STDERR",out.stderr,"stderr"));
  if (val) {
    const stored = element("details","stored");
    stored.append(element("summary","","Cached values"),element("pre","",JSON.stringify(val,null,2)));
    outputs.append(stored);
  }
  if (cell.output?.error) outputs.append(result("FAILED",cell.output.error + (out !== cell.output && cell.output.stderr ? "\n"+cell.output.stderr : ""),"stderr"));
  if (outputs.childElementCount) card.append(outputs);
  return card;
}
function render() {
  const tab=current();
  renderTabs(); kernelMenu(tab);
  $("empty").hidden=Boolean(tab);
  $("file").hidden=!tab;
  $("cells").replaceChildren();
  $("diagnostics").hidden=!tab?.diagnostics;
  $("diagnostics").open=Boolean(tab?.error);
  $("diagnostic-text").textContent=tab?.diagnostics||"";
  if (tab) {
    $("title").textContent=tab.name; $("path").textContent=active;
    if (!tab.rust) $("cells").append(element("pre","preview",tab.preview));
    else if (draft?.full) $("cells").append(editorNode());
    else if (!tab.ok && !tab.diagnostics && !tab.activity && typeof tab.source==="string") {
      $("cells").append(button("Edit source to fix notebook","run",()=>startEdit(null,true)));
    } else for (const c of tab.cells || []) $("cells").append(renderCell(c,tab));
  }
  updateControls();
}
$("kernel").addEventListener("change",e=>{
  const key=e.target.value, prior=current()?.kernel;
  if (draft && draft.value!==draft.original && !window.confirm("Discard unsaved cell edits?")) { e.target.value=prior; return; }
  draft=null;
  if (active) openPath(active,key);
});
$("reload").addEventListener("click",()=>{if(active) openPath(active,current().kernel);});
$("rescan").addEventListener("click",()=>{document.querySelector(".menu").open=false;scan("rescan");});
$("root-reload").addEventListener("click",()=>scan());
$("restart").addEventListener("click",async()=>{
  const tab=current();
  document.querySelector(".menu").open=false;
  if (!tab?.rust || !window.confirm("Clear this notebook’s cached results for the selected kernel?")) return;
  await task("Restarting notebook session…",async()=>{
    receive(await api("reset",{path:active,kernel:tab.kernel,revision:tab.revision}));status("Session cleared");
  });
});
scan();
