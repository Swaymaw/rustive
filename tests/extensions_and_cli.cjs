"use strict";
const test=require("node:test");
const assert=require("node:assert/strict");
const fs=require("node:fs"), os=require("node:os"), path=require("node:path");
const {spawnSync}=require("node:child_process");
const {boot,ROOT}=require("./support/lab.cjs");

test("trusted manifest example and Copilot use the same reviewed one-use extension protocol",async()=>{
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"rnb07-ext-"));
  const executable=path.join(tmp,process.platform==="win32"?"copilot.exe":"copilot");
  const marker=path.join(tmp,"called");
  const source=path.join(tmp,"fake.rs");
  fs.writeFileSync(source,`fn main(){let a=std::env::args().skip(1).collect::<Vec<_>>();
    assert!(a.iter().any(|x| x=="--available-tools=ask_user"));
    assert!(a.iter().any(|x| x=="--deny-tool=read,write,shell,url,memory"));
    assert!(a.iter().any(|x| x=="--no-ask-user"));
    assert_eq!(a.iter().filter(|x|*x=="-p").count(),1);
    std::fs::write(${JSON.stringify(marker)},a.last().unwrap()).unwrap();
    println!("fixture Copilot response");
  }`);
  const built=spawnSync(process.env.RUSTC||"rustc",[source,"-o",executable],{encoding:"utf8"});
  assert.equal(built.status,0,built.stderr);
  const old=process.env.RNB_COPILOT_BIN;
  process.env.RNB_COPILOT_BIN=executable;
  const s=await boot(["--state-dir",path.join(tmp,"state"),"--extensions-dir",path.join(ROOT,"examples","extensions")],tmp);
  try {
    const a=s.api;
    await assert.rejects(a("extension_preview",{id:"copilot",input:"private"}),/Enable/);
    assert.equal((await a("start")).extensions.length,2);
    await a("save_theme",{theme:{extensions:{copilot:true,outline:true},accent:"#4054B2"}});
    const template=await a("extension_preview",{id:"outline",input:"println!(\"hi\");"});
    assert.equal(template.external,false);
    assert.match((await a("extension_run",{ticket:template.ticket,confirm:true})).output,/## Local outline/);
    const preview=await a("extension_preview",{id:"copilot",input:"literal ; && --foo",question:"Explain it"});
    assert.equal(preview.external,true);
    assert.match(preview.preview,/literal ; && --foo/);
    assert.equal(fs.existsSync(marker),false);
    await assert.rejects(a("extension_run",{ticket:preview.ticket,confirm:false}),/explicitly/);
    assert.equal(fs.existsSync(marker),false);
    const run=await a("extension_run",{ticket:preview.ticket,confirm:true});
    assert.match(run.output,/fixture Copilot response/);
    assert.equal(fs.readFileSync(marker,"utf8"),preview.preview);
    await assert.rejects(a("extension_run",{ticket:preview.ticket,confirm:true}),/already been used/);
  } finally {
    await s.close();
    if(old===undefined)delete process.env.RNB_COPILOT_BIN;else process.env.RNB_COPILOT_BIN=old;
    fs.rmSync(tmp,{recursive:true,force:true});
  }
});

test("standalone CLI and Lab share sibling modules and notebook-relative files",async()=>{
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"rnb07-neighbors-"));
  fs.cpSync(path.join(ROOT,"examples","neighbors"),tmp,{recursive:true});
  const binary=process.env.RNB_BINARY||path.join(ROOT,"target","debug",process.platform==="win32"?"workbench-lab.exe":"workbench-lab");
  const file=path.join(tmp,"notebook.rs");
  const s=await boot(["--state-dir",path.join(tmp,"registry"),"--root",tmp],tmp);
  try{
    const root=(await s.api("start")).entries[0].path;
    const notebook=root+"/notebook.rs";
    const initial=await s.api("open",{path:notebook});
    const result=await s.api("run_all",{path:notebook,revision:initial.revision});
    assert.equal(result.ok,true,JSON.stringify(result));
    assert.deepEqual(result.activity.map(x=>x.status),["ran","ran","ran"],JSON.stringify(result));
    assert.equal(fs.readFileSync(path.join(tmp,"summary.txt"),"utf8"),"total=22\n");
    assert.match(result.cells[2].output.stdout,/Total: 22/);
    fs.unlinkSync(path.join(tmp,"summary.txt"));
    fs.writeFileSync(path.join(tmp,"measurements.txt"),"3\n4\n");
    const refreshed=await s.api("run_all",{path:notebook,revision:initial.revision});
    assert.deepEqual(refreshed.activity.map(x=>x.status),["ran","ran","ran"]);
    assert.equal(fs.readFileSync(path.join(tmp,"summary.txt"),"utf8"),"total=7\n");

    fs.writeFileSync(path.join(tmp,"support","summary.rs"),"pub fn total(_: &[i32]) -> i32 { 33 }\n");
    const edited=await s.api("run_with_prerequisites",{path:notebook,revision:initial.revision,cell:3});
    assert.equal(edited.ok,true,JSON.stringify(edited));
    assert.match(edited.cells[2].output.stdout,/Total: 33/);
    assert.deepEqual(edited.activity.map(x=>x.status),["ran","ran"]);
    const cli=spawnSync(binary,[file,"cells"],{encoding:"utf8",cwd:os.tmpdir()});
    assert.equal(cli.status,0,cli.stderr);
    assert.match(cli.stdout,/Read/);
    const version=spawnSync(binary,["--version"],{encoding:"utf8",cwd:os.tmpdir()});
    assert.equal(version.stdout.trim(), `Workbench Lab ${require("../package.json").version}`);
  }finally{await s.close();fs.rmSync(tmp,{recursive:true,force:true});}
});
