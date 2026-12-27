function scrollOffsets(node,attrs/*page{*/,adopting=node.isConnected&&!node._offsets/*}else{*//*}page*/){
  // A new scroller starts at its offset. With `scroll-behavior:smooth` it would slide there from 0, and
  // Chromium adds a frame of that slide to a jump made before its first `scroll` event.
  const move=(port,axis,value,first)=>{if(first)port.scrollTo({[axis==='scrollLeft'?'left':'top']:value,behavior:'instant'});else port[axis]=value;};/*page{*/
  const place=(axis,value,first)=>{
    const page=node.hasAttribute('data-exact-scroll-document')&&!node.closest('[data-route-modal]'),port=page?document.scrollingElement:node;
    if(page&&(adopting&&(location.hash||performance.getEntriesByType('navigation')[0]?.type!=='navigate')||node.closest('[inert]')||!node.getClientRects().length))return;
    if(port[axis]!==value)move(port,axis,value,first);
  };/*}else{*//*}page*/
  for(const axis of ['scrollLeft','scrollTop']){
    const value=attrs[axis];
    if(value===undefined||node._offsets?.[axis]===value)continue;
    const first=node._offsets?.[axis]===undefined;
    (node._offsets??={})[axis]=value;
    if(node.isConnected){
      /*page{*/place(axis,value,first);/*}else{*/if(node[axis]!==value)move(node,axis,value,first);/*}page*/
      // The next frame of a smooth scroll can move this one too: see `gliding` in `focus-turn.js`.
      if(typeof gliding!=='undefined'&&gliding.size)requestAnimationFrame(()=>{/*page{*/place(axis,value,first)/*}else{*/move(node,axis,value,first)/*}page*/;});
    }else queueMicrotask(()=>{if(node.isConnected&&node._offsets[axis]===value)/*page{*/place(axis,value,first)/*}else{*/move(node,axis,value,first)/*}page*/;});
  }
}
