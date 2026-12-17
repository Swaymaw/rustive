"use strict";
const assert=require("node:assert/strict");
const fs=require("node:fs");
const os=require("node:os");
const path=require("node:path");
const {test}=require("node:test");
const {boot,ROOT}=require("./support/lab.cjs");
const {chromium}=require(process.env.PLAYWRIGHT_MODULE||"playwright-core");

test("Rust browser: separate kernels, inline highlighting/rustfmt, cells, files, theme and restart",async()=>{
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"rnb-browser-"));
  const notebooks=path.join(tmp,"notebooks");fs.mkdirSync(notebooks);
  const file=path.join(notebooks,"analysis.rs");
  const original=fs.readFileSync(path.join(ROOT,"examples/lab/notebooks/measurements.rs"),"utf8");
  fs.writeFileSync(file,original);
  fs.copyFileSync(path.join(ROOT,"examples/lab/notebooks/measurements.txt"),path.join(notebooks,"measurements.txt"));
  const kernelPaths=["low","high"].map(k=>{
    const dir=path.join(tmp,"external-"+k);fs.cpSync(path.join(ROOT,"examples/lab/kernels",k),dir,{recursive:true});
    return path.join(dir,"Cargo.toml");
  });
  const state=path.join(tmp,"state");
  const oldXdg=process.env.XDG_DATA_HOME;
  process.env.XDG_DATA_HOME=path.join(tmp,"xdg");fs.mkdirSync(process.env.XDG_DATA_HOME);
  const tab=await boot(["--state-dir",state,"--text-edit","--extensions-dir",path.join(ROOT,"examples","extensions")],tmp);
  let browser;
  try{
    browser=await chromium.launch({executablePath:process.env.CHROMIUM,args:["--no-sandbox"],headless:true});
    const page=await browser.newPage({viewport:{width:1280,height:900}});
    const errors=[];page.on("pageerror",e=>errors.push(e.message));
    page.on("dialog",d=>d.accept());
    const text=async(selector,needle,timeout=120000)=>{
      await page.waitForFunction(([selector,needle])=>document.querySelector(selector)?.textContent.includes(needle),[selector,needle],{timeout});
    };
    async function register(name,absolute){
      if(name==="kernel"){
        await page.getByLabel("Workspace actions").click();
        await page.getByRole("button",{name:"Register Cargo kernel"}).click();
      }else await page.getByRole("button",{name:"Open Path",exact:true}).click();
      await page.getByText("Enter a path manually",{exact:true}).click();
      await page.getByLabel("Absolute local path").fill(absolute);
      await page.locator("#confirm-path").click();
      await page.locator("#path-dialog").waitFor({state:"hidden"});
    }
    await page.goto(tab.url);
    await text("#status","1 kernels available");
    // A direct file grant must not expose its neighboring data.
    await register("notebook",file);
    await text("#title","analysis.rs");
    assert.equal(await page.locator("#tree").getByText("measurements.txt").count(),0);
    for(const k of kernelPaths)await register("kernel",k);
    await page.getByLabel("Kernel",{exact:true}).selectOption({label:"threshold_profile · external-low"});
    await text("#kernel-indicator","external-low");
    await page.getByLabel("Cell actions for Report").click();
    await page.getByRole("button",{name:"Run prerequisites and cell",exact:true}).click();
    await text(".rich strong","3");
    await page.getByLabel("Kernel",{exact:true}).selectOption({label:"threshold_profile · external-high"});
    await text("#kernel-indicator","external-high");
    await page.locator('.cell[data-number="3"] .stale-mark').waitFor({state:"visible"});
    await page.getByLabel("Cell actions for Report").click();
    await page.getByRole("button",{name:"Run prerequisites and cell",exact:true}).click();
    await text(".rich strong","1");
    await page.locator('.cell[data-number="3"] .stale-mark').waitFor({state:"hidden"});

    // Reformat a draft without saving, then save and run with the loader cached.
    fs.unlinkSync(path.join(notebooks,"measurements.txt"));
    await page.getByRole("button",{name:"Edit Threshold",exact:true}).click();
    const editor=page.getByLabel("Cell Rust source",{exact:true});
    await editor.fill("let threshold=35u32;\n");
    await text(".editor-shadow .syn-keyword","let");
    await page.getByRole("button",{name:"rustfmt",exact:true}).click();
    await text("#status","Formatted");
    assert.match(await editor.inputValue(),/let threshold = 35u32;/);
    assert.match(fs.readFileSync(file,"utf8"),/threshold = cutoff\(\)/);
    await page.getByRole("button",{name:"Save",exact:true}).click();
    await text("#status","Saved");
    await page.getByRole("button",{name:"Run Threshold",exact:true}).click();
    await text("#status","Ran 02");
    await page.getByRole("button",{name:"Run Report",exact:true}).click();
    await text(".rich strong","2");
    await text("#status","Ran 03");
    assert.match(fs.readFileSync(file,"utf8"),/let threshold = 35u32;/);

    // Formatter for whole notebook and adding/deleting cells.
    await page.getByLabel("Workspace actions").click();
    await page.getByRole("button",{name:"Format notebook",exact:true}).click();
    await text("#status","Formatted and saved");
    await page.getByRole("button",{name:"Add cell",exact:true}).click();
    await page.getByRole("heading",{name:/New cell/}).waitFor();
    await editor.fill('    println!("**new cell**");\n');
    await page.getByRole("button",{name:"Save",exact:true}).click();
    await text("#status","Saved");
    assert.match(fs.readFileSync(file,"utf8"),/\/\/ %% New cell/);
    await page.getByLabel("Cell actions for New cell").click();
    await page.getByRole("button",{name:"Delete cell",exact:true}).click();
    await text("#status","Cell deleted");
    assert.doesNotMatch(fs.readFileSync(file,"utf8"),/\/\/ %% New cell/);

    // Independent folder grant enables file management and Markdown editing.
    await register("notebook",notebooks);
    await page.getByLabel("File actions for notebooks").click();
    await page.getByLabel("Workspace files").getByRole("button",{name:"New file",exact:true}).click();
    await page.getByLabel("Name",{exact:true}).fill("notes.md");
    await page.locator("#file-form").getByRole("button",{name:"Save",exact:true}).click();
    await text("#title","notes.md");
    await page.getByRole("button",{name:"Edit text",exact:true}).click();
    await page.getByLabel("Markdown source",{exact:true}).fill("## Notes\n\n**Markdown**");
    await page.getByRole("button",{name:"Save",exact:true}).click();
    // The draft preview shows formatted Markdown before the save completes.
    await text("#status","Saved");
    await text(".rich strong","Markdown");
    assert.match(fs.readFileSync(path.join(notebooks,"notes.md"),"utf8"),/\*\*Markdown\*\*/);
    await page.locator("#tree button[data-path]").filter({hasText:"notebooks"}).click();
    await page.getByLabel("File actions for notes.md").click();
    assert.equal(await page.locator('details.file-menu[open]').count(),1);
    await page.locator("#title").click();
    assert.equal(await page.locator('details.file-menu[open]').count(),0);
    await page.getByLabel("File actions for notes.md").click();
    await page.keyboard.press("Escape");
    assert.equal(await page.locator('details.file-menu[open]').count(),0);
    await page.getByRole("button",{name:"Copy path for notes.md",exact:true}).click();
    await page.waitForFunction(()=>document.querySelector("#status")?.textContent==="Copied absolute path"||document.querySelector("#copy-dialog")?.open);
    if(await page.locator("#copy-dialog").evaluate(d=>d.open)){
      assert.equal(await page.getByLabel("Absolute file path").inputValue(),fs.realpathSync(path.join(notebooks,"notes.md")));
      await page.getByLabel("Close file path").click();
    }
    if(process.platform==="linux"){
      await page.getByLabel("File actions for notes.md").click();
      await page.getByRole("button",{name:"Delete…",exact:true}).click();
      await text("#status","Moved to system Trash");
      assert.equal(fs.existsSync(path.join(notebooks,"notes.md")),false);
      assert.match(fs.readFileSync(path.join(tmp,"xdg","Trash","files","notes.md"),"utf8"),/Markdown/);
    }
    // Deleting notes.md (Linux only) closes its tab; elsewhere switch back explicitly.
    await page.locator("#tabs").getByRole("button",{name:"analysis.rs",exact:true}).click();
    await text("#title","analysis.rs");
    await page.getByRole("button",{name:"Settings",exact:true}).click();
    const form=page.locator("#theme-form");
    await form.locator('input[name="font_size"]').fill("17");
    await form.locator('input[name="keyword"]').fill("#9e1155");
    await page.getByRole("checkbox",{name:/Local outline/}).check();
    await page.getByRole("button",{name:"Save theme",exact:true}).click();
    await text("#status","Theme saved");
    await page.waitForFunction(()=>getComputedStyle(document.documentElement).fontSize==="17px");
    assert.equal(JSON.parse(fs.readFileSync(path.join(state,"theme.json"),"utf8")).keyword,"#9e1155");
    await page.getByLabel("Cell actions for Report").click();
    await page.getByRole("button",{name:"Local outline",exact:true}).click();
    await page.getByRole("button",{name:"Review prompt",exact:true}).click();
    await text("#extension-preview","Threshold report");
    await page.getByRole("button",{name:"Run reviewed prompt",exact:true}).click();
    await text("#extension-output","Local outline");
    await page.getByLabel("Close extension").click();

    await assert.rejects(tab.api("save_theme",{theme:{keyword:"red; display:none"}}),/#RRGGBB/);
    assert.equal(JSON.parse(fs.readFileSync(path.join(state,"theme.json"),"utf8")).keyword,"#9e1155");
    await page.setViewportSize({width:390,height:844});
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    const denied=await fetch(tab.origin+"/api",{method:"POST",headers:{"Content-Type":"application/json","Origin":"https://elsewhere.invalid","X-Rnb-Token":tab.token},body:'{"action":"start"}'});
    assert.equal(denied.status,403);
    assert.deepEqual(errors,[]);
  }finally{if(browser)await browser.close();await tab.close();}
  const restart=await boot(["--state-dir",state],tmp);
  try{
    const persisted=await restart.api("start");
    assert.equal(persisted.kernels.length,3);
    assert.equal(persisted.entries.length,2);
    assert.equal(persisted.theme.font_size,17);
  }finally{await restart.close();if(oldXdg===undefined)delete process.env.XDG_DATA_HOME;else process.env.XDG_DATA_HOME=oldXdg;fs.rmSync(tmp,{recursive:true,force:true});}
});
