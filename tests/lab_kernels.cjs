"use strict";
const test=require("node:test");
const assert=require("node:assert/strict");
const fs=require("node:fs");
const os=require("node:os");
const path=require("node:path");
const {boot}=require("./support/lab.cjs");

test("projection preserves workspace edition, renamed path dependencies and package defaults",async()=>{
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"rnb-kernel-"));
  const project=path.join(tmp,"workspace");
  const notebook=path.join(tmp,"elsewhere","notebook.rs");
  function write(file,text){fs.mkdirSync(path.dirname(file),{recursive:true});fs.writeFileSync(file,text);}
  write(path.join(project,"Cargo.toml"),`[workspace]
members=["app","source"]
resolver="3"
[workspace.package]
edition="2024"
[workspace.dependencies]
meter={package="raw-meter",path="source",default-features=false,features=["wide"]}
`);
  write(path.join(project,"source/Cargo.toml"),`[package]
name="raw-meter"
version="0.1.0"
edition.workspace=true
[features]
wide=[]
`);
  write(path.join(project,"source/src/lib.rs"),'#[cfg(feature="wide")] pub fn volts() -> u32 { 9 }');
  const manifest=path.join(project,"app/Cargo.toml");
  write(manifest,`[package]
name="lab-app"
version="0.1.0"
edition.workspace=true
[dependencies]
meter.workspace=true
[features]
default=["active"]
active=[]
`);
  write(path.join(project,"app/src/lib.rs"),'#[cfg(feature="active")] pub fn adjust(x:u32)->u32 { x+4 }');
  write(notebook,`use lab_app::adjust;
use meter::volts;
fn main() {
// %% Calculate
let v=adjust(volts());
// %% Report
println!("{v}");
}
`);
  const tab=await boot(["--state-dir",path.join(tmp,"state"),"--notebook",notebook,"--kernel",manifest]);
  try{
    const init=await tab.api("start");
    const f=init.entries[0].path,k=init.kernels[1].id;
    const st=await tab.api("open",{path:f,kernel:k});
    assert.deepEqual(init.kernels.map(x=>x.id),["std",k]);
    const r=await tab.api("run_with_prerequisites",{path:f,kernel:k,revision:st.revision,cell:2});
    assert.equal(r.ok,true,JSON.stringify(r));
    assert.equal(r.cells[1].output.stdout,"13\n");
    assert.equal(fs.existsSync(path.join(project,"Cargo.lock")),false);
    assert.equal(fs.existsSync(path.join(project,"target")),false);
    assert.deepEqual((await tab.api("run",{path:f,kernel:k,revision:st.revision,cell:2})).activity,[{cell:2,status:"ran"}]);
    await assert.rejects(tab.api("register_kernel",{absolute:path.join(project,"Cargo.toml")}),/virtual workspace/);
  }finally{await tab.close();fs.rmSync(tmp,{recursive:true,force:true});}
});
