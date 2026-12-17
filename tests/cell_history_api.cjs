"use strict";
const test=require("node:test"), assert=require("node:assert/strict");
const fs=require("node:fs"), os=require("node:os"), path=require("node:path");
const {boot}=require("./support/lab.cjs");

test("cell history survives saves, moves and reopening without touching another cell", async()=>{
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"workbench-history-"));
  const file=path.join(tmp,"history.rs");
  fs.writeFileSync(file,"fn main() {\n// %% Duplicate\nprintln!(\"first\");\n// %% Duplicate\nprintln!(\"second\");\n}\n");
  const lab=await boot(["--state-dir",path.join(tmp,"registry"),"--root",tmp],tmp);
  try{
    const root=(await lab.api("start")).entries[0].path;
    const notebook=root+"/history.rs";
    let state=await lab.api("open",{path:notebook});
    const [a,b]=state.cells.map(c=>c.id);
    const apply=async(action,extra={})=>{
      state=await lab.api(action,{path:notebook,kernel:state.kernel,revision:state.revision,...extra});
      assert.equal(state.ok,true,JSON.stringify(state));return state;
    };
    await apply("save_cell",{cell:1,source:'println!("first edit");'});
    await apply("save_cell",{cell:1,source:'println!("first final");'});
    await apply("save_cell",{cell:2,source:'println!("second final");'});
    await apply("move_cell",{cell:1,direction:"down"});
    await apply("open");
    assert.deepEqual(state.cells.map(c=>c.id),[b,a]);
    assert.deepEqual(state.cells.map(c=>c.undo),[true,true]);
    await apply("undo_cell",{cell:2});
    assert.match(state.cells[1].code,/first edit/);
    await apply("undo_cell",{cell:2});
    assert.match(state.cells[1].code,/first"/);
    assert.match(state.cells[0].code,/second final/);
    assert.deepEqual(state.cells.map(c=>c.undo),[true,false]);
    const old=state;
    fs.writeFileSync(file,state.source.replace("second final","external"));
    await assert.rejects(lab.api("undo_cell",{path:notebook,revision:old.revision,cell:1}),/Source changed/);
    assert.match(fs.readFileSync(file,"utf8"),/external/);
  }finally{await lab.close();fs.rmSync(tmp,{recursive:true,force:true});}
});
