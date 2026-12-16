"use strict";
const test=require("node:test"), assert=require("node:assert/strict");
const fs=require("node:fs"),path=require("node:path"),os=require("node:os");
const {spawnSync}=require("node:child_process");
const {setTimeout:delay}=require("node:timers/promises");
const {boot}=require("./lab_support.cjs");

async function waitFor(api,id,accept) {
  for(let i=0;i<100;i++){
    const state=await api("extension_setup",{id,operation:"status"});
    if(accept(state))return state;
    if(state.phase==="failed")throw Error(JSON.stringify(state));
    await delay(40);
  }
  throw Error("Provider status did not reach the expected phase");
}

test("provider setup enforces consent, returns only the device code, cancels, and works after restart", async()=>{
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"workbench09-setup-api-"));
  const dir=path.join(tmp,"extensions","fixture");
  fs.mkdirSync(dir,{recursive:true});
  const name=process.platform==="win32"?"fixture.exe":"fixture";
  const source=path.join(tmp,"fixture.rs");
  const id="device-fixture";
  fs.writeFileSync(source,`use std::{fs,time::Duration};
fn main(){
  let a=std::env::args().skip(1).collect::<Vec<_>>();
  let profile=std::path::PathBuf::from(std::env::var_os("WORKBENCH_FIXTURE_HOME").unwrap());
  assert!(std::env::var_os("GITHUB_TOKEN").is_none());
  if a==["login","--device-code"] {
    fs::write(profile.join("started"),"yes").unwrap();
    eprintln!("TEST_SECRET_NOT_FOR_BROWSER");
    eprintln!("To authenticate, visit https://wrong.invalid/device and enter code ABCD-1234");
    while !profile.join("authorize").is_file() {
      std::thread::sleep(Duration::from_millis(25));
    }
    println!("Signed in successfully.");
  } else {
    assert_eq!(a[0], "-p");
    println!("Reviewed Rust prompt received");
  }
}
`);
  const built=spawnSync(process.env.RUSTC||"rustc",[source,"-o",path.join(dir,name)],{encoding:"utf8"});
  assert.equal(built.status,0,built.stderr);
  fs.writeFileSync(path.join(dir,"lab-extension.json"),JSON.stringify({
    version:1,id,name:"Device fixture",description:"A local device sign-in fixture.",
    runner:{kind:"command",program:name,args:["-p","{prompt}"]},
    setup:{login:{args:["login","--device-code"],url:"https://github.com/login/device",
      code_prefix:"Enter one-time code:",code_prefix_alternates:["and enter code "],
      success_marker:"Signed in successfully",profile_env:"WORKBENCH_FIXTURE_HOME"}}
  }));
  const state=path.join(tmp,"state"), opts=["--state-dir",state,"--extensions-dir",path.dirname(dir)];
  const profile=path.join(state,"providers",id,"profile");
  let server;
  const oldToken=process.env.GITHUB_TOKEN;
  try{
    process.env.GITHUB_TOKEN="test-token-not-for-provider";
    server=await boot(opts,tmp);
    const a=server.api;
    const ask=(operation,extra={})=>a("extension_setup",{id,operation,...extra});
    const extension=(await a("start")).extensions.find(ext=>ext.id===id);
    assert.equal(extension.setup,true);assert.equal(extension.enabled,false);assert.equal(extension.ready,false);
    assert.equal((await ask("status")).phase,"needs_login");
    await assert.rejects(ask("login"),/Confirm/);
    await assert.rejects(ask("install",{confirm:true}),/already installed/);
    await assert.rejects(a("extension_enable",{id}),/Finish connecting/);
    assert.equal(fs.existsSync(profile),false);
    assert.equal((await ask("login",{confirm:true})).phase,"waiting");
    const challenge=await waitFor(a,id,s=>s.code);
    assert.equal(challenge.code,"ABCD-1234");
    assert.equal(challenge.url,"https://github.com/login/device");
    assert.doesNotMatch(JSON.stringify(challenge),/TEST_SECRET|wrong\.invalid/);
    const t=performance.now();
    assert.equal((await ask("status")).phase,"waiting");
    assert.ok(performance.now()-t<1_000,"polling must not block on authorization");
    await ask("cancel");
    const cancelled=await waitFor(a,id,s=>s.phase==="needs_login");
    assert.match(cancelled.message,/canceled/);
    assert.equal(cancelled.code,undefined);
    assert.equal(fs.existsSync(path.join(profile,".workbench-connected")),false);
    assert.equal((await ask("login",{confirm:true})).phase,"waiting");
    await waitFor(a,id,s=>s.code);
    fs.writeFileSync(path.join(profile,"authorize"),"yes");
    const ready=await waitFor(a,id,s=>s.phase==="ready");
    assert.equal(ready.code,undefined);
    assert.equal((await a("start")).extensions.find(ext=>ext.id===id).enabled,false);
    await a("extension_enable",{id});
    const preview=await a("extension_preview",{id,input:"println!(\"checked Rust\");"});
    const result=await a("extension_run",{ticket:preview.ticket,confirm:true});
    assert.match(result.output,/Reviewed Rust prompt received/);
    await server.close();
    server=await boot(opts,tmp);
    assert.equal((await server.api("extension_setup",{id,operation:"status"})).phase,"ready");
    const saved=(await server.api("start")).extensions.find(ext=>ext.id===id);
    assert.equal(saved.ready,true);assert.equal(saved.enabled,true);
  }finally{
    if(server)await server.close();
    if(oldToken===undefined)delete process.env.GITHUB_TOKEN;else process.env.GITHUB_TOKEN=oldToken;
    fs.rmSync(tmp,{recursive:true,force:true});
  }
});
