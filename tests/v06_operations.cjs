"use strict";
const test=require("node:test");
const assert=require("node:assert/strict");
const fs=require("node:fs");
const os=require("node:os");
const net=require("node:net");
const {once}=require("node:events");
const path=require("node:path");
const {boot}=require("./lab_support.cjs");

test("configured port, Markdown escape round-trip, source-conflict undo and Run All failure boundary",async()=>{
  const socket=net.createServer();
  socket.listen(0,"127.0.0.1");
  await once(socket,"listening");
  const port=String(socket.address().port);
  await new Promise(resolve=>socket.close(resolve));
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"rnb06-api-"));
  const file=path.join(tmp,"notebook.rs"),plain=path.join(tmp,"script.toml");
  fs.writeFileSync(plain,"value = 1\n");
  const original=`fn main() {
// %% First
let value = 2;
// %% Failure
if value == 2 { panic!("stop"); }
// %% Last
std::fs::write("SHOULD_NOT_EXIST", "ran").unwrap();
}
`;
  fs.writeFileSync(file,original);
  const lab=await boot(["--state-dir",path.join(tmp,"prefs"),"--root",tmp,"--port",port]);
  try{
    assert.match(lab.origin,new RegExp(":"+port+"$"));
    const root=(await lab.api("start")).entries[0].path;
    const note=root+"/notebook.rs";
    let st=await lab.api("open",{path:note});
    st=await lab.api("add_cell",{path:note,revision:st.revision,kind:"markdown",cell:1,where:"below"});
    const md="## Ω\n\n`/*` `*/` `~o` ~~\n// %% not a boundary\n";
    st=await lab.api("save_markdown",{path:note,revision:st.revision,cell:2,source:md});
    assert.equal(st.cells[1].markdown,md);
    assert.deepEqual(st.cells.map(c=>c.kind),["rust","markdown","rust","rust"]);
    st=await lab.api("format",{path:note,revision:st.revision});
    assert.equal(st.cells[1].markdown,md,"rustfmt must not indent Markdown payload");
    const run=await lab.api("run_all",{path:note,revision:st.revision});
    assert.deepEqual(run.activity,[{cell:1,status:"ran"},{cell:3,status:"failed"}]);
    assert.equal(fs.existsSync(path.join(tmp,"SHOULD_NOT_EXIST")),false);
    const textPath=root+"/script.toml";
    let raw=await lab.api("open",{path:textPath});
    raw=await lab.api("save",{path:textPath,revision:raw.revision,source:"value = 2\n"});
    fs.writeFileSync(plain,"value = 3\n");
    raw=await lab.api("open",{path:textPath});
    await assert.rejects(lab.api("undo",{path:textPath,revision:raw.revision}),/outside Lab/);
    assert.equal(fs.readFileSync(plain,"utf8"),"value = 3\n");
    const found=await lab.api("picker",{mode:"notebook",directory:tmp});
    assert.deepEqual(found.entries.filter(e=>e.kind==="file").map(e=>e.name),["notebook.rs"]);
  }finally{await lab.close();fs.rmSync(tmp,{recursive:true,force:true});}
});
