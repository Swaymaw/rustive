"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const {boot} = require("./lab_support.cjs");

const producer = 'let mut file = std::fs::File::open("letters.txt")?;\nlet weights = vec![10_i32, 4];\nlet predict = move |x: i32| weights[0] + x;';
const consumer = (count, x) => `let mut bytes = [0u8; ${count}];
file.read_exact(&mut bytes)?;
println!("{}:{}", std::str::from_utf8(&bytes)?, predict(${x}));`;

async function fixture(t, filename, source, setup, kernel) {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(),"wb-native-"));
  const root = path.join(tmp,"project");
  fs.mkdirSync(root);
  fs.mkdirSync(path.dirname(path.join(root,filename)),{recursive:true});
  fs.writeFileSync(path.join(root,filename),source);
  if(setup) setup(root);
  const args=["--state-dir",path.join(tmp,"state"),"--root",root];
  if(kernel) args.push("--kernel",path.join(root,kernel));
  let server;
  t.after(async()=>{
    try{await server?.close();}finally{fs.rmSync(tmp,{recursive:true,force:true});}
  });
  server=await boot(args,tmp);
  const start=await server.api("start");
  const file=start.entries[0].path+"/"+filename;
  const standard=kernel?start.kernels.find(k=>k.id!=="std").id:"std";
  assert.deepEqual(start.kernels.map(k=>k.id),kernel?["std",standard]:["std"]);
  let state=await server.api("open",{path:file});
  assert.equal(state.ok,true,JSON.stringify(state));
  assert.equal(state.kernel,standard);
  assert.match(state.resident.mode,/native rust/i);
  const compatible=await server.api("open",{path:file,kernel:"native:"+standard});
  assert.equal(compatible.kernel,standard);
  assert.equal(compatible.resident.generation,state.resident.generation);
  return {
    get state(){return state;},
    async action(kind, data={}){
      state=await server.api(kind,{path:file,kernel:state.kernel,revision:state.revision,...data});
      assert.equal(state.ok,true,JSON.stringify(state));
      return state;
    }
  };
}

test("unchanged Rust File and capturing closure survive independently recompiled cells",async t=>{
  const book=await fixture(t,"standard.rs",`use std::io::Read;
fn main() -> Result<(), Box<dyn std::error::Error>> {
// %% Load
${producer}
// %% Read
${consumer(2,3)}
Ok(())
}
`, root=>fs.writeFileSync(path.join(root,"letters.txt"),"ABCDEFGH"));
  const out=()=>book.state.cells[1].output;
  const runs=()=>book.state.cells[0].resident_stats.runs;
  await book.action("run",{cell:2});
  assert.match(out().stderr,/missing or stale/i);
  assert.equal(runs(),0);
  await book.action("run",{cell:1});
  assert.deepEqual(book.state.activity,[{cell:1,status:"ran"}],JSON.stringify(book.state));
  await book.action("run",{cell:2});
  assert.equal(out().stdout.trim(),"AB:13",JSON.stringify(book.state));
  const save=source=>book.action("save_cell",{cell:2,source});
  await save(consumer(1,42)+"\nOk(())");
  await book.action("run",{cell:2});
  assert.equal(out().stdout.trim(),"C:52",JSON.stringify(book.state));
  // Compile errors do not call the previous producer or advance its File.
  await save('let broken: usize = "not Rust-typed";\nOk(())');
  await book.action("run",{cell:2});
  assert.equal(book.state.activity[0].status,"failed");
  await save(consumer(2,5)+"\nOk(())");
  await book.action("run",{cell:2});
  assert.equal(out().stdout.trim(),"DE:15",JSON.stringify(book.state));
  assert.equal(runs(),1);
  await book.action("save_cell",{cell:1,source:producer.replace("10_i32","100_i32")});
  assert.equal(book.state.cells[1].stale,true);
  await book.action("run",{cell:2});
  assert.match(out().stderr,/missing or stale/i);
  assert.equal(runs(),1);
  await book.action("run_with_prerequisites",{cell:2});
  assert.equal(out().stdout.trim(),"AB:105",JSON.stringify(book.state));
  assert.equal(runs(),2);
  const epoch=book.state.resident.generation;
  await book.action("reset");
  assert.notEqual(book.state.resident.generation,epoch);
  await book.action("run",{cell:2});
  assert.match(out().stderr,/missing or stale/i);
});

test("Cargo kernel owns an opaque type from an ordinary aliased path dependency",async t=>{
  const book=await fixture(t,"book.rs",`fn main() {
// %% Create
use crate_alias::Counter;
let mut counter = Counter::new(11);
// %% Read
println!("{}", counter.next());
}
`,root=>{
    fs.mkdirSync(path.join(root,"helper","src"),{recursive:true});
    fs.mkdirSync(path.join(root,"src"));
    fs.writeFileSync(path.join(root,"src","main.rs"),"fn main() {}\n");
    fs.writeFileSync(path.join(root,"Cargo.toml"),'[package]\nname="validation-project"\nversion="0.1.0"\nedition="2021"\n[dependencies]\ncrate_alias={package="owned-token",path="helper"}\n');
    fs.writeFileSync(path.join(root,"helper","Cargo.toml"),'[package]\nname="owned-token"\nversion="0.1.0"\nedition="2021"\n');
    fs.writeFileSync(path.join(root,"helper","src","lib.rs"),'pub struct Counter(u32); impl Counter {pub fn new(x:u32)->Self{Self(x)} pub fn next(&mut self)->u32{self.0+=1;self.0}}');
  },"Cargo.toml");
  await book.action("run",{cell:1});
  await book.action("run",{cell:2});
  assert.equal(book.state.cells[1].output.stdout.trim(),"12",JSON.stringify(book.state));
  await book.action("save_cell",{cell:2,source:'println!("{}", counter.next() + 100);'});
  await book.action("run",{cell:2});
  assert.equal(book.state.cells[1].output.stdout.trim(),"113",JSON.stringify(book.state));
  assert.equal(book.state.cells[0].resident_stats.runs,1);
});

test("Cargo-selected Candle retains exact tensor without a Workbench feature",{skip:process.env.RNB_TEST_NATIVE_CANDLE!=="1",timeout:360_000},async t=>{
  const example=path.join(__dirname,"../examples/candle");
  const original=fs.readFileSync(path.join(example,"src/main.rs"),"utf8").replace(/^\/\/ workbench: native\n/,"");
  const book=await fixture(t,"src/main.rs",original,root=>{
    fs.copyFileSync(path.join(example,"Cargo.toml"),path.join(root,"Cargo.toml"));
    fs.copyFileSync(path.join(example,"Cargo.lock"),path.join(root,"Cargo.lock"));
  },"Cargo.toml");
  await book.action("run",{cell:1});
  assert.equal(book.state.cells[0].cached,true,JSON.stringify(book.state));
  for(const [row,col,expected] of [[0,0,20],[0,3,29],[1,1,68]]){
    await book.action("save_cell",{cell:2,source:`println!("{}", c.get(${row})?.get(${col})?.to_scalar::<f32>()?);\nOk(())`});
    await book.action("run",{cell:2});
    assert.equal(Number(book.state.cells[1].output.stdout.trim()),expected,JSON.stringify(book.state));
    assert.equal(book.state.cells[0].resident_stats.runs,1);
    assert.equal(book.state.cells[0].values ?? null,null);
  }
});

test("browser runs a plain unmarked file in its sole native Standard Rust kernel",async t=>{
  const {chromium}=require(process.env.PLAYWRIGHT_MODULE||"playwright-core");
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"wb-native-ui-"));
  const root=path.join(tmp,"notebooks");
  fs.mkdirSync(root);
  fs.writeFileSync(path.join(root,"plain.rs"),`fn main() {
// %% Prepare
let f=move |x:i32| x+5;
// %% Use
println!("{}", f(7));
}
`);
  let server,browser;
  t.after(async()=>{
    if(browser)await browser.close();
    if(server)await server.close();
    fs.rmSync(tmp,{recursive:true,force:true});
  });
  server=await boot(["--state-dir",path.join(tmp,"state"),"--root",root],tmp);
  browser=await chromium.launch({executablePath:process.env.CHROMIUM,args:["--no-sandbox"]});
  const page=await browser.newPage();
  await page.goto(server.origin);
  await page.locator("#tree button[data-path]").filter({hasText:"notebooks"}).click();
  await page.locator("#tree button[data-path]").filter({hasText:"plain.rs"}).click();
  await page.waitForFunction(()=>document.querySelector("#kernel")?.value==="std");
  assert.deepEqual(await page.locator("#kernel option").evaluateAll(options=>options.map(o=>o.value)),["std"]);
  await page.waitForFunction(()=>document.querySelector("#kernel-indicator")?.textContent.includes("Standalone Rust"));
  await page.getByRole("button",{name:"Run Use",exact:true}).click();
  await page.getByText(/missing or stale/).waitFor();
  await page.getByLabel("Cell actions for Use").click();
  await page.getByRole("button",{name:"Run prerequisites and cell",exact:true}).click();
  await page.locator('.cell[data-number="2"] .outputs').getByText("12",{exact:true}).waitFor({timeout:10000});
  assert.doesNotMatch(fs.readFileSync(path.join(root,"plain.rs"),"utf8"),/workbench:/);
});

test("normal browser cells edit and share inline Rust declarations",async t=>{
  const {chromium}=require(process.env.PLAYWRIGHT_MODULE||"playwright-core");
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"wb-inline-ui-"));
  const root=path.join(tmp,"notebooks");
  fs.mkdirSync(root);
  const file=path.join(root,"inline.rs");
  const defs=`use std::path::PathBuf;
struct Config(PathBuf);
impl Config {
    fn label(&self) -> String { format!("first:{}", self.0.display()) }
}`;
  fs.writeFileSync(file,`fn main() {
// %% Define
${defs}
// %% Create
let config = Config(PathBuf::from("data"));
// %% Display
println!("{}", config.label());
}
`);
  let browser, server;
  t.after(async()=>{
    if(browser) await browser.close();
    if(server) await server.close();
    fs.rmSync(tmp,{recursive:true,force:true});
  });
  server=await boot(["--state-dir",path.join(tmp,"state"),"--root",root],tmp);
  browser=await chromium.launch({executablePath:process.env.CHROMIUM,args:["--no-sandbox"]});
  const page=await browser.newPage();
  await page.goto(server.origin);
  await page.locator("#tree button[data-path]").filter({hasText:"notebooks"}).click();
  await page.locator("#tree button[data-path]").filter({hasText:"inline.rs"}).click();
  const cell=n=>page.locator(`.cell[data-number="${n}"]`);
  const idle=()=>page.waitForFunction(()=>!document.querySelector('button[aria-label="Run Create"]')?.disabled);
  const run=async title=>{
    await page.getByRole("button",{name:`Run ${title}`,exact:true}).click();
    await idle();
  };
  await run("Define");
  await run("Create");
  await run("Display");
  await cell(3).locator(".outputs").getByText("first:data",{exact:true}).waitFor();
  await page.getByRole("button",{name:"Edit Define",exact:true}).click();
  await cell(1).locator("textarea").fill(defs.replace("first:", "second:")+"\n");
  await page.getByRole("button",{name:"Save",exact:true}).click();
  await page.waitForFunction(()=>document.querySelector("#status")?.textContent==="Saved");
  await run("Define");
  await run("Display");
  await cell(3).getByText(/incompatible native types/).waitFor();
  await run("Create");
  await run("Display");
  await cell(3).locator(".outputs").getByText("second:data",{exact:true}).waitFor();
  assert.match(fs.readFileSync(file,"utf8"),/\/\/ %% Define\nuse std::path::PathBuf;/);
  assert.equal(await page.locator("#cells .cell").count(),3);
});
