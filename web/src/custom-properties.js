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
function $customWrite(node,attrs){
  const base=attrs.style;
  const before=node._customAttrs||node._row?.attrs;
  const reset=base!==undefined&&base!==before?.style;
  if(reset){/*control.style*/}
  $customApply(node,attrs.$css,reset?null:before?.$css);
  node._customAttrs=attrs;
}
function $customApply(node,css,before){
  for(const name in css){
    const value=css[name];
    if(before?.[name]===value)continue;
    if(value===null)node.style.removeProperty(name);
    else node.style.setProperty(name,value);
  }
}
