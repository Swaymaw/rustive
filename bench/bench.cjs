"use strict";
const fs=require("node:fs");
const path=require("node:path");
const os=require("node:os");
const {performance}=require("node:perf_hooks");
const assert=require("node:assert/strict");
const {boot}=require("../tests/lab_support.cjs");

function dist(ms){
  const sorted=[...ms].sort((a,b)=>a-b);
  const at=p=>Number(sorted[Math.max(0,Math.ceil(sorted.length*p)-1)].toFixed(2));
  return {n:ms.length, median:at(.50),p95:at(.95),min:at(0),max:at(1)};
}
const code=`fn main() {
// %% Load
let values: Vec<u32> = std::fs::read_to_string("data.txt").unwrap().split_whitespace().map(|v|v.parse().unwrap()).collect();
// %% Parameters
let cutoff = 25u32;
// %% Filter
let picked = values.iter().copied().filter(|&n|n >= cutoff).collect::<Vec<_>>();
// %% Count
let result = (picked.len(), picked.iter().map(|&n|n as u64).sum::<u64>());
// %% [md] Experiment
/* rnb:markdown
Run the report under several thresholds.
*/
// %% Report
println!("{} {}", result.0, result.1);
}
`;
function rss(pid){
  try{
    const kb=fs.readFileSync("/proc/"+pid+"/status","utf8").match(/^VmRSS:\s+(\d+) kB/m);
    return kb?Number((Number(kb[1])/1024).toFixed(2)):null;
  }catch{ return null; }
}
async function sample(items){
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"rnb-bench-"));
  const data=Array.from({length:items},(_,i)=>String((i*17)%100));
  const input=path.join(tmp,"data.txt");fs.writeFileSync(input,data.join(" ")+"\n");
  const file=path.join(tmp,"notebook.rs");fs.writeFileSync(file,code);
  const startup=performance.now();
  const lab=await boot(["--state-dir",path.join(tmp,"settings"),"--notebook",file],tmp);
  const startMs=performance.now()-startup;
  async function call(action,data){
    const begin=performance.now();
    const res=await fetch(lab.origin+"/api",{method:"POST",headers:{
      "Content-Type":"application/json","Origin":lab.origin,"X-Rnb-Token":lab.token},
      body:JSON.stringify({action,...data})});
    const body=await res.text();const ms=performance.now()-begin;
    const out=JSON.parse(body);
    assert.equal(res.ok,true,body);
    assert.equal(out.ok,true,body);
    return {out,ms,bytes:Buffer.byteLength(body)};
  }
  try{
    const init=(await call("start")).out;
    const p=init.entries[0].path;
    let rev=(await call("open",{path:p})).out.revision;
    const stateTimes=[];
    for(let i=0;i<20;i++)stateTimes.push((await call("open",{path:p})).ms);
    const cold=await call("run_all",{path:p,revision:rev});
    assert.deepEqual(cold.out.activity.map(v=>v.cell),[1,2,3,4,6]);
    const warmTimes=[];let bytes=0;
    for(let i=0;i<20;i++){
      const r=await call("run",{path:p,revision:rev,cell:6});
      assert.equal(r.out.activity.filter(a=>a.status==="reused").length,4);
      warmTimes.push(r.ms);bytes=r.bytes;
    }
    const all=[];
    for(let i=0;i<8;i++)all.push((await call("run_all",{path:p,revision:rev})).ms);
    const tune=[];
    for(let i=0;i<3;i++){
      const begin=performance.now();
      const saved=await call("save",{path:p,revision:rev,source:code.replace("25u32",(26+i)+"u32")});
      rev=saved.out.revision;
      const r=await call("run",{path:p,revision:rev,cell:6});
      assert.deepEqual(r.out.activity.filter(a=>a.status==="reused").map(a=>a.cell),[1]);
      tune.push(performance.now()-begin);
    }
    return {items,input_bytes:fs.statSync(input).size,startup_ms:Number(startMs.toFixed(2)),
      cold_run_all_ms:Number(cold.ms.toFixed(2)),open:dist(stateTimes),warm_report:dist(warmTimes),
      warm_run_all:dist(all),edit_and_report:dist(tune),warm_response_bytes:bytes,server_rss_after_mib:rss(lab.pid)};
  }finally{await lab.close();fs.rmSync(tmp,{recursive:true,force:true});}
}
(async()=>{
  const results=[];
  for(const size of [4096,100000])results.push(await sample(size));
  const out={platform:process.platform,arch:process.arch,node:process.version,cpu:os.cpus()[0]?.model||"unknown",
    logical_available:os.availableParallelism(),kernel:os.release(),measured_at:new Date().toISOString(),results};
  console.log(JSON.stringify(out,null,2));
})().catch(err=>{console.error(err);process.exitCode=1;});
