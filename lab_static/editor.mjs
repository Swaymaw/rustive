// Textarea line operations shared by keyboard commands and fixture tests.
export function lineEdit(value,start,end,action){
  const from=start===0?0:value.lastIndexOf("\n",start-1)+1;
  // A selection ending at column zero does not include the following line.
  const edge=end>start && value[end-1]==="\n" ? end-1 : end;
  const next=value.indexOf("\n",edge);
  const to=next<0?value.length:next;
  const original=value.slice(from,to);
  const lines=original.split("\n");
  let text, a, b, result;
  if(action==="duplicate-down"||action==="duplicate-up"){
    const down=action==="duplicate-down";
    text=original+"\n"+original;
    const offset=down?original.length+1:0;
    a=start+offset; b=Math.min(end,to)+offset;
  } else if(action==="delete"){
    if(next>=0)return {value:value.slice(0,from)+value.slice(next+1),a:from,b:from};
    const cut=from>0?from-1:from;
    return {value:value.slice(0,cut),a:cut,b:cut};
  } else {
    const at=lines.map(line=>line.search(/\S/)).filter(n=>n>=0);
    const margin=at.length?Math.min(...at):0;
    const uncomment=at.length>0&&lines.every(line=>!line.trim()||line.trimStart().startsWith("//"));
    const edited=lines.map(line=>{
      if(action==="indent")return "    "+line;
      if(action==="outdent")return line.replace(/^(?: {1,4}|\t)/,"");
      if(action==="comment"&&line.trim()){
        if(uncomment)return line.replace(/^(\s*)\/\/ ?/,"$1");
        return line.slice(0,margin)+"// "+line.slice(margin);
      }
      return line;
    });
    text=edited.join("\n");
    if(start===end){
      const delta=edited[0].length-lines[0].length;
      a=b=Math.min(from+edited[0].length,Math.max(from,start+delta));
    } else { a=from;b=from+text.length; }
  }
  result=value.slice(0,from)+text+value.slice(to);
  return {value:result,a,b};
}
