"use strict";

export function element(tag, klass, text) {
  const node = document.createElement(tag);
  if (klass) node.className = klass;
  if (text !== undefined) node.textContent = text;
  return node;
}
function inline(node, text) {
  const tokens = /(`[^`\n]+`|\*\*[^*\n]+\*\*|\*[^*\n]+\*)/g;
  let end = 0;
  for (const m of text.matchAll(tokens)) {
    node.append(document.createTextNode(text.slice(end, m.index)));
    if (m[0][0] === "`") node.append(element("code", "", m[0].slice(1,-1)));
    else if (m[0].startsWith("**")) node.append(element("strong", "", m[0].slice(2,-2)));
    else node.append(element("em", "", m[0].slice(1,-1)));
    end = m.index + m[0].length;
  }
  node.append(document.createTextNode(text.slice(end)));
}
export function rich(text) {
  const node = element("div", "rich");
  const clean = text.replace(/\x1b\[[0-?]*[ -/]*[@-~]/g, "").replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/g,"");
  let fence = null, list = null, paragraph = [];
  const flush = () => {
    if (!paragraph.length) return;
    const p = element("p");
    inline(p, paragraph.join("\n"));
    node.append(p);
    paragraph = [];
  };
  for (const line of clean.split("\n")) {
    if (line.startsWith("```")) {
      flush(); list = null;
      if (fence === null) fence = [];
      else { node.append(element("pre", "", fence.join("\n"))); fence = null; }
      continue;
    }
    if (fence !== null) { fence.push(line); continue; }
    const head = line.match(/^(#{1,6})\s+(.+)$/);
    const item = line.match(/^\s*([-*]|\d+\.)\s+(.+)$/);
    if (head) {
      flush(); list = null;
      const h = element("h" + Math.min(5, head[1].length + 2));
      inline(h, head[2]); node.append(h);
    } else if (item) {
      flush();
      const tag = item[1].endsWith(".") ? "OL" : "UL";
      if (list?.tagName !== tag) { list = element(tag.toLowerCase()); node.append(list); }
      const li = element("li"); inline(li, item[2]); list.append(li);
    } else if (!line.trim()) { flush(); list = null; }
    else { list = null; paragraph.push(line); }
  }
  flush();
  if (fence !== null) node.append(element("pre", "", fence.join("\n")));
  return node;
}
export function result(heading, content, type, formatted=false) {
  const box = element("div", "output " + type);
  box.append(element("div", "output-label", heading));
  box.append(formatted ? rich(content) : element("pre", "", content));
  return box;
}
export function paintMarkdown(node,source){
  const fragment=document.createDocumentFragment();
  let fenced=false;
  for(const ln of source.split("\n")){
    const fence=/^\s*```/.test(ln), heading=/^\s*#{1,6}\s/.test(ln);
    if(fence||fenced||heading){fragment.append(element("span",fence||fenced?"syn-string":"syn-keyword",ln));if(fence)fenced=!fenced;}
    else {
      let end=0;
      for(const result of ln.matchAll(/(`[^`]+`|\*\*[^*]+\*\*|\[[^\]]+\]\([^)]+\)|^\s*(?:[-*+]|\d+\.|>)\s)/g)){
        fragment.append(document.createTextNode(ln.slice(end,result.index)),
          element("span",result[0][0]==="`"?"syn-string":"syn-macro",result[0]));
        end=result.index+result[0].length;
      }
      fragment.append(document.createTextNode(ln.slice(end)));
    }
    fragment.append(document.createTextNode("\n"));
  }
  node.replaceChildren(fragment);
}
const keywords=new Set(("as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while abstract become box do final macro override priv try typeof unsized virtual yield").split(" "));
const rustTypes=new Set(("bool char str u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize f32 f64 String Vec Option Result Some None Ok Err Box").split(" "));

export function paint(node,code){
  // A safe lexer, not a parser. Match raw and quoted literals before line
  // comments; nested block comments are consumed as one token.
  const pieces=document.createDocumentFragment();
  function emit(text,kind){pieces.append(kind?element("span","syn-"+kind,text):document.createTextNode(text));}
  const token=/\/\/[^\n]*|\/\*|(?:br|cr|r)(#{0,255})"|(?:b|c)?"(?:\\[\s\S]|[^"\\])*"?|(?:b)?'(?:\\(?:u\{[0-9A-Fa-f_]+\}|x[0-9A-Fa-f]{2}|.)|[^'\\\n])'|(?:r#)?[_\p{ID_Start}][_\p{ID_Continue}]*!?|0(?:x[0-9a-fA-F_]+|b[01_]+|o[0-7_]+)(?:[iu](?:8|16|32|64|128|size))?|\d[\d_]*(?:\.(?!\.)[\d_]+)?(?:[eE][+-]?[\d_]+)?(?:[fiu](?:8|16|32|64|128|size))?/gu;
  let cursor=0;
  for(let m;(m=token.exec(code));){
    emit(code.slice(cursor,m.index));
    let end=token.lastIndex, type="";
    const t=m[0];
    if(t.startsWith("//"))type="comment";
    else if(t==="/*"){
      let depth=1;
      while(end<code.length&&depth){
        if(code.startsWith("/*",end)){depth++;end+=2;}
        else if(code.startsWith("*/",end)){depth--;end+=2;}
        else end++;
      }
      type="comment";
    } else if(m[1]!==undefined) {
      const delimiter='"'+m[1], next=code.indexOf(delimiter,end);
      end=next<0?code.length:next+delimiter.length; type="string";
    } else if(/^(?:b|c)?["']/.test(t))type="string";
    else if(/^\d/.test(t))type="number";
    else if(t.endsWith("!"))type="macro";
    else if(keywords.has(t))type="keyword";
    else if(rustTypes.has(t)||/^[A-Z][A-Za-z0-9_]*$/.test(t))type="type";
    emit(code.slice(m.index,end),type);
    token.lastIndex=end;cursor=end;
  }
  emit(code.slice(cursor)); node.replaceChildren(pieces);
}
