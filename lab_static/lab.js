"use strict";
import {element,rich,result,paintMarkdown,paint} from "/render.mjs";
import "/menus.mjs";
import {lineEdit} from "/editor.mjs";
const $ = id => document.getElementById(id);
const number = n => String(n).padStart(2,"0");
const token = document.querySelector('meta[name="rnb-token"]').content;
// The access token arrives in the URL once; keep it out of history and screenshots.
if (new URLSearchParams(location.search).has("token")) history.replaceState(null, "", location.pathname);
function button(text, klass, action) {
  const node = element("button", klass, text);
  node.addEventListener("click", action);
  node.disabled = busy;
  return node;
}
// Deliberately no HTML passthrough, links, images or scriptable attributes.
// Supports a small subset of Markdown using text nodes and fixed elements.
const tabs = new Map();
let active = null;
let kernels = [];
let busy = false;
let taskPath = null;
let tabMovesFocus = false;
let draft = null;
let mounts = [];
let pathAction = "mount";
let fileAction = null;
let pickerMode = "folder";
let pickerState = null;
let discovered = null;
let extensions = [];
let switches = {};
let extensionChoice = null;
let extensionTicket = null;
const expanded = new Set();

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
  busy=true; taskPath=active; error(""); status(message); updateControls();
  try { await fn(); }
  catch (e) { error(e.message); status("Needs attention"); }
  finally { busy=false; taskPath=null; updateControls(); }
}
function updateControls() {
  document.querySelectorAll("button,select").forEach(node=>{ node.disabled=busy; });
  const tab=current();
  $("kernel").disabled=busy || !tab?.rust;
  $("reload").disabled=busy || !tab;
  document.querySelectorAll("button[data-inactive]").forEach(b=>{b.disabled=true;});
  $("add-cell").disabled=busy || !tab?.rust;
  $("undo").disabled=busy || !tab?.undo;
  $("new-file").disabled=busy || !mounts.some(m=>m.folder);
  const entry=tab?.cells?.find(c=>c.number===draft?.number);
  for(const direction of ["undo","redo"]){
    const local=document.querySelector("button[data-local-"+direction+"]");
    if(local)local.disabled=busy||!((direction==="undo"?draft?.edits:draft?.redos)?.length||entry?.[direction]&&draft?.value===draft?.original);
  }
  $("run-all").disabled=busy || !tab?.rust;
  $("format-notebook").disabled=busy || !tab?.rust;
  $("restart").disabled=busy || !tab?.rust;
  const editor=document.querySelector("textarea");
  if (editor) editor.readOnly=busy;
  // Interrupt is the one control that works while a task is running.
  $("interrupt").hidden=!busy || !tab?.rust;
  $("interrupt").disabled=!busy;
}
function allowDiscard() {
  if (draft && draft.value !== draft.original && !window.confirm("Discard unsaved cell edits?")) return false;
  draft=null; return true;
}
function displayReady(){if(!busy)updateControls();}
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
    const rowNode=element("div","tree-row");
    const choose=button("","",()=>{});
    choose.dataset.path=row.path;
    const icon=element("span","icon",{folder:"▸",rust:"rs",manifest:"◉",file:"·"}[row.kind]);
    choose.append(icon,element("span","name",row.name)); choose.title=row.location || row.path;
    if (row.kind==="folder") {
      choose.setAttribute("aria-expanded","false");
      choose.addEventListener("click",async()=>{
        if (choose.getAttribute("aria-expanded")==="true") {
          li.querySelector("ul")?.remove(); expanded.delete(row.path); choose.setAttribute("aria-expanded","false"); icon.textContent="▸"; return;
        }
        await task("Reading folder…",async()=>{
          const data=await api("tree",{path:row.path});
          li.append(tree(data.entries)); expanded.add(row.path); choose.setAttribute("aria-expanded","true"); icon.textContent="▾";
          status(data.entries.length+" items");
        });
      });
    } else choose.addEventListener("click",()=>openPath(row.path));
    rowNode.append(choose);
    const topLevel=!row.path.includes("/");
    if (row.kind==="folder" || !topLevel || row.kind==="rust") {
      const menu=element("details","file-menu"),summary=element("summary","","⋯"),actions=element("div");
      summary.setAttribute("aria-label","File actions for "+row.name);
      if(row.kind==="folder"){
        actions.append(button("New file","",()=>{menu.open=false;fileDialog("create_path",row,"file");}),
          button("New folder","",()=>{menu.open=false;fileDialog("create_path",row,"folder");}));
      }
      actions.append(button("Copy path","",()=>{menu.open=false;void copyPath(row.path);}));
      if(!topLevel)actions.append(button("Rename","",()=>{menu.open=false;fileDialog("rename_path",row);}),
        button("Delete…","danger-action",()=>{menu.open=false;void trashPath(row);}));
      menu.append(summary,actions);
      const copy=button("⧉","tree-copy",()=>copyPath(row.path));
      copy.setAttribute("aria-label","Copy path for "+row.name);copy.title="Copy absolute path";
      rowNode.append(copy,menu);
    }
    li.append(rowNode);ul.append(li);
    if(row.kind==="folder"&&expanded.has(row.path)){
      choose.setAttribute("aria-expanded","true");icon.textContent="▾";
      api("tree",{path:row.path}).then(data=>{
        if(li.isConnected&&choose.getAttribute("aria-expanded")==="true"){li.append(tree(data.entries));displayReady();}
      }).catch(()=>{expanded.delete(row.path);choose.setAttribute("aria-expanded","false");icon.textContent="▸";});
    }
  }
  return ul;
}
async function scan(which="start") {
  await task("Reading workspace…",async()=>{
    const data=await api(which);
    kernels=data.kernels; mounts=data.mounts||[]; discovered=data.discovered||discovered;extensions=data.extensions||[];
    $("tree").replaceChildren(tree(data.entries));
    render();
    status(kernels.length+" kernels available");
  });
}
function kernelMenu(tab) {
  const select=$("kernel"); select.replaceChildren();
  if (!tab?.rust) select.append(element("option","","Select a Rust file"));
  for (const k of (tab?.rust?kernels:[])) {
    const standard=element("option","",k.name); standard.value=k.id; select.append(standard);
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
      const old=previous.cells?.find(p=>c.id != null ? p.id===c.id : p.number===c.number && p.label===c.label);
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
  if (draft && draft.value!==draft.original) {
    const id=cell?.id;
    void task("Saving cell…",async()=>{
      if(!(await commitDraft()))return;
      const next=current()?.cells?.find(c=>id!=null ? c.id===id : c.number===cell?.number);
      if(full || next)openEditor(next,full);
    }).then(()=>document.querySelector("#cells textarea")?.focus());
    return;
  }
  openEditor(cell,full);
}
function openEditor(cell,full=false) {
  if (draft && draft.number===cell?.number && draft.path===active) return;
  if (!allowDiscard()) return;
  const tab=current();
  const md=cell?.kind==="markdown" || (!tab.rust && tab.markdown);
  const initial=cell?.kind==="markdown" ? (cell.markdown||"") : full ? tab.source.replaceAll("\r\n","\n") : editableText(cell,tab);
  draft={path:active,number:cell?.number,from:full?0:cell.edit_from,to:full?tab.source.length:cell.edit_to,
    original:initial,value:initial,revision:tab.revision,full,md,markdownCell:cell?.kind==="markdown",edits:[],redos:[]};
  render();
  const edit=document.querySelector("textarea"); edit?.focus();
  edit?.setSelectionRange(0,0);
}
function editorNode() {
  const wrap=element("div");
  const box=element("div","editor-box");
  const shadow=element("pre","editor-shadow");
  shadow.setAttribute("aria-hidden","true");
  const area=element("textarea");
  const cell=current()?.cells?.find(c=>c.number===draft.number);
  area.setAttribute("aria-label",draft.md?"Markdown source":draft.full?(current()?.rust?"Rust source":"Text source"):"Cell Rust source");
  area.spellcheck=false; area.value=draft.value;
  area.rows=Math.max(4,Math.min(16,area.value.split("\n").length+1));
  const sync=()=>{shadow.scrollTop=area.scrollTop;shadow.scrollLeft=area.scrollLeft;};
  const mdPreview=draft.md ? element("div","md-live") : null;
  const highlight=()=>{
    if(draft.md){paintMarkdown(shadow,area.value+"\n");mdPreview.replaceChildren(rich(area.value));}
    else if(current()?.rust)paint(shadow,area.value+"\n");
    else shadow.textContent=area.value+"\n";
    sync();
  };
  area.addEventListener("scroll",sync);
  highlight();
  const snapshot=()=>({value:draft.value,a:area.selectionStart,b:area.selectionEnd});
  let beforeInput=null;
  area.addEventListener("beforeinput",()=>{beforeInput=snapshot();});
  function refreshEdit(){
    highlight();
    updateCellHistory();
    document.querySelectorAll(".cell[data-number]").forEach(el=>{
      el.querySelector(".stale-mark").hidden=!(el.dataset.stale==="true"||affected(Number(el.dataset.number)));
    });
  }
  const remember=(stack,state)=>{
    stack.push(state);
    while(stack.length>1&&(stack.length>100||stack.reduce((n,item)=>n+item.value.length,0)>2*1024*1024))stack.shift();
  };
  function changed(previous){
    if(draft.value!==area.value){
      remember(draft.edits,previous||snapshot());
      draft.redos.length=0;draft.value=area.value;
    }
    refreshEdit();
    status(draft.value===draft.original?"Edit reverted":"Unsaved edit · * result is not current");
  }
  area.addEventListener("input",()=>{changed(beforeInput);beforeInput=null;});
  function editLines(action){
    const initial=snapshot();
    const edit=lineEdit(initial.value,initial.a,initial.b,action);
    area.value=edit.value;area.setSelectionRange(edit.a,edit.b);
    changed(initial);
  }
  function updateCellHistory(){
    if(undoEditor)undoEditor.disabled=busy||(!draft.edits.length&&!cell?.undo);
    if(redoEditor)redoEditor.disabled=busy||(!draft.redos.length&&!(draft.value===draft.original&&cell?.redo));
  }
  function historyHere(redo=false){
    const [from,to]=redo?[draft.redos,draft.edits]:[draft.edits,draft.redos];
    if(from.length){
      remember(to,snapshot());
      const state=from.pop();
      area.value=draft.value=state.value;
      area.setSelectionRange(state.a,state.b);
      refreshEdit();
      status(draft.value===draft.original?"Edit reverted":redo?"Redid cell input":"Undid cell input");
      area.focus();
    } else if(cell?.[redo?"redo":"undo"]&&draft.value===draft.original) {
      void cellHistory(cell,redo,true);
    }
  }
  area.addEventListener("keydown",e=>{
    if(e.isComposing||busy)return;
    const key=e.key.toLowerCase(), mod=e.ctrlKey||e.metaKey;
    if(cell&&mod&&!e.altKey&&(key==="z"||(!e.shiftKey&&key==="y"))){
      e.preventDefault();e.stopPropagation();historyHere(e.shiftKey||key==="y");return;
    }
    const isRust=current()?.rust&&!draft.md;
    if(isRust&&e.ctrlKey&&!e.metaKey&&!e.altKey&&key==="m"){
      e.preventDefault();
      tabMovesFocus=!tabMovesFocus;
      status(tabMovesFocus?"Tab moves focus":"Tab indents Rust code");
      return;
    }
    if(isRust&&e.shiftKey&&((e.altKey&&!mod&&key==="f")||(e.ctrlKey&&!e.metaKey&&!e.altKey&&key==="i"))){
      e.preventDefault();void formatDraft();return;
    }
    if(mod&&!e.altKey&&!e.shiftKey&&(e.code==="Slash"||key==="/")&&isRust){
      e.preventDefault();editLines("comment");return;
    }
    if(mod&&e.shiftKey&&!e.altKey&&key==="k"){
      e.preventDefault();editLines("delete");return;
    }
    if(!mod&&e.shiftKey&&e.altKey&&["ArrowDown","ArrowUp"].includes(e.key)){
      e.preventDefault();editLines(e.key==="ArrowDown"?"duplicate-down":"duplicate-up");return;
    }
    if(isRust&&((e.key==="Tab"&&!tabMovesFocus)||mod&&!e.altKey&&["[","]"].includes(key))){
      e.preventDefault();
      if(e.shiftKey||key==="[")editLines("outdent");
      else if(area.selectionStart!==area.selectionEnd||key==="]")editLines("indent");
      else{
        const initial=snapshot();
        area.setRangeText("    ",initial.a,initial.b,"end");
        changed(initial);
      }
      return;
    }
    if (e.key==="Escape") { e.preventDefault(); draft=null; render(); return; }
    if ((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==="s") { e.preventDefault(); save(); }
    if(e.shiftKey&&e.key==="Enter"&&draft.number){e.preventDefault();e.stopPropagation();advance(draft.number,true);return;}
    if ((e.ctrlKey||e.metaKey)&&e.key==="Enter"&&draft.number) {
      e.preventDefault(); if(draft.markdownCell)save();else run(draft.number);
    }
    if(e.key==="Enter"&&!e.shiftKey&&!e.metaKey&&!e.ctrlKey&&current()?.rust&&!draft.md){
      const currentLine=area.value.slice(0,area.selectionStart).split("\n").at(-1);
      const indent=currentLine.match(/^\s*/)[0]+(currentLine.trimEnd().endsWith("{")?"    ":"");
      e.preventDefault();const initial=snapshot();area.setRangeText("\n"+indent,initial.a,initial.b,"end");changed(initial);
    }
  });
  const controls=element("div","editor-controls");
  controls.append(element("span","hint",draft.number?"Shift+Enter: run and advance":"Ctrl/⌘ S: save"),
    button("Cancel","",()=>{draft=null;render();}));
  const undoEditor=cell?button("Undo cell","",()=>historyHere()):null;
  const redoEditor=cell?button("Redo cell","",()=>historyHere(true)):null;
  if(undoEditor){
    undoEditor.dataset.localUndo="true";
    redoEditor.dataset.localRedo="true";
    undoEditor.setAttribute("aria-label","Undo edit in "+cell.label);
    redoEditor.setAttribute("aria-label","Redo edit in "+cell.label);
    controls.append(undoEditor,redoEditor);
    updateCellHistory();
  }
  if(current()?.rust&&!draft.md)controls.append(button("rustfmt","",()=>formatDraft()));
  controls.append(button("Save","control-save",save));
  box.append(shadow,area);
  if(draft.md){
    const tools=element("div","md-tools");
    const insert=(before,after,sample)=>{area.focus();const a=area.selectionStart,b=area.selectionEnd,chosen=area.value.slice(a,b)||sample;
      const initial=snapshot();area.setRangeText(before+chosen+after,a,b,"end");changed(initial);};
    tools.append(button("Heading","",()=>insert("## ","","Heading")),button("Bold","",()=>insert("**","**","text")),
      button("Code","",()=>insert("```rust\n","\n```","code")),button("List","",()=>insert("- ","","item")));
    const split=element("div","md-split");split.append(box,mdPreview);wrap.append(tools,split,controls);
  }else wrap.append(box,controls);
  return wrap;
}
async function commitDraft() {
  if (!draft) return true;
  const tab=current(), edit=draft;
  if (edit.value===edit.original) { draft=null; return true; }
  const answer=await api(edit.markdownCell?"save_markdown":edit.full?"save":"save_cell",
    {path:active,kernel:tab.kernel,revision:edit.revision,cell:edit.number,source:edit.value});
  draft=null;
  receive(answer);
  if (answer.ok) status("Saved");
  return answer.ok;
}
async function save() {
  await task("Saving source…",async()=>{await commitDraft();render();});
}
async function run(n, prerequisites=false) {
  await task("Running cell "+number(n)+"…",async()=>{
    if (!(await commitDraft())) return;
    const tab=current();
    receive(await api(prerequisites?"run_with_prerequisites":"run",{path:active,kernel:tab.kernel,revision:tab.revision,cell:n}));
  });
}
function addStrip(cell,where){
  const strip=element("div","add-strip");
  for(const [label,kind] of [["Rust","rust"],["Markdown","markdown"]]){
    const add=button("＋ "+label,"",()=>cellMutation("add_cell",cell.number,{where,kind}));
    add.setAttribute("aria-label","Add "+label+" "+where+" "+cell.label);
    strip.append(add);
  }
  return strip;
}
function renderCell(cell,tab) {
  const card=element("article","cell"+(cell.kind==="markdown"?" markdown-cell":""));
  card.dataset.number=cell.number; card.dataset.stale=String(Boolean(cell.stale));
  const head=element("div","cell-head"), heading=element("h2");
  heading.append(element("span","n",number(cell.number)),document.createTextNode(cell.label));
  const mark=element("span","stale-mark","*"); mark.hidden=!(cell.stale||affected(cell.number));
  mark.setAttribute("aria-label","Result is not current"); mark.title="Result is not current";
  heading.append(mark);
  const go=button("Run","run",e=>e.shiftKey?advance(cell.number,true,true):run(cell.number));
  go.title="Shift-click to run and insert a new cell below";
  const up=button("↑","cell-arrow",()=>cellMutation("move_cell",cell.number,{direction:"up"}));
  const down=button("↓","cell-arrow",()=>cellMutation("move_cell",cell.number,{direction:"down"}));
  up.setAttribute("aria-label","Move "+cell.label+" up");
  down.setAttribute("aria-label","Move "+cell.label+" down");
  if(cell.number===1)up.dataset.inactive="true";
  if(cell.number===tab.cells.length)down.dataset.inactive="true";
  go.setAttribute("aria-label","Run "+cell.label);
  if (cell.deps.length) go.title+=" · Depends on cells "+cell.deps.map(number).join(", ");
  const actions=element("div","cell-actions"), menu=element("details","cell-menu"), summary=element("summary","","⋯");
  summary.setAttribute("aria-label","Cell actions for "+cell.label);
  const options=element("div");
  const undoAction=button("Undo cell edit","",()=>cellHistory(cell));
  const redoAction=button("Redo cell edit","",()=>cellHistory(cell,true));
  if(!cell.undo)undoAction.dataset.inactive="true";
  if(!cell.redo)redoAction.dataset.inactive="true";
  options.append(undoAction,redoAction,button("Add cell below","",()=>cellMutation("add_cell",cell.number)),button("Delete cell","",()=>cellMutation("delete_cell",cell.number)));
  if(cell.kind==="rust"&&cell.deps.length) {
    options.append(button("Run prerequisites and cell","",()=>{menu.open=false;run(cell.number,true);}));
  }
  for(const ext of extensions.filter(x=>x.enabled)) {
    options.append(button(ext.name,"extension-item",()=>{menu.open=false;showExtension(ext,cell,tab);}));
  }
  menu.append(summary,options);
  if(cell.kind!=="markdown")actions.append(go);
  actions.append(up,down,menu);
  head.append(heading,actions); card.append(addStrip(cell,"above"),head);
  if (draft?.path===active && draft?.number===cell.number) card.append(editorNode());
  else {
    const source=button("","cell-code",()=>startEdit(cell));
    source.setAttribute("aria-label","Edit "+cell.label);
    if(cell.kind==="markdown"){
      source.classList.add("markdown-content");
      source.append(rich(cell.markdown||"Click to write Markdown."));
      card.append(source);
    }else {
    const raw=editableText(cell,tab).replace(/\s+$/,"");
    const indent=Math.min(...raw.split("\n").filter(l=>l.trim()).map(l=>l.match(/^\s*/)[0].length));
    const pre=element("pre");
    paint(pre,Number.isFinite(indent)?raw.split("\n").map(l=>l.slice(indent)).join("\n"):"(empty cell)");
    source.append(pre);
    card.append(source);
    }
  }
  const outputs=element("div","outputs"+(cell.stale&&!cell.output?.error?" stale":""));
  const out=cell.output?.error?cell.output:cell.cached?cell.output:(cell.last?.output||cell.output);
  if (out?.stdout) outputs.append(result("OUTPUT",out.stdout,"stdout",true));
  if (out?.stderr && !out.error) outputs.append(result("STDERR",out.stderr,"stderr"));
  if (cell.output?.error) outputs.append(result("FAILED",[cell.output.error,cell.output.stderr].filter(Boolean).join("\n"),"stderr"));
  if (outputs.childElementCount) card.append(outputs);
  card.append(addStrip(cell,"below"));
  return card;
}
function render() {
  const tab=current();
  renderTabs(); kernelMenu(tab);
  $("empty").hidden=Boolean(tab);
  $("file").hidden=!tab; $("add-cell").hidden=!tab?.rust; $("run-all").hidden=!tab?.rust; $("undo").title=tab?.undo?"Undo "+tab.undo:"No saved change to undo";
  $("cells").replaceChildren();
  $("diagnostics").hidden=!tab?.diagnostics;
  $("diagnostics").open=Boolean(tab?.error);
  $("diagnostic-text").textContent=tab?.diagnostics||"";
  if (tab) {
    $("full-source").hidden=!tab.rust;
    $("title").textContent=tab.name; $("path").textContent=active;
    if (draft?.full) $("cells").append(editorNode());
    else if (!tab.rust) {
      if(tab.editable){
        const edit=button("Edit text","run",()=>startEdit(null,true));$("cells").append(edit);
      }
      if(tab.markdown){const view=rich(tab.preview);view.classList.add("preview");$("cells").append(view);}
      else $("cells").append(element("pre","preview",tab.preview));
    }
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
$("full-source").addEventListener("click",()=>startEdit(null,true));
$("reload").addEventListener("click",()=>{if(active) openPath(active,current().kernel);});
$("register-kernel").addEventListener("click",()=>{document.querySelector(".menu").open=false;pathDialog("register_kernel");});
$("open-path").addEventListener("click",()=>pathDialog("mount"));
$("settings").addEventListener("click",showSettings);
$("add-cell").addEventListener("click",()=>cellMutation("add_cell"));
$("run-all").addEventListener("click",()=>runAll());
$("interrupt").addEventListener("click",async()=>{
  if(!taskPath)return;
  try{
    const answer=await api("interrupt",{path:taskPath});
    status(answer.interrupted?"Interrupting…":"Nothing is running");
  }catch(e){error(e.message);}
});
$("undo").addEventListener("click",()=>undo());
$("new-file").addEventListener("click",newFile);
document.addEventListener("keydown",e=>{
  if(e.defaultPrevented || e.isComposing || document.querySelector("dialog[open]"))return;
  const mod=e.metaKey||e.ctrlKey;
  if(mod&&!e.shiftKey&&(e.code==="KeyN"||e.key.toLowerCase()==="n")){
    e.preventDefault();if(!busy&&!e.repeat)newFile();return;
  }
  const cell=e.target.closest?.(".cell");
  if(e.shiftKey&&e.key==="Enter"&&cell&&!e.target.matches("textarea")){e.preventDefault();advance(Number(cell.dataset.number),false);}
  if(mod&&!e.altKey&&(e.key.toLowerCase()==="z"||(!e.shiftKey&&e.key.toLowerCase()==="y"))&&!e.target.matches("textarea,input,[contenteditable]")){
    const redo=e.shiftKey||e.key.toLowerCase()==="y";
    if(cell){
      const entry=current()?.cells?.find(c=>c.number===Number(cell.dataset.number));
      if(entry?.[redo?"redo":"undo"]){e.preventDefault();void cellHistory(entry,redo);}
    } else if(!redo&&current()?.undo){e.preventDefault();void undo();}
  }
});
$("format-notebook").addEventListener("click",()=>{document.querySelector(".menu").open=false;cellMutation("format");});
$("root-reload").addEventListener("click",()=>scan());
$("restart").addEventListener("click",async()=>{
  const tab=current();
  document.querySelector(".menu").open=false;
  if (!tab?.rust || !window.confirm("Clear this notebook’s cached results for the selected kernel?")) return;
  await task("Restarting notebook session…",async()=>{
    receive(await api("reset",{path:active,kernel:tab.kernel,revision:tab.revision}));status("Session cleared");
  });
});

async function formatDraft(){
  if(!draft)return;
  await task("Formatting with rustfmt…",async()=>{
    const tab=current();
    const response=await api(draft.full?"format":"format_cell",{path:active,kernel:tab.kernel,revision:tab.revision,source:draft.value,preview:true});
    if(typeof response.formatted!=="string")throw new Error(response.error||"Rustfmt did not return formatted source.");
    if(draft.value!==response.formatted){
      const area=document.querySelector("#cells textarea");
      draft.edits.push({value:draft.value,a:area?.selectionStart||0,b:area?.selectionEnd||0});
      draft.redos.length=0;
    }
    draft.value=response.formatted; render();
    status("Formatted · Save to write the change");
    document.querySelector("textarea")?.focus();
  });
}
async function cellMutation(action,cell,extra={}){
  const tab=current();
  if(!tab?.rust)return;
  if(action==="delete_cell"&&!window.confirm("Delete this code cell from the Rust file?"))return;
  if(action==="format"&&draft){await formatDraft();return;}
  await task(action==="format"?"Formatting with rustfmt…":"Updating cell layout…",async()=>{
    if(!(await commitDraft()))return;
    const file=current();
    const answer=await api(action,{path:active,kernel:file.kernel,revision:file.revision,cell,...extra});
    receive(answer);
    if(answer.ok){
      status(({format:"Formatted and saved",add_cell:"Cell added",move_cell:"Cell moved",delete_cell:"Cell deleted"})[action]);
      if(action==="add_cell"){
        const newCell=answer.cells?.find(c=>c.number===(cell===undefined?answer.cells.length:extra.where==="above"?cell:cell+1));
        if(newCell)startEdit(newCell);
      }
    }
  });
}
async function advance(n,wasEditing,insert=false){
  let focus=null;
  await task("Running cell "+number(n)+"…",async()=>{
    if(!(await commitDraft()))return;
    let tab=current();
    const previous=tab?.cells?.find(c=>c.number===n);
    if(!previous)return;
    if(previous.kind!=="markdown"){
      const state=await api("run",{path:active,kernel:tab.kernel,revision:tab.revision,cell:n});
      receive(state);
      if(!state.ok||!state.activity?.some(a=>a.cell===n&&a.status==="ran")||state.activity.some(a=>a.status==="failed")){
        const failed=tab.cells.find(c=>c.number===n);
        if(wasEditing&&failed){openEditor(current().cells.find(c=>c.number===n));focus="textarea";}
        else focus='.cell[data-number="'+n+'"] .cell-code';
        return;
      }
      tab=current();
    }
    let cell=tab?.cells?.find(c=>c.number===n+1);
    if(insert||!cell){
      const state=await api("add_cell",{path:active,kernel:tab.kernel,revision:tab.revision,cell:n});
      receive(state);
      if(!state.ok)return;
      cell=state.cells?.find(c=>c.number===n+1);
    }
    if(!cell)return;
    if(wasEditing){openEditor(cell);focus="textarea";}
    else{render();focus='.cell[data-number="'+cell.number+'"] .cell-code';}
    status((previous.kind==="markdown"?"Saved ":"Ran ")+number(n)+" · Cell "+number(cell.number));
  });
  if(focus)document.querySelector(focus)?.focus();
}
async function runAll(){
  await task("Running all Rust cells…",async()=>{
    if(!(await commitDraft()))return;
    const tab=current(); const state=await api("run_all",{path:active,kernel:tab.kernel,revision:tab.revision});
    receive(state);
    if(state.ok&&Array.isArray(state.activity)&&!state.activity.length)status("No Rust cells to run.");
  });
}
async function cellHistory(cell,redo=false,edit=false){
  if(!cell[redo?"redo":"undo"])return;
  if(draft?.number===cell.number&&draft.value!==draft.original){
    status("Finish the unsaved edit before changing saved history");
    return;
  }
  await task(redo?"Redoing cell edit…":"Undoing cell edit…",async()=>{
    if(!(await commitDraft()))return;
    const tab=current();
    const target=tab.cells?.find(c=>c.id===cell.id);
    if(!target)throw new Error("That cell no longer exists.");
    const state=await api(redo?"redo_cell":"undo_cell",{path:active,kernel:tab.kernel,revision:tab.revision,cell:target.number});
    receive(state);
    if(state.ok){
      if(edit)openEditor(state.cells.find(c=>c.id===cell.id));
      status((redo?"Redid edit in ":"Undid edit in ")+cell.label);
    }
  });
  if(edit)document.querySelector("#cells textarea")?.focus();
}
async function undo(){
  if(!current()?.undo || !allowDiscard())return;
  await task("Undoing the saved change…",async()=>{
    const tab=current(); const label=tab.undo;
    const state=await api("undo",{path:active,kernel:tab.kernel,revision:tab.revision});
    receive(state);if(state.ok)status("Undid "+label);
  });
}
function discoveredList(){
  const box=$("discovered");box.replaceChildren();
  const items=discovered?.items||[];
  if(!items.length)box.append(element("p","","No Cargo packages found in registered folders."));
  for(const item of items){
    const b=button(item.name+" · "+item.folder,"",()=>registerAbsolute(item.path));
    b.title=item.path;if(item.registered)b.dataset.inactive="true";
    box.append(b);
  }
  if(discovered?.truncated)box.append(element("p","","Scan capped; open a narrower project folder."));
}
function paintPicker(state){
  pickerState=state;
  $("picker-location").textContent=state.directory+(state.truncated?" (showing first results)":"");
  const list=$("picker-items");list.replaceChildren();
  for(const row of state.entries){
    const b=button((row.kind==="folder"?"▸ ":"")+row.name,"",()=>row.kind==="folder"?loadPicker(row.absolute):registerAbsolute(row.absolute));
    b.title=row.absolute;list.append(b);
  }
  if(!state.entries.length)list.append(element("p","","No matching entries."));
  $("pick-folder").hidden=pickerMode!=="folder";
  $("pick-mode").hidden=pathAction==="register_kernel";
  $("pick-mode").textContent=pickerMode==="notebook"?"Find a folder":"Find a .rs file";
}
async function loadPicker(directory){
  await task("Reading local folder…",async()=>{
    $("path-error").hidden=true;
    try{paintPicker(await api("picker",{mode:pickerMode,directory}));}
    catch(err){$("path-error").textContent=err.message;$("path-error").hidden=false;}
  });
}
function pathDialog(action){
  pathAction=action; const isKernel=action==="register_kernel";
  pickerMode=isKernel?"kernel":"folder";
  $("path-title").textContent=isKernel?"Register Cargo kernel":"Open Path";
  $("path-help").textContent=isKernel?"Select a Cargo.toml or choose a package discovered in your registered folders.":"Choose a local folder to browse in Lab, or switch to individual .rs files.";
  $("discovery").hidden=!isKernel;if(isKernel)discoveredList();
  document.querySelector(".picker-advanced").open=false;
  $("absolute-path").value="";$("path-error").hidden=true;
  $("path-dialog").showModal();
  loadPicker();
}
async function registerAbsolute(absolute){
  if(!absolute)return;
  await task("Registering path…",async()=>{
    try{
      const state=await api(pathAction,{absolute});
      kernels=state.kernels; mounts=state.mounts; discovered=state.discovered||discovered;
      if(pathAction==="register_kernel"&&discovered?.items){for(const row of discovered.items)if(row.path===absolute)row.registered=true;}
      $("tree").replaceChildren(tree(state.entries));
      $("path-dialog").close();
      const row=state.entries.find(x=>x.path===state.id);
      if(row?.kind==="rust"){
        if(!allowDiscard()){render();return;}
        receive(await api("open",{path:row.path}));
      }else{
        render();status(pathAction==="mount"?"Path registered":"Cargo kernel registered");
      }
    }catch(err){$("path-error").hidden=false;$("path-error").textContent=err.message;}
  });
}
$("cancel-path").addEventListener("click",()=>$("path-dialog").close());
$("path-form").addEventListener("submit",e=>{e.preventDefault();registerAbsolute($("absolute-path").value.trim());});
$("pick-home").addEventListener("click",()=>loadPicker(pickerState?.home));
$("pick-cwd").addEventListener("click",()=>loadPicker(pickerState?.cwd));
$("pick-up").addEventListener("click",()=>{if(pickerState?.parent)loadPicker(pickerState.parent);});
$("pick-mode").addEventListener("click",()=>{pickerMode=pickerMode==="folder"?"notebook":"folder";loadPicker(pickerState?.directory);});
$("pick-folder").addEventListener("click",()=>{if(pickerState?.directory)registerAbsolute(pickerState.directory);});
$("scan-kernels").addEventListener("click",()=>task("Scanning Cargo manifests…",async()=>{discovered=await api("scan_kernels");discoveredList();status("Cargo scan complete");}));
const colors=new Set(["background","surface","sidebar","text","muted","border","editor","hover","focus","keyword","string","comment","number","macro","type","accent","accent_ink","accent_soft","success","danger"]);
const sizes={font_size:[11,24,1],code_size:[10,23,1],line_height:[1.2,2.2,.01],sidebar_width:[170,400,1],radius:[0,24,1],navigator_indent:[8,32,1],cell_gap:[8,32,1]};
let themeDefaults={};
function themeFields(config){
  const root=$("theme-fields");root.replaceChildren();
  for(const [key,value] of Object.entries(config)){
    if(key==="extensions")continue;
    const label=element("label","",""+key.replaceAll("_"," "));let input;
    if(colors.has(key)){input=element("input");input.type="color";}
    else if(sizes[key]){input=element("input");input.type="number";[input.min,input.max,input.step]=sizes[key];input.required=true;}
    else{input=element("select");for(const font of ["system","serif","mono","humanist"]){const opt=element("option","",font);opt.value=font;input.append(opt);}}
    input.name=key;input.value=value;label.append(input);root.append(label);
  }
}
function registrationRows(){
  for(const [target,items,action] of [["mount-list",mounts,"unmount"],["kernel-list",kernels.filter(k=>k.id!=="std"),"unregister_kernel"]]){
    const root=$(target);root.replaceChildren();if(!items.length)root.append(element("p","","None registered."));
    for(const item of items){
      const row=element("div","register-row");
      row.append(element("span","",item.path||item.manifest),button("Remove","",()=>task("Updating registry…",async()=>{
        if(draft&&!allowDiscard())return;
        const result=await api(action,{id:item.id});
        mounts=result.mounts;kernels=result.kernels;$("tree").replaceChildren(tree(result.entries));
        if(action==="unmount")for(const key of [...tabs.keys()])if(key.split("/")[0]===item.id)tabs.delete(key);
        if(!tabs.has(active))active=null;
        if(active&&current()?.kernel===item.id)receive(await api("open",{path:active,kernel:"std"}));
        render(); registrationRows();status("Registry updated; no user files deleted");
      })));
      root.append(row);
    }
  }
}
async function showSettings(){
  await task("Opening settings…",async()=>{
    const result=await api("theme");
    themeDefaults=result.defaults;switches=result.theme.extensions||{};extensions=result.extensions||[];themeFields(result.theme);extensionControls();registrationRows();
    $("theme-error").hidden=true;$("settings-dialog").showModal();status("Settings");
  });
}
$("close-settings").addEventListener("click",()=>$("settings-dialog").close());
$("theme-reset").addEventListener("click",()=>themeFields(themeDefaults));
$("theme-form").addEventListener("submit",e=>{
  e.preventDefault();
  const currentTheme={};
  for(const [k,v] of new FormData(e.currentTarget))if(!k.startsWith("extension-"))currentTheme[k]=sizes[k]?Number(v):v;
  currentTheme.extensions={...switches};
  for(const input of $("extension-list").querySelectorAll("input[type=checkbox]"))currentTheme.extensions[input.dataset.id]=input.checked;
  void task("Saving theme…",async()=>{
    try{
      const saved=await api("save_theme",{theme:currentTheme});
      switches=saved.theme.extensions||{};extensions=saved.extensions||[];render();
      $("theme-css").href="/theme.css?v="+Date.now();
      $("settings-dialog").close();status("Theme saved");
    }catch(err){$("theme-error").hidden=false;$("theme-error").textContent=err.message;}
  });
});

async function updateTree(){
  const state=await api("start");kernels=state.kernels;mounts=state.mounts;
  $("tree").replaceChildren(tree(state.entries));render();
}
function newFile(){
  const root=mounts.find(m=>m.folder&&active?.startsWith(m.id+"/"));
  if(root){fileDialog("create_path",{path:active.slice(0,active.lastIndexOf("/"))},"file");return;}
  const first=mounts.find(m=>m.folder);
  if(first)fileDialog("create_path",{path:first.id},"file");
  else {error("Open a folder before creating a file.");status("No workspace folder");}
}
function fileDialog(action,row,kind){
  fileAction={action,path:row.path,kind};
  $("file-dialog-title").textContent=action==="rename_path"?"Rename":kind==="folder"?"New folder":"New file";
  $("entry-name").placeholder=kind==="file"?"notebook.rs":"";
  $("entry-name").value=action==="rename_path"?row.name:"";
  $("entry-error").hidden=true;
  $("file-dialog").showModal();$("entry-name").focus();
}
$("close-file-dialog").addEventListener("click",()=>$("file-dialog").close());
$("file-form").addEventListener("submit",e=>{
  e.preventDefault();
  void task("Updating workspace…",async()=>{
    try {
      if(!(await commitDraft()))return;
      const answer=await api(fileAction.action,{path:fileAction.path,kind:fileAction.kind,name:$("entry-name").value});
      const old=fileAction.path;
      if(fileAction.action==="rename_path"){
        for(const p of [...tabs.keys()])if(p===old||p.startsWith(old+"/"))tabs.delete(p);
        if(active===old||active?.startsWith(old+"/"))active=null;
      }
      $("file-dialog").close();await updateTree();
      if(fileAction.kind==="file"||(fileAction.action==="rename_path"&&/\.(rs|txt|md)$/.test(answer.path)))receive(await api("open",{path:answer.path}));
      status(fileAction.action==="rename_path"?"Renamed":"Created");
    }catch(err){$("entry-error").hidden=false;$("entry-error").textContent=err.message;}
  });
});
async function trashPath(row){
  if(!window.confirm("Delete "+row.name+" by moving it to the host OS Trash? Restore it in your operating system."))return;
  await task("Moving to Trash…",async()=>{
    if(draft&&!allowDiscard())return;
    await api("delete_path",{path:row.path,confirm:true});
    for(const p of [...tabs.keys()])if(p===row.path||p.startsWith(row.path+"/"))tabs.delete(p);
    if(active===row.path||active?.startsWith(row.path+"/"))active=[...tabs.keys()].at(-1)||null;
    await updateTree();status("Moved to system Trash");
  });
}
async function fillTrash(){
  const {entries}=await api("trash_list");
  $("trash-list").replaceChildren();
  if(!entries.length)$("trash-list").append(element("p","","Trash is empty."));
  for(const row of entries){
    const item=element("div","register-row");item.append(element("span","",row.name),
      button("Restore","",()=>task("Restoring…",async()=>{await api("restore_path",{id:row.id});await fillTrash();await updateTree();status("Restored "+row.name);})));
    $("trash-list").append(item);
  }
}
$("show-trash").addEventListener("click",()=>{document.querySelector(".menu").open=false;void task("Reading Trash…",async()=>{await fillTrash();$("trash-dialog").showModal();status("Trash");});});
$("close-trash").addEventListener("click",()=>$("trash-dialog").close());

async function copyPath(path){
  try{
    const {absolute}=await api("copy_path",{path});
    try{
      if(!navigator.clipboard?.writeText)throw new Error("clipboard unavailable");
      await navigator.clipboard.writeText(absolute);status("Copied absolute path");
    }catch{
      $("copy-value").value=absolute;$("copy-dialog").showModal();$("copy-value").select();
    }
  }catch(err){error(err.message);}
}
$("close-copy-dialog").addEventListener("click",()=>$("copy-dialog").close());
let connection=null;
let connectionTimer;
function extensionControls(){
  const list=$("extension-list");list.replaceChildren();
  for(const ext of extensions){
    const wrap=element("div","extension-row");
    const row=element("label","extension-toggle"),check=element("input");
    check.type="checkbox";check.dataset.id=ext.id;check.checked=!!switches[ext.id];
    const meta=element("span");meta.append(element("strong","",ext.name),element("small","",ext.description));
    row.append(check,meta);wrap.append(row);
    if(ext.setup){
      const connect=button("Set up","",()=>showConnection(ext));
      connect.type="button";
      connect.setAttribute("aria-label","Set up "+ext.name);
      wrap.append(connect);
    }
    list.append(wrap);
  }
}
const pendingSetup = phase => ["installing","waiting","checking"].includes(phase);
const cleanSetup = () => {clearTimeout(connectionTimer);connection=null;};
function setupError(message){
  $("setup-error").hidden=!message;$("setup-error").textContent=message||"";
}
async function showConnection(ext) {
  if(connection)return;
  const state={ext,phase:"checking",proceed:false,cancelled:false,live:false};
  connection=state;
  $("setup-title").textContent="Connect "+ext.name;
  $("setup-description").textContent="Workbench manages setup locally. Sign in only on the provider’s own page. Workbench never asks for your password or token.";
  $("setup-status").textContent="Checking setup…";
  $("start-setup").hidden=true;$("retry-setup-login").hidden=true;$("cancel-setup").hidden=true;$("setup-verification").hidden=true;
  $("setup-code").value="";$("setup-provider").removeAttribute("href");
  setupError("");$("setup-dialog").showModal();
  await exchangeSetup(state,"status");
}
function showSetupState(state,data){
  const phase=state.phase=data.phase;
  const active=pendingSetup(phase);
  state.retry=data.installed===true?"login":data.install_source?"install":"status";
  if(phase==="not_installed"&&Number.isFinite(data.download_bytes)){
    $("setup-description").textContent="Workbench will download and verify the extension’s helper ("+
      Math.ceil(data.download_bytes/(1024*1024))+" MiB). Enter your password only on the provider’s own sign-in page.";
  }
  $("setup-status").textContent=data.message||({
    checking:"Checking setup…",not_installed:"This extension needs a local helper.",
    installing:"Downloading and verifying the extension helper…",
    needs_login:"Your extension is installed and ready to sign in.",
    waiting:"Waiting for sign-in…",ready:"Connected. You can use this extension in a notebook.",
    failed:"Setup did not complete.",unsupported:"Automatic setup is not available on this host."
  }[phase]||"");
  $("cancel-setup").hidden=!active;
  $("retry-setup-login").hidden=phase!=="ready";
  const start=$("start-setup");
  start.hidden=!["not_installed","needs_login","failed","ready"].includes(phase);
  start.textContent=phase==="not_installed"?"Install and sign in":phase==="needs_login"?"Sign in":phase==="failed"?(state.retry==="login"?"Retry sign-in":state.retry==="install"?"Retry install and sign in":"Check again"):"Done";
  const url=$("setup-provider");
  let link;
  try {const address=new URL(data.url);if(address.protocol==="https:"&&!address.username&&!address.password)link=address.href;}catch{}
  if(link){url.href=link;}
  else url.removeAttribute("href");
  $("setup-code").value=typeof data.code==="string"?data.code:"";
  $("setup-verification").hidden=!(link&&$("setup-code").value);
}
async function exchangeSetup(state,operation){
  if(state!==connection||state.cancelled)return;
  clearTimeout(connectionTimer);
  try{
    const data=await api("extension_setup",{id:state.ext.id,operation,confirm:operation==="install"||operation==="login"});
    if(state!==connection||state.cancelled)return;
    showSetupState(state,data);
    setupError("");
    if(state.proceed&&data.phase==="needs_login"&&operation!=="login"){
      state.proceed=false;
      await exchangeSetup(state,"login");
    } else if(pendingSetup(data.phase)){
      connectionTimer=setTimeout(()=>void exchangeSetup(state,"status"),1100);
    } else if(data.phase==="ready"&&state.live){
      await activateSetup(state);
    }
  }catch(e){
    if(state!==connection||state.cancelled)return;
    setupError(e.message);
    showSetupState(state,{phase:"failed"});
  }
}
async function activateSetup(state){
  if(switches[state.ext.id])return;
  const saved=await api("extension_enable",{id:state.ext.id});
  if(state!==connection||state.cancelled)return;
  switches=saved.theme.extensions||{};extensions=saved.extensions||extensions;
  const checkbox=[...$("extension-list").querySelectorAll("input")].find(box=>box.dataset.id===state.ext.id);
  if(checkbox)checkbox.checked=true;
  // Keep notebook actions current so the extension can be used immediately.
  if(!draft)render();
}
$("start-setup").addEventListener("click",async()=>{
  const state=connection;
  if(!state)return;
  if(state.phase==="ready"){
    try{await activateSetup(state);$("setup-dialog").close();}
    catch(e){setupError(e.message);}
    return;
  }
  const operation=state.phase==="not_installed"?"install":state.phase==="needs_login"?"login":state.phase==="failed"?state.retry:"status";
  state.proceed=operation==="install";state.live=operation!=="status";
  showSetupState(state,{phase:operation==="install"?"installing":"checking"});
  await exchangeSetup(state,operation);
});
$("retry-setup-login").addEventListener("click",()=>{
  if(!connection||connection.phase!=="ready")return;
  const state=connection;
  state.live=true;state.proceed=false;
  showSetupState(state,{phase:"checking"});
  void exchangeSetup(state,"login");
});
async function cancelSetup(){
  const state=connection;
  if(!state||state.cancelled)return;
  state.cancelled=true;clearTimeout(connectionTimer);
  $("cancel-setup").disabled=true;
  try{
    await api("extension_setup",{id:state.ext.id,operation:"cancel"});
    $("setup-dialog").close();
  }catch(e){
    state.cancelled=false;
    setupError(e.message);
    $("cancel-setup").disabled=false;
  }
}
function closeConnection(){
  if(connection&&(pendingSetup(connection.phase)||connection.live&&connection.phase==="needs_login"))void cancelSetup();
  else $("setup-dialog").close();
}
$("cancel-setup").addEventListener("click",cancelSetup);
$("close-setup").addEventListener("click",closeConnection);
$("setup-dialog").addEventListener("cancel",e=>{e.preventDefault();closeConnection();});
$("setup-dialog").addEventListener("close",()=>{
  cleanSetup();
  $("cancel-setup").disabled=false;
  $("setup-code").value="";$("setup-provider").removeAttribute("href");
});
$("copy-setup-code").addEventListener("click",async()=>{
  try{await navigator.clipboard.writeText($("setup-code").value);$("setup-status").textContent="Code copied. Waiting for sign-in…";}
  catch{$("setup-code").focus();$("setup-code").select();}
});
$("setup-from-extension").addEventListener("click",()=>{if(extensionChoice?.setup)void showConnection(extensionChoice);});
function extensionStage(message){
  const node=$("extension-error");node.hidden=!message;node.textContent=message||"";
}
let extensionUpstream=[];
function showExtension(ext,cell,tab){
  extensionChoice=ext;extensionTicket=null;
  $("setup-from-extension").hidden=!ext.setup;
  const rustCopilot=ext.id==="copilot"&&cell.kind==="rust";
  const editing=draft?.path===active&&draft.number===cell.number;
  const selected=editing?draft.value:cell.kind==="markdown"?cell.markdown:editableText(cell,tab);
  const unsaved=editing&&draft.value!==draft.original;
  extensionUpstream=rustCopilot?(cell.deps||[])
    .map(n=>tab.cells.find(c=>c.number===n&&c.kind==="rust")).filter(Boolean):[];
  const upstreamLabel=c=>{
    const names=cell.inputs?.[c.number]||[];
    return number(c.number)+" "+c.label+(names.length?" (uses "+names.join(", ")+")":"");
  };
  const include=$("include-extension-deps");
  include.hidden=!extensionUpstream.length;
  delete include.dataset.inactive;
  include.disabled=false;
  $("extension-title").textContent=ext.name;
  $("extension-info").textContent=ext.external
    ?"Only the prompt you review and send is passed to "+ext.name+". Live values and output are not included."
      +(rustCopilot?" Upstream source is optional.":"")
      +(rustCopilot&&unsaved?" Dependency information reflects the last save.":"")
    :ext.command?"This trusted local extension starts an OS process. It is not sandboxed.":"This template runs locally without a process or network.";
  $("extension-input").value=rustCopilot
    ?`Selected Rust cell ${number(cell.number)}: ${cell.label}
${selected}`+
      (extensionUpstream.length
        ?`

Direct upstream cells (source not included): ${extensionUpstream.map(upstreamLabel).join(", ")}`:"")
    :selected;
  $("extension-question").value="Explain this cell and suggest one improvement.";
  $("extension-preview").hidden=true;
  $("extension-output").hidden=true;
  $("run-extension").dataset.inactive="true";$("run-extension").disabled=true;
  extensionStage("");$("extension-dialog").showModal();$("extension-question").focus();
}
function revokePrompt(){
  extensionTicket=null;$("extension-preview").hidden=true;
  $("run-extension").dataset.inactive="true";$("run-extension").disabled=true;
}
$("close-extension").addEventListener("click",()=>$("extension-dialog").close());
$("include-extension-deps").addEventListener("click",()=>{
  if(!extensionUpstream.length)return;
  const tab=current(), input=$("extension-input");
  const context=extensionUpstream.map(c=>`Upstream Rust cell ${number(c.number)}: ${c.label}
${editableText(c,tab)}`).join("\n\n");
  input.value+="\n\n"+context;
  extensionUpstream=[];
  $("include-extension-deps").dataset.inactive="true";
  $("include-extension-deps").disabled=true;
  revokePrompt();
  input.focus();
});
for(const id of ["extension-input","extension-question"])$(id).addEventListener("input",revokePrompt);
$("preview-extension").addEventListener("click",()=>task("Reviewing extension input…",async()=>{
  try{
    const res=await api("extension_preview",{id:extensionChoice.id,input:$("extension-input").value,question:$("extension-question").value});
    extensionTicket=res.ticket;$("extension-preview").textContent=res.preview;$("extension-preview").hidden=false;
    $("run-extension").textContent=res.external?(extensionChoice.id==="copilot"?"Send reviewed prompt to GitHub":"Send reviewed prompt"):"Run reviewed prompt";
    delete $("run-extension").dataset.inactive;
    extensionStage("");status("Review the exact input before running");
  }catch(e){extensionStage(e.message);}
}));
$("run-extension").addEventListener("click",()=>task("Running approved extension…",async()=>{
  if(!extensionTicket)return;
  const ticket=extensionTicket;revokePrompt();extensionStage("");
  try{
    const result=await api("extension_run",{ticket,confirm:true});
    $("extension-output").replaceChildren(rich(result.output));$("extension-output").hidden=false;
    status(result.name+" replied. No source was changed.");
  }catch(e){extensionStage(e.message);status("Extension did not complete");}
}));
scan();
