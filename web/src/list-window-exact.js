/*shares{*/// The width that `100%` gives an item. An element without layout has none.
function windowWidth(node){
  const css=getComputedStyle(node),px=name=>parseFloat(css[name])||0;
  return parseFloat(css.width)-(css.boxSizing==='border-box'?
    px('paddingLeft')+px('paddingRight')+px('borderLeftWidth')+px('borderRightWidth'):0);
}
/*}else{*//*}shares*/// Whether the next band gives the items other places.
function windowResized(node,state){
  /*shares{*/if(state.share)state.nextPitch=windowWidth(node)||state.nextPitch;/*}else{*//*}shares*/
  return state.nextPitch+(parseFloat(getComputedStyle(node).columnGap)||0)!==state.pitch;
}
// How far the start of an item at rest is from the start of the list.
const windowLead=state=>state.lean*(state.port.clientWidth-state.pitch+state.gap);
// A script can scroll before a band has the new rows and widths, and past the snap positions near the reader.
function windowScrolls(state,signal){
  const {node}=state;
  for(const name of ['scrollTo','scrollBy']){
    node[name]=(...to)=>{
      if(state.next&&(state.rows!==state.next||windowResized(node,state)))windowBand(node,state);
      /*snaps{*/const left=to[0]?.left??(to.length>1?to[0]:undefined);
      if(left!==undefined&&state.rows&&state.marks){
        state.to=left+(name==='scrollBy'?node.scrollLeft:0)-(state.inset??0);
        windowMarks(state,state.offset);
      }
      const from=node.scrollLeft;
      /*}else{*//*}snaps*/Element.prototype[name].apply(node,to);
      /*snaps{*/// When a turn scrolls twice, WebKit moves by the whole step a frame later, past the page it stopped at. Two writes replace that step.
      const at=node.scrollLeft;
      if(at!==from){node.scrollLeft=from;node.scrollLeft=at;}
      state.was=undefined;/*}else{*//*}snaps*/state.offset=node.scrollLeft-(state.inset??0);
    };
    signal.addEventListener('abort',()=>{delete node[name];});
  }
  /*snaps{*/node.addEventListener('scrollend',()=>{state.to=undefined;},{signal});/*}else{*//*}snaps*/
}
