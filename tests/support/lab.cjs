"use strict";
const {spawn} = require("node:child_process");
const path = require("node:path");
const {once} = require("node:events");
const ROOT=path.resolve(__dirname,"..","..");
async function boot(args=[],cwd=ROOT){
  const bin=process.env.RNB_BINARY||path.join(ROOT,"target","debug",process.platform==="win32"?"workbench-lab.exe":"workbench-lab");
  // Share one compiled dependency cache across test Labs and cargo tests.
  const env={...process.env,WORKBENCH_CACHE_DIR:process.env.WORKBENCH_CACHE_DIR||path.join(ROOT,"target","test-env-cache")};
  const child=spawn(bin,["lab","--port","0",...args],{stdio:["ignore","pipe","pipe"],cwd,env});
  let errors="",line="";
  child.stderr.on("data",s=>errors+=s);
  const url=await new Promise((resolve,reject)=>{
    const timer=setTimeout(()=>{child.kill();reject(new Error("Lab did not start: "+errors));},18000);
    child.once("error",e=>{clearTimeout(timer);reject(e);});
    child.once("exit",code=>{clearTimeout(timer);reject(new Error("Lab exited: "+code+" "+errors));});
    child.stdout.on("data",chunk=>{
      line+=chunk; const m=line.match(/http:\/\/127\.0\.0\.1:\d+\/\?token=[a-f\d]+/);
      if(m){clearTimeout(timer);resolve(m[0]);}
    });
  });
  const origin=new URL(url).origin;
  const page=await(await fetch(url)).text();
  const token=page.match(/name="rnb-token" content="([a-f\d]+)"/)[1];
  async function api(action,data={}){
    const result=await fetch(origin+"/api",{method:"POST",headers:{"Content-Type":"application/json","Origin":origin,"X-Rnb-Token":token},body:JSON.stringify({action,...data})});
    const json=await result.json();
    if(!result.ok)throw new Error(json.error);
    return json;
  }
  async function close(){
    if(child.exitCode!==null||child.signalCode!==null)return;
    const done=once(child,"exit");child.kill("SIGTERM");await done;
  }
  return {origin,url,token,api,close,pid:child.pid};
}
module.exports={boot,ROOT};
