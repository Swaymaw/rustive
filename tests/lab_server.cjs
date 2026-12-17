"use strict";
// Access token, concurrent requests and Interrupt at the HTTP boundary.
const test=require("node:test");
const assert=require("node:assert/strict");
const fs=require("node:fs");
const os=require("node:os");
const path=require("node:path");
const {boot}=require("./support/lab.cjs");

test("the page needs the printed token once, then a same-site cookie",async()=>{
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"rnb-access-"));
  const lab=await boot(["--state-dir",path.join(tmp,"state"),"--root",tmp]);
  try{
    const bare=await fetch(lab.origin+"/");
    assert.equal(bare.status,403);
    assert.doesNotMatch(await bare.text(),new RegExp(lab.token),"a tokenless page must not leak the token");
    const wrong=await fetch(lab.origin+"/?token=00");
    assert.equal(wrong.status,403);
    const page=await fetch(lab.url);
    assert.equal(page.status,200);
    const cookie=page.headers.get("set-cookie");
    assert.match(cookie,/HttpOnly/);
    assert.match(cookie,/SameSite=Strict/);
    const again=await fetch(lab.origin+"/",{headers:{Cookie:cookie.split(";")[0]}});
    assert.equal(again.status,200,"a reload with the cookie works without the token in the URL");
    // Static assets carry no secrets and load without credentials.
    assert.equal((await fetch(lab.origin+"/lab.js")).status,200);
    const api=await fetch(lab.origin+"/api",{method:"POST",headers:{"Content-Type":"application/json","Origin":lab.origin,"Cookie":cookie.split(";")[0]},body:'{"action":"start"}'});
    assert.equal(api.status,403,"the API needs the token header, not only the cookie");
    await assert.rejects(lab.api("no_such_action"),/Unknown Lab action/);
  }finally{await lab.close();fs.rmSync(tmp,{recursive:true,force:true});}
});

test("a long cell does not block browsing, and Interrupt stops it",{timeout:240000},async()=>{
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"rnb-interrupt-"));
  fs.writeFileSync(path.join(tmp,"slow.rs"),`fn main() {
// %% Setup
let count = 41usize;
// %% Forever
loop { std::thread::sleep(std::time::Duration::from_millis(5)); }
// %% After
println!("{}", count + 1);
}
`);
  const lab=await boot(["--state-dir",path.join(tmp,"state"),"--root",tmp]);
  try{
    const root=(await lab.api("start")).entries[0].path;
    const note=root+"/slow.rs";
    let st=await lab.api("open",{path:note});
    st=await lab.api("run",{path:note,revision:st.revision,cell:1});
    assert.equal(st.ok,true,st.error);
    const running=lab.api("run_all",{path:note,revision:st.revision});
    // While the notebook is busy, other requests still answer promptly.
    const started=Date.now();
    await lab.api("tree",{path:""});
    assert.ok(Date.now()-started<5000,"tree must not wait for the running cell");
    let interrupted=false;
    for(let i=0;i<600&&!interrupted;i++){
      interrupted=(await lab.api("interrupt",{path:note})).interrupted;
      if(!interrupted)await new Promise(r=>setTimeout(r,50));
    }
    assert.ok(interrupted,"the running request was registered for Interrupt");
    const stopped=await running;
    assert.match(JSON.stringify(stopped),/Interrupted/);
    assert.ok(!stopped.activity.some(a=>a.cell===3),"Run all stops at the interrupted cell");
    // The Lab stays usable and nothing is left registered as running.
    assert.equal((await lab.api("interrupt",{path:note})).interrupted,false);
    st=await lab.api("open",{path:note});
    assert.equal(st.ok,true);
  }finally{await lab.close();fs.rmSync(tmp,{recursive:true,force:true});}
});
