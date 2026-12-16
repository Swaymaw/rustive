"use strict";
const test=require("node:test");
const assert=require("node:assert/strict");
const fs=require("node:fs"), os=require("node:os"), path=require("node:path");
const {spawnSync}=require("node:child_process");
const {boot}=require("./lab_support.cjs");
const {chromium}=require(process.env.PLAYWRIGHT_MODULE||"playwright-core");

test("Copilot reviews the active Rust draft and only explicitly included dependency source",async()=>{
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"rnb08-copilot-"));
  const root=path.join(tmp,"project");
  fs.mkdirSync(root);
  const file=path.join(root,"notebook.rs");
  const original=`fn main() {
// %% Indirect
let base = 9191; // private-indirect
// %% Inputs
let value = base + 1; // optional-dependency-source
// %% Unrelated
println!("private-unrelated");
// %% Report
println!("saved report: {value}");
}
`;
  fs.writeFileSync(file,original);
  const marker=path.join(tmp,"reviewed-prompt");
  const mock=path.join(tmp,"mock.rs");
  const executable=path.join(tmp,"copilot"+(process.platform==="win32"?".exe":""));
  fs.writeFileSync(mock,`fn main(){
    let args=std::env::args().skip(1).collect::<Vec<_>>();
    for flag in ["--available-tools=ask_user","--no-ask-user","--disable-builtin-mcps","--disable-mcp-server=computer-use","--sync-session=off"] {
      assert!(args.iter().any(|a|a==flag), "missing {flag}");
    }
    assert!(std::env::var_os("GITHUB_TOKEN").is_none());
    assert_eq!(args[args.len()-2], "-p");
    let input=args.last().unwrap();
    assert!(!input.contains('@'));
    std::fs::write(${JSON.stringify(marker)}, input).unwrap();
    println!("Mock answer for the selected Rust cell.");
  }`);
  const built=spawnSync(process.env.RUSTC||"rustc", [mock,"-o",executable],{encoding:"utf8"});
  assert.equal(built.status,0,built.stderr);
  const oldBin=process.env.RNB_COPILOT_BIN, oldToken=process.env.GITHUB_TOKEN;
  let server, browser;
  try{
    process.env.RNB_COPILOT_BIN=executable;
    process.env.GITHUB_TOKEN="test-token-not-for-extension";
    server=await boot(["--state-dir",path.join(tmp,"state"),"--root",root],tmp);
    await server.api("save_theme",{theme:{extensions:{copilot:true}}});
    await assert.rejects(server.api("extension_preview",{id:"copilot",input:"@".repeat(5_000)}),/encoded Copilot prompt is too long/);
    assert.equal(fs.existsSync(marker),false);
    browser=await chromium.launch({executablePath:process.env.CHROMIUM,args:["--no-sandbox"],headless:true});
    const page=await browser.newPage({viewport:{width:1200,height:860}});
    const errors=[]; page.on("pageerror",e=>errors.push(e.message));
    await page.goto(server.origin);
    await page.locator("#tree button[data-path]").filter({hasText:"project"}).click();
    await page.locator("#tree button[data-path]").filter({hasText:"notebook.rs"}).click();
    await page.getByRole("button",{name:"Edit Report",exact:true}).click();
    await page.getByLabel("Cell Rust source",{exact:true}).fill('println!("draft report: {value} @local-file");\n');
    await page.getByLabel("Cell actions for Report").click();
    await page.getByRole("button",{name:"GitHub Copilot",exact:true}).click();
    const input=page.locator("#extension-input"), preview=page.locator("#extension-preview"), send=page.locator("#run-extension");
    const initial=await input.inputValue();
    assert.match(initial,/Selected Rust cell 04: Report/);
    assert.match(initial,/draft report: \{value\} @local-file/);
    assert.match(initial,/02 Inputs \(uses value\)/);
    assert.doesNotMatch(initial,/saved report|private-indirect|private-unrelated|optional-dependency-source/);
    await page.locator("#preview-extension").click();
    await preview.waitFor({state:"visible"});
    assert.equal(fs.existsSync(marker),false);
    await page.getByRole("button",{name:"Add direct dependency source",exact:true}).click();
    await preview.waitFor({state:"hidden"});
    assert.equal(await send.isDisabled(),true);
    const combined=await input.inputValue();
    assert.match(combined,/optional-dependency-source/);
    assert.doesNotMatch(combined,/private-indirect|private-unrelated|9191/);
    await input.fill(combined.replace("optional-dependency-source","reviewed dependency"));
    await page.locator("#extension-question").fill("Can this be clearer? @question-file");
    await page.locator("#preview-extension").click();
    await preview.waitFor({state:"visible"});
    const wire=await preview.textContent();
    assert.match(wire,/reviewed dependency/);
    assert.match(wire,/\\u0040local-file/);
    assert.match(wire,/\\u0040question-file/);
    assert.doesNotMatch(wire,/@/);
    assert.equal(fs.existsSync(marker),false);
    await page.getByRole("button",{name:"Send reviewed prompt to GitHub",exact:true}).click();
    await page.locator("#extension-output").waitFor({state:"visible"});
    assert.match(await page.locator("#extension-output").textContent(),/Mock answer/);
    assert.equal(fs.readFileSync(marker,"utf8"),wire);
    assert.equal(fs.readFileSync(file,"utf8"),original);
    assert.deepEqual(errors,[]);
  }finally{
    if(browser)await browser.close();
    if(server)await server.close();
    if(oldBin===undefined)delete process.env.RNB_COPILOT_BIN;else process.env.RNB_COPILOT_BIN=oldBin;
    if(oldToken===undefined)delete process.env.GITHUB_TOKEN;else process.env.GITHUB_TOKEN=oldToken;
    fs.rmSync(tmp,{recursive:true,force:true});
  }
});
