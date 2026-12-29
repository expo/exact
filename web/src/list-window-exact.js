/*shares{*/// The width that `100%` gives an item. An element without layout has none.
function windowWidth(node){
  const css=getComputedStyle(node),px=name=>parseFloat(css[name])||0;
  return parseFloat(css.width)-(css.boxSizing==='border-box'?
    px('paddingLeft')+px('paddingRight')+px('borderLeftWidth')+px('borderRightWidth'):0);
}
/*}else{*//*}shares*/// A script can scroll before the first band knows the widths, and past the snap positions near the reader.
function windowScrolls(state,signal){
  const {node}=state;
  for(const name of ['scrollTo','scrollBy']){
    node[name]=(...to)=>{
      if(!state.rows&&state.next)windowBand(node,state);
      /*snaps{*/const left=to[0]?.left??(to.length>1?to[0]:undefined);
      if(left!==undefined&&state.rows&&state.marks){
        state.to=left+(name==='scrollBy'?node.scrollLeft:0)-(state.inset??0);
        windowMarks(state,state.offset);
      }
      /*}else{*//*}snaps*/Element.prototype[name].apply(node,to);
    };
    signal.addEventListener('abort',()=>{delete node[name];});
  }
  /*snaps{*/node.addEventListener('scrollend',()=>{state.to=undefined;},{signal});/*}else{*//*}snaps*/
}
