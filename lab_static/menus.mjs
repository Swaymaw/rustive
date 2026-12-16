"use strict";

function dismissMenus(except=null){
  for(const menu of document.querySelectorAll(".menu[open],.file-menu[open],.cell-menu[open]")) {
    if(menu!==except)menu.open=false;
  }
}
document.addEventListener("pointerdown",e=>{
  dismissMenus(e.target.closest?.(".menu,.file-menu,.cell-menu"));
});
document.addEventListener("toggle",e=>{
  if(e.target.open&&e.target.matches?.(".menu,.file-menu,.cell-menu"))dismissMenus(e.target);
},true);
document.addEventListener("keydown",e=>{
  if(e.key!=="Escape"||document.querySelector("dialog[open]"))return;
  const open=document.querySelector(".menu[open],.file-menu[open],.cell-menu[open]");
  if(open){dismissMenus();open.querySelector("summary")?.focus();}
});
