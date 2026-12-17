"use strict";
const {test} = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const {boot} = require("./support/lab.cjs");

test("file creation, optional text edits, rename, trash, restore and scoped paths", async () => {
  const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"rnb-files-"));
  const root=path.join(tmp,"workspace"); fs.mkdirSync(root);
  const state=path.join(tmp,"registry"); const outside=path.join(tmp,"private.txt"); fs.writeFileSync(outside,"outside");
  const tab=await boot(["--state-dir",state,"--root",root,"--text-edit"]);
  try {
    const api=tab.api;
    const {entries}=await api("start"); const mount=entries[0].path;
    const docs=await api("create_path",{path:mount,name:"notes",kind:"folder"});
    const md=await api("create_path",{path:docs.path,name:"today.md",kind:"file"});
    const first=await api("open",{path:md.path});
    assert.equal(first.editable,true);
    await api("save",{path:md.path,revision:first.revision,source:"# Today\n"});
    await assert.rejects(api("save",{path:md.path,revision:first.revision,source:"lost edit"}),/changed/);
    await assert.rejects(api("create_path",{path:docs.path,name:"today.md",kind:"file"}),/exist/);
    const txt=await api("create_path",{path:docs.path,name:"scratch.txt",kind:"file"});
    await assert.rejects(api("rename_path",{path:txt.path,name:"today.md"}),/exist/);
    const renamed=await api("rename_path",{path:md.path,name:"tomorrow.md"});
    assert.equal(fs.readFileSync(path.join(root,"notes","tomorrow.md"),"utf8"),"# Today\n");
    const dropped=await api("trash_path",{path:renamed.path});
    assert.equal(fs.existsSync(path.join(root,"notes","tomorrow.md")),false);
    const replacement=await api("create_path",{path:docs.path,name:"tomorrow.md",kind:"file"});
    await assert.rejects(api("restore_path",{id:dropped.id}),/exist/);
    await api("trash_path",{path:replacement.path});
    await api("restore_path",{id:dropped.id});
    assert.equal(fs.readFileSync(path.join(root,"notes","tomorrow.md"),"utf8"),"# Today\n");
    await assert.rejects(api("create_path",{path:mount,name:"../private.txt",kind:"file"}),/name/);
    await assert.rejects(api("trash_path",{path:mount}),/registered root/);
    fs.symlinkSync(outside,path.join(root,"link.txt"));
    await assert.rejects(api("open",{path:mount+"/link.txt"}),/Symlink/);
    assert.equal(fs.readFileSync(outside,"utf8"),"outside");
  }finally{await tab.close();}
  const plain=await boot(["--state-dir",state,"--read-only-text"]);
  try{
    const start=await plain.api("start");
    const file=start.entries[0].path+"/notes/tomorrow.md";
    const opened=await plain.api("open",{path:file});
    assert.equal(opened.editable,false);
    await assert.rejects(plain.api("save",{path:file,revision:opened.revision,source:"no"}),/editing is disabled/);
  }finally{await plain.close();fs.rmSync(tmp,{recursive:true,force:true});}
});
