function pointerPayload(e/*character{*/,text/*}else{*//*}character*/){
  const node=/*pointer.owner*/e.currentTarget/*hover{*/??e.target/*}else{*//*}hover*/,box=node.getBoundingClientRect();
  /*hover{*/const retired=e.type==='pointerleave'&&e.clientX===undefined;
  if(retired){
    // A retired element has no browser leave event.
    e=Object.defineProperty(new PointerEvent('pointerleave',{pointerType:'mouse',pointerId:1,isPrimary:true,button:-1}),'target',{value:node});
  }/*}else{*//*}hover*/
  const cancelled=e.type==='pointercancel'||e.type==='lostpointercapture';
  /*cancel{*/e=e.lastPointer??e;/*}else{*//*}cancel*/
  return [/*hover{*/retired?0:/*}else{*//*}hover*/e.clientX-box.left-node.clientLeft,
    /*hover{*/retired?0:/*}else{*//*}hover*/e.clientY-box.top-node.clientTop,
    e.button,cancelled?0:e.buttons,e.pressure,e.pointerType,e.pointerId,e.clientX,e.clientY,
    e.shiftKey,e.ctrlKey,e.altKey,e.metaKey/*primary{*/,!!e.isPrimary/*}else{*//*}primary*//*character{*/,text?characterRange(e,node):null/*}else{*//*}character*//*optional*/];
}
