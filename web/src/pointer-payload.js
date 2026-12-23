function pointerPayload(e){
  const node=/*pointer.owner*/e.currentTarget,box=node.getBoundingClientRect();
  const x=e.clientX,y=e.clientY,cancel=e.type==='pointercancel'||e.type==='lostpointercapture';
  return [x-box.left-node.clientLeft,y-box.top-node.clientTop,
    cancel?-1:e.button,cancel?0:e.buttons,e.pressure,e.pointerType,e.pointerId,x,y,
    e.shiftKey,e.ctrlKey,e.altKey,e.metaKey];
}
