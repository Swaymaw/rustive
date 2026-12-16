"use strict";
const test=require("node:test"),assert=require("node:assert/strict");
const fs=require("node:fs"),path=require("node:path"),os=require("node:os");
const {boot}=require("./lab_support.cjs");
const {chromium}=require(process.env.PLAYWRIGHT_MODULE||"playwright-core");

test("the generic setup dialog chains install and sign-in and only enables on success",async()=>{
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"workbench09-setup-browser-"));
  const lab=await boot(["--state-dir",path.join(tmp,"state")],tmp);
  let browser;
  try{
    browser=await chromium.launch({executablePath:process.env.CHROMIUM,args:["--no-sandbox"]});
    const page=await browser.newPage();
    const errors=[];page.on("pageerror",e=>errors.push(e.message));
    const id="setup-fixture", requests=[];
    let phase="not_installed", loginComplete=false;
    const extension={id,name:"Fixture Provider",description:"Test setup",command:true,external:true,setup:true,enabled:false};
    await page.route("**/api",async route=>{
      const req=route.request().postDataJSON();
      if(req.action==="theme"){
        const upstream=await route.fetch(), data=await upstream.json();
        data.extensions=[extension];
        await route.fulfill({response:upstream,json:data});return;
      }
      if(req.action==="extension_enable"){
        assert.equal(phase,"ready");assert.equal(req.id,id);
        requests.push(["enable",null]);
        await route.fulfill({json:{ok:true,theme:{extensions:{[id]:true}},extensions:[{...extension,enabled:true}]}});return;
      }
      if(req.action!=="extension_setup"){await route.continue();return;}
      assert.equal(req.id,id);
      assert.deepEqual(Object.keys(req).sort(),req.operation==="cancel"?["action","id","operation"]:["action","confirm","id","operation"]);
      requests.push([req.operation,req.confirm]);
      if(req.operation==="install"){
        phase="installing";
        await route.fulfill({json:{ok:true,id,phase}});return;
      }
      if(req.operation==="login")phase="waiting";
      else if(req.operation==="cancel")phase="needs_login";
      else if(phase==="installing")phase="needs_login";
      else if(phase==="waiting"&&loginComplete)phase="ready";
      await route.fulfill({json:{ok:true,id,phase,...phase==="waiting"?{code:"ABCD-EFGH",url:"https://github.com/login/device"}:{}}});
    });
    await page.goto(lab.origin);
    await page.locator("#settings").click();
    await page.getByRole("button",{name:"Set up Fixture Provider"}).click();
    const dialog=page.getByRole("dialog",{name:"Connect Fixture Provider"});
    assert.deepEqual(requests.filter(x=>x[0]!=="status"),[]);
    await dialog.getByRole("button",{name:"Install and sign in"}).click();
    await dialog.getByRole("textbox",{name:"One-time code"}).waitFor();
    assert.equal(await dialog.getByRole("textbox",{name:"One-time code"}).inputValue(),"ABCD-EFGH");
    assert.equal(await dialog.getByRole("link",{name:/open sign-in/iu}).getAttribute("href"),"https://github.com/login/device");
    assert.equal(await dialog.locator('input[type="password"]').count(),0);
    assert.deepEqual(requests.filter(x=>x[0]!=="status"),[["install",true],["login",true]]);
    await dialog.getByRole("button",{name:"Cancel setup"}).click();
    await dialog.waitFor({state:"hidden"});
    assert.deepEqual(requests.at(-1),["cancel",undefined]);
    assert.equal(await page.locator('#extension-list input[data-id="setup-fixture"]').isChecked(),false);
    await page.getByRole("button",{name:"Set up Fixture Provider"}).click();
    await dialog.getByRole("button",{name:"Sign in",exact:true}).click();
    await dialog.getByRole("textbox",{name:"One-time code"}).waitFor();
    loginComplete=true;
    await page.waitForFunction(()=>document.querySelector('#extension-list input[data-id="setup-fixture"]').checked);
    await dialog.getByRole("button",{name:"Done"}).click();
    await dialog.waitFor({state:"hidden"});
    assert.deepEqual(requests.at(-1),["enable",null]);
    assert.deepEqual(errors,[]);
  }finally{if(browser)await browser.close();await lab.close();fs.rmSync(tmp,{recursive:true,force:true});}
});
