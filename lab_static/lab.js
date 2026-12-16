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
let mounts = [];
let pathAction = "mount";
let fileAction = null;
let pickerMode = "folder";
let pickerState = null;
let discovered = null;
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
  document.querySelectorAll("button[data-inactive]").forEach(b=>{b.disabled=true;});
  $("add-cell").disabled=busy || !tab?.rust;
  $("undo").disabled=busy || !tab?.undo;
  $("run-all").disabled=busy || !tab?.rust;
  $("format-notebook").disabled=busy || !tab?.rust;
  $("restart").disabled=busy || !tab?.rust;
  const editor=document.querySelector("textarea");
  if (editor) editor.readOnly=busy;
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
    if (row.kind==="folder" || !topLevel) {
      const menu=element("details","file-menu"),summary=element("summary","","⋯"),actions=element("div");
      summary.setAttribute("aria-label","File actions for "+row.name);
      if(row.kind==="folder"){
        actions.append(button("New file","",()=>{menu.open=false;fileDialog("create_path",row,"file");}),
          button("New folder","",()=>{menu.open=false;fileDialog("create_path",row,"folder");}));
      }
      if(!topLevel)actions.append(button("Rename","",()=>{menu.open=false;fileDialog("rename_path",row);}),
        button("Move to Trash","",()=>{menu.open=false;void trashPath(row);}));
      menu.append(summary,actions);rowNode.append(menu);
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
    kernels=data.kernels; mounts=data.mounts||[]; discovered=data.discovered||discovered;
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
  const md=cell?.kind==="markdown" || (!tab.rust && tab.markdown);
  const initial=cell?.kind==="markdown" ? (cell.markdown||"") : full ? tab.source.replaceAll("\r\n","\n") : editableText(cell,tab);
  draft={path:active,number:cell?.number,from:full?0:cell.edit_from,to:full?tab.source.length:cell.edit_to,
    original:initial,value:initial,revision:tab.revision,full,md,markdownCell:cell?.kind==="markdown"};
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
  area.addEventListener("input",()=>{
    draft.value=area.value;highlight();
    document.querySelectorAll(".cell[data-number]").forEach(el=>{
      const mark=el.querySelector(".stale-mark");
      mark.hidden=!(el.dataset.stale==="true" || affected(Number(el.dataset.number)));
    });
    status("Unsaved edit · * result is not current");
  });
  area.addEventListener("keydown",e=>{
    if (e.key==="Escape") { e.preventDefault(); draft=null; render(); return; }
    if ((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==="s") { e.preventDefault(); save(); }
    if(e.shiftKey&&e.key==="Enter"&&draft.number){e.preventDefault();e.stopPropagation();advance(draft.number,true);return;}
    if ((e.ctrlKey||e.metaKey)&&e.key==="Enter"&&draft.number) {
      e.preventDefault(); if(draft.markdownCell)advance(draft.number,true);else run(draft.number);
    }
    if(e.key==="Tab"&&!e.shiftKey&&current()?.rust&&!draft.md){
      e.preventDefault();area.setRangeText("    ",area.selectionStart,area.selectionEnd,"end");area.dispatchEvent(new Event("input"));
    }
    if(e.key==="Enter"&&!e.shiftKey&&!e.metaKey&&!e.ctrlKey&&current()?.rust&&!draft.md){
      const currentLine=area.value.slice(0,area.selectionStart).split("\n").at(-1);
      const indent=currentLine.match(/^\s*/)[0]+(currentLine.trimEnd().endsWith("{")?"    ":"");
      e.preventDefault();area.setRangeText("\n"+indent,area.selectionStart,area.selectionEnd,"end");area.dispatchEvent(new Event("input"));
    }
  });
  const controls=element("div","editor-controls");
  controls.append(element("span","hint",draft.number?"Shift Enter: next cell":"Ctrl/⌘ S: save"),
    button("Cancel","",()=>{draft=null;render();}));
  if(current()?.rust&&!draft.md)controls.append(button("rustfmt","",()=>formatDraft()));
  controls.append(button("Save","control-save",save));
  box.append(shadow,area);
  if(draft.md){
    const tools=element("div","md-tools");
    const insert=(before,after,sample)=>{area.focus();const a=area.selectionStart,b=area.selectionEnd,chosen=area.value.slice(a,b)||sample;
      area.setRangeText(before+chosen+after,a,b,"end");area.dispatchEvent(new Event("input"));};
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
  let body=edit.value;
  if (!edit.full && edit.to<tab.source.length && /\/\/ %%/.test(tab.source.slice(edit.to,edit.to+40)) && !body.endsWith("\n")) body+="\n";
  const source=tab.source.slice(0,edit.from)+body+tab.source.slice(edit.to);
  const answer=await api(edit.markdownCell?"save_markdown":"save",{path:active,kernel:tab.kernel,revision:edit.revision,
    cell:edit.number,source:edit.markdownCell?edit.value:source});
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
  const go=button("Run","run",()=>run(cell.number));
  const up=button("↑","cell-arrow",()=>cellMutation("move_cell",cell.number,{direction:"up"}));
  const down=button("↓","cell-arrow",()=>cellMutation("move_cell",cell.number,{direction:"down"}));
  up.setAttribute("aria-label","Move "+cell.label+" up");
  down.setAttribute("aria-label","Move "+cell.label+" down");
  if(cell.number===1)up.dataset.inactive="true";
  if(cell.number===tab.cells.length)down.dataset.inactive="true";
  go.setAttribute("aria-label","Run "+cell.label);
  if (cell.deps.length) go.title="Depends on cells "+cell.deps.map(number).join(", ");
  const actions=element("div","cell-actions"), menu=element("details","cell-menu"), summary=element("summary","","⋯");
  summary.setAttribute("aria-label","Cell actions for "+cell.label);
  const options=element("div");
  options.append(button("Add cell below","",()=>cellMutation("add_cell",cell.number)),button("Delete cell","",()=>cellMutation("delete_cell",cell.number)));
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
$("reload").addEventListener("click",()=>{if(active) openPath(active,current().kernel);});
$("register-kernel").addEventListener("click",()=>{document.querySelector(".menu").open=false;pathDialog("register_kernel");});
$("open-path").addEventListener("click",()=>pathDialog("mount"));
$("settings").addEventListener("click",showSettings);
$("add-cell").addEventListener("click",()=>cellMutation("add_cell"));
$("run-all").addEventListener("click",()=>runAll());
$("undo").addEventListener("click",()=>undo());
document.addEventListener("keydown",e=>{
  const cell=e.target.closest?.(".cell");
  if(e.shiftKey&&e.key==="Enter"&&cell&&!e.target.matches("textarea")){e.preventDefault();advance(Number(cell.dataset.number),false);}
  if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==="z"&&!e.shiftKey&&!e.target.matches("textarea,input,[contenteditable]")&&current()?.undo){
    e.preventDefault();undo();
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

const keywords=new Set(("as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while abstract become box do final macro override priv try typeof unsized virtual yield").split(" "));
const rustTypes=new Set(("bool char str u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize f32 f64 String Vec Option Result Some None Ok Err Box").split(" "));
function paint(node,code){
  // A safe lexer, not a parser. Match raw and quoted literals before line
  // comments; nested block comments are consumed as one token.
  const pieces=document.createDocumentFragment();
  function emit(text,kind){pieces.append(kind?element("span","syn-"+kind,text):document.createTextNode(text));}
  const token=/\/\/[^\n]*|\/\*|(?:br|cr|r)(#{0,255})"|(?:b|c)?"(?:\\[\s\S]|[^"\\])*"?|(?:b)?'(?:\\(?:u\{[0-9A-Fa-f_]+\}|x[0-9A-Fa-f]{2}|.)|[^'\\\n])'|(?:r#)?[_\p{ID_Start}][_\p{ID_Continue}]*!?|0(?:x[0-9a-fA-F_]+|b[01_]+|o[0-7_]+)(?:[iu](?:8|16|32|64|128|size))?|\d[\d_]*(?:\.(?!\.)[\d_]+)?(?:[eE][+-]?[\d_]+)?(?:[fiu](?:8|16|32|64|128|size))?/gu;
  let cursor=0;
  for(let m;(m=token.exec(code));){
    emit(code.slice(cursor,m.index));
    let end=token.lastIndex, type="";
    const t=m[0];
    if(t.startsWith("//"))type="comment";
    else if(t==="/*"){
      let depth=1;
      while(end<code.length&&depth){
        if(code.startsWith("/*",end)){depth++;end+=2;}
        else if(code.startsWith("*/",end)){depth--;end+=2;}
        else end++;
      }
      type="comment";
    } else if(m[1]!==undefined) {
      const delimiter='"'+m[1], next=code.indexOf(delimiter,end);
      end=next<0?code.length:next+delimiter.length; type="string";
    } else if(/^(?:b|c)?["']/.test(t))type="string";
    else if(/^\d/.test(t))type="number";
    else if(t.endsWith("!"))type="macro";
    else if(keywords.has(t))type="keyword";
    else if(rustTypes.has(t)||/^[A-Z][A-Za-z0-9_]*$/.test(t))type="type";
    emit(code.slice(m.index,end),type);
    token.lastIndex=end;cursor=end;
  }
  emit(code.slice(cursor)); node.replaceChildren(pieces);
}
async function formatDraft(){
  if(!draft)return;
  await task("Formatting with rustfmt…",async()=>{
    const tab=current();
    const response=await api(draft.full?"format":"format_cell",{path:active,kernel:tab.kernel,revision:tab.revision,source:draft.value,preview:true});
    if(typeof response.formatted!=="string")throw new Error(response.error||"Rustfmt did not return formatted source.");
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
async function advance(n,wasEditing){
  let focus=null;
  await task("Saving and moving to next cell…",async()=>{
    if(!(await commitDraft()))return;
    const cell=current()?.cells?.find(c=>c.number===n+1);
    if(!cell){status("Already at the last cell");render();return;}
    if(wasEditing){startEdit(cell);focus="textarea";}
    else{render();focus='.cell[data-number="'+cell.number+'"] .cell-code';}
    status("Cell "+number(cell.number));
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
async function undo(){
  if(!current()?.undo || !allowDiscard())return;
  await task("Undoing the saved change…",async()=>{
    const tab=current(); const label=tab.undo;
    const state=await api("undo",{path:active,kernel:tab.kernel,revision:tab.revision});
    receive(state);if(state.ok)status("Undid "+label);
  });
}
function paintMarkdown(node,source){
  const fragment=document.createDocumentFragment();
  let fenced=false;
  for(const ln of source.split("\n")){
    const fence=/^\s*```/.test(ln), heading=/^\s*#{1,6}\s/.test(ln);
    if(fence||fenced||heading){fragment.append(element("span",fence||fenced?"syn-string":"syn-keyword",ln));if(fence)fenced=!fenced;}
    else {
      let end=0;
      for(const result of ln.matchAll(/(`[^`]+`|\*\*[^*]+\*\*|\[[^\]]+\]\([^)]+\)|^\s*(?:[-*+]|\d+\.|>)\s)/g)){
        fragment.append(document.createTextNode(ln.slice(end,result.index)),
          element("span",result[0][0]==="`"?"syn-string":"syn-macro",result[0]));
        end=result.index+result[0].length;
      }
      fragment.append(document.createTextNode(ln.slice(end)));
    }
    fragment.append(document.createTextNode("\n"));
  }
  node.replaceChildren(fragment);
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
const colors=new Set(["background","surface","sidebar","text","muted","border","editor","hover","focus","keyword","string","comment","number","macro","type"]);
const sizes={font_size:[11,24,1],code_size:[10,23,1],line_height:[1.2,2.2,.01],sidebar_width:[170,400,1],radius:[0,20,1]};
let themeDefaults={};
function themeFields(config){
  const root=$("theme-fields");root.replaceChildren();
  for(const [key,value] of Object.entries(config)){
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
    themeDefaults=result.defaults;themeFields(result.theme);registrationRows();
    $("theme-error").hidden=true;$("settings-dialog").showModal();status("Settings");
  });
}
$("close-settings").addEventListener("click",()=>$("settings-dialog").close());
$("theme-reset").addEventListener("click",()=>themeFields(themeDefaults));
$("theme-form").addEventListener("submit",e=>{
  e.preventDefault();
  const currentTheme={};
  for(const [k,v] of new FormData(e.currentTarget))currentTheme[k]=sizes[k]?Number(v):v;
  void task("Saving theme…",async()=>{
    try{
      await api("save_theme",{theme:currentTheme});
      $("theme-css").href="/theme.css?v="+Date.now();
      $("settings-dialog").close();status("Theme saved");
    }catch(err){$("theme-error").hidden=false;$("theme-error").textContent=err.message;}
  });
});

async function updateTree(){
  const state=await api("start");kernels=state.kernels;mounts=state.mounts;
  $("tree").replaceChildren(tree(state.entries));render();
}
function fileDialog(action,row,kind){
  fileAction={action,path:row.path,kind};
  $("file-dialog-title").textContent=action==="rename_path"?"Rename":kind==="folder"?"New folder":"New file (.rs, .txt, .md)";
  $("entry-name").value=action==="rename_path"?row.name:"";
  $("entry-error").hidden=true;
  $("file-dialog").showModal();$("entry-name").focus();
}
$("close-file-dialog").addEventListener("click",()=>$("file-dialog").close());
$("file-form").addEventListener("submit",e=>{
  e.preventDefault();
  void task("Updating workspace…",async()=>{
    try {
      if(draft&&!allowDiscard())return;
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
  if(!window.confirm("Move "+row.name+" to Trash? You can restore it from the menu."))return;
  await task("Moving to Trash…",async()=>{
    if(draft&&!allowDiscard())return;
    await api("trash_path",{path:row.path});
    for(const p of [...tabs.keys()])if(p===row.path||p.startsWith(row.path+"/"))tabs.delete(p);
    if(active===row.path||active?.startsWith(row.path+"/"))active=null;
    await updateTree();status("Moved to Trash");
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
scan();
