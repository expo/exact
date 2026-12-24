function $customValue(value){
  return typeof value==='number'||typeof value==='string'&&!value.includes('\0')?String(value):null;
}
function $customData(attrs){
  const css={};
  for(const name in attrs)if(name.startsWith('--')){
    const value=attrs[name];
    delete attrs[name];
    // An unfinished quote, escape, comment or block consumes a trailing semicolon.
    css[name]=value&&!value.includes('<')&&CSS.supports(name,value)&&!CSS.supports(name,value+';')?value:null;
  }
  attrs.$css=css;
  return attrs;
}
