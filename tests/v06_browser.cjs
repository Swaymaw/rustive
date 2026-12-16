"use strict";
const test=require("node:test");
const assert=require("node:assert/strict");
const fs=require("node:fs");
const os=require("node:os");
const path=require("node:path");
const {boot}=require("./lab_support.cjs");
const {chromium}=require(process.env.PLAYWRIGHT_MODULE||"playwright-core");
const t=(page,id,part)=>page.waitForFunction(([id,part])=>document.querySelector(id)?.textContent.includes(part),[id,part],{timeout:120000});

test("visual paths, discovery, Markdown, Shift Enter, Run All, arrows and notebook undo",async()=>{
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"rnb06-ui-"));
  const root=path.join(tmp,"my-project");fs.mkdirSync(path.join(root,"example-kernel"),{recursive:true});
  fs.mkdirSync(path.join(root,"example-kernel","src"));
  fs.writeFileSync(path.join(root,"example-kernel","Cargo.toml"),'[package]\nname="discovered"\nversion="0.1.0"\nedition="2021"\n');
  fs.writeFileSync(path.join(root,"example-kernel","src","lib.rs"),'pub fn hello()->u32{7}');
  const notebook=path.join(root,"notebook.rs");
  fs.writeFileSync(notebook,`fn main() {
// %% Inputs
let value = 4;
// %% Report
println!("value={value}");
// %% Independent
println!("independent");
}
`);
  fs.writeFileSync(path.join(root,"settings.ini"),"enabled=true\n");
  const lab=await boot(["--state-dir",path.join(tmp,"registry")],tmp);
  let browser;
  try {
    browser=await chromium.launch({executablePath:process.env.CHROMIUM,args:["--no-sandbox"],headless:true});
    const page=await browser.newPage({viewport:{width:1200,height:860}});
    const errors=[];page.on("pageerror",e=>errors.push(e.message));
    await page.goto(lab.origin);
    await t(page,"#status","kernels available");
    await page.getByRole("button",{name:"Open Path",exact:true}).click();
    await page.locator("#picker-location").waitFor({state:"visible"});
    await page.getByRole("button",{name:"Launch folder",exact:true}).click();
    await page.locator("#picker-items").getByRole("button",{name:/my-project/}).click();
    await t(page,"#picker-location","my-project");
    await page.getByRole("button",{name:"Choose this folder",exact:true}).click();
    await page.locator("#path-dialog").waitFor({state:"hidden"});
    await page.locator("#tree button[data-path]").filter({hasText:"my-project"}).click();
    await page.locator("#tree button[data-path]").filter({hasText:"notebook.rs"}).click();
    await t(page,"#title","notebook.rs");
    await page.getByLabel("Workspace actions").click();
    await page.getByRole("button",{name:"Register Cargo kernel"}).click();
    await page.locator("#discovered").getByRole("button",{name:/discovered/}).click();
    await page.locator("#path-dialog").waitFor({state:"hidden"});
    assert.match(await page.getByLabel("Kernel",{exact:true}).textContent(),/discovered/);

    await page.getByRole("button",{name:"Edit Inputs",exact:true}).click();
    let inp=page.getByLabel("Cell Rust source",{exact:true});
    await inp.fill('let value = 5;\nprintln!("loaded");\n');
    await inp.press("Shift+Enter");
    await t(page,"#status","Cell 02");
    assert.match(await inp.inputValue(),/println!/);
    assert.match(fs.readFileSync(notebook,"utf8"),/value = 5/);
    await t(page,'.cell[data-number="1"] .rich',"loaded");
    assert.equal(await page.locator('.cell[data-number="2"] .outputs').count(),0);
    await inp.press("Escape");
    await page.locator('.cell[data-number="1"]').hover();
    await page.getByRole("button",{name:"Add Markdown below Inputs",exact:true}).click();
    const md=page.getByLabel("Markdown source",{exact:true});
    await md.fill("# Experiment\n\n**Notes** `/* rust */`\n");
    await t(page,".md-live .rich h3","Experiment");
    await page.getByRole("button",{name:"Save",exact:true}).click();
    await t(page,"#status","Saved");
    assert.match(fs.readFileSync(notebook,"utf8"),/\/\/ %% \[md\]/);
    assert.match(fs.readFileSync(notebook,"utf8"),/\/\/ .*rust/);
    assert.doesNotMatch(fs.readFileSync(notebook,"utf8"),/rnb:markdown/);
    await page.getByRole("button",{name:"Run all",exact:true}).click();
    await t(page,"#status","Ran 01  ·  Ran 03  ·  Ran 04");
    await t(page,'.cell[data-number="3"] .rich',"value=5");
    await page.getByRole("button",{name:"Move Independent up",exact:true}).click();
    await t(page,"#status","Cell moved");
    assert.match(fs.readFileSync(notebook,"utf8"),/%% Independent[\s\S]*%% Report/);
    await page.getByRole("button",{name:"Undo saved change",exact:true}).click();
    await t(page,"#status","Undid move cell");
    assert.match(fs.readFileSync(notebook,"utf8"),/%% Report[\s\S]*%% Independent/);
    await page.getByRole("button",{name:"Undo saved change",exact:true}).click();
    await t(page,"#status","Undid Markdown edit");
    assert.doesNotMatch(fs.readFileSync(notebook,"utf8"),/Experiment/);
    await page.getByRole("button",{name:"Undo saved change",exact:true}).click();
    await t(page,"#status","Undid add cell");
    assert.doesNotMatch(fs.readFileSync(notebook,"utf8"),/\[md\]/);
    await page.locator("#tree button[data-path]").filter({hasText:"settings.ini"}).click();
    await page.getByRole("button",{name:"Edit text",exact:true}).click();
    await page.getByLabel("Text source",{exact:true}).fill("[run]\nenabled=false\n");
    await page.getByRole("button",{name:"Save",exact:true}).click();
    await t(page,"#status","Saved");
    assert.match(fs.readFileSync(path.join(root,"settings.ini"),"utf8"),/enabled=false/);
    await page.getByRole("button",{name:"Undo saved change",exact:true}).click();
    await t(page,"#status","Undid text edit");
    assert.match(fs.readFileSync(path.join(root,"settings.ini"),"utf8"),/enabled=true/);
    await page.setViewportSize({width:390,height:850});
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    assert.deepEqual(errors,[]);
  }finally{if(browser)await browser.close();await lab.close();fs.rmSync(tmp,{recursive:true,force:true});}
});
