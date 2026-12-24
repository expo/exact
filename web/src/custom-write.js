function $customWrite(node,attrs){
  const base=attrs.style;
  const before=node._customAttrs||/*control.adopt*/;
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
