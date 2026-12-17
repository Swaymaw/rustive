"use strict";
const test=require("node:test"),assert=require("node:assert/strict");
const fs=require("node:fs"),path=require("node:path"),os=require("node:os");
const {boot}=require("./support/lab.cjs");
const {chromium}=require(process.env.PLAYWRIGHT_MODULE||"playwright-core");

test("line editing commands preserve trailing lines and multibyte text",async()=>{
  const {lineEdit}=await import("../lab_static/editor.mjs");
  const original="東京\n    let n = 3;\nlast";
  const commented=lineEdit(original,3,18,"comment");
  assert.equal(commented.value,"東京\n    // let n = 3;\nlast");
  const uncommented=lineEdit(commented.value,commented.a,commented.b,"comment");
  assert.equal(uncommented.value,original);
  assert.equal(lineEdit("aa\nbb\ncc",3,6,"duplicate-down").value,"aa\nbb\nbb\ncc");
  assert.equal(lineEdit("aa\nbb",4,4,"delete").value,"aa");
  assert.equal(lineEdit("only",0,0,"delete").value,"");
});
test("browser editor shortcuts and saved redo stay per-cell",async()=>{
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"workbench09-editor-"));
  const root=path.join(tmp,"project");fs.mkdirSync(root);
  const file=path.join(root,"test.rs");
  fs.writeFileSync(file,'fn main() {\n// %% First\nprintln!("one");\n// %% Second\nprintln!("two");\n}\n');
  const lab=await boot(["--root",root,"--state-dir",path.join(tmp,"state")],tmp);
  let browser;
  try{
    browser=await chromium.launch({executablePath:process.env.CHROMIUM,args:["--no-sandbox"]});
    const page=await browser.newPage();
    const errors=[];page.on("pageerror",e=>errors.push(e.message));
    await page.goto(lab.url);
    await page.locator("#tree button[data-path]").filter({hasText:"project"}).click();
    await page.locator("#tree button[data-path]").filter({hasText:"test.rs"}).click();
    const edit=title=>page.getByRole("button",{name:"Edit "+title,exact:true}).click();
    const input=page.getByLabel("Cell Rust source");
    await edit("First");
    await input.fill('println!("edited");\n');
    await input.evaluate(e=>e.setSelectionRange(0,0)); // Control+Home is not "start of text" on macOS
    await input.press("Control+/");
    assert.match(await input.inputValue(),/^\/\/ println!/);
    await input.press("Control+z");
    assert.equal(await input.inputValue(),'println!("edited");\n');
    await input.press("Control+Shift+z");
    assert.match(await input.inputValue(),/^\/\/ println!/);
    await input.press("Control+z");
    await input.press("Home");
    await input.press("Alt+Shift+ArrowDown");
    assert.equal((await input.inputValue()).match(/edited/g).length,2);
    await input.press("Control+Shift+k");
    assert.equal((await input.inputValue()).match(/edited/g).length,1);
    await input.evaluate(e=>e.setSelectionRange(0,0)); // Control+Home is not "start of text" on macOS
    await input.press("Tab");
    assert.match(await input.inputValue(),/^ {4}/);
    await input.press("Shift+Tab");
    assert.match(await input.inputValue(),/^println!/);
    await input.press("Control+s");
    await page.waitForFunction(()=>document.querySelector("#status").textContent==="Saved");
    await edit("Second");
    await input.fill('println!("second edit");\n');
    await input.press("Control+s");
    await page.waitForFunction(()=>document.querySelector("#status").textContent==="Saved");
    await edit("First");
    await input.press("Control+z");
    await page.waitForFunction(()=>document.querySelector("#status").textContent==="Undid edit in First");
    assert.match(await input.inputValue(),/one/);
    await input.press("Control+Shift+z");
    await page.waitForFunction(()=>document.querySelector("#status").textContent==="Redid edit in First");
    assert.match(await input.inputValue(),/edited/);
    assert.match(fs.readFileSync(file,"utf8"),/second edit/);
    assert.deepEqual(errors,[]);
  }finally{if(browser)await browser.close();await lab.close();fs.rmSync(tmp,{recursive:true,force:true});}
});
