const exitMotion=matchMedia('(prefers-reduced-motion: reduce)');
function exitBoxes(parent,rows){
  // Repeated rows in the initial HTML still have their template keys.
  if(!parent._exitReady&&!parent._slots){parent._exitReady=true;return;}
  if(parent._rows===rows||parent._windowRail||exitMotion.matches)return;
  let keep,boxes;
  for(const node of parent._slots?.values()??parent.children){
    const key=node._k??node.dataset?.k;
    if(key===undefined||(keep??=new Set(rows.map(row=>row.key))).has(key))continue;
    const cs=getComputedStyle(node),exit=cs.getPropertyValue('--exact-exit-animation').trim();
    if(!exit||exit==='none'||!node.getClientRects().length)continue;
    // Use layout coordinates so the element’s transform applies only once.
    const style={position:'absolute',margin:'0',left:node.offsetLeft+'px',top:node.offsetTop+'px',right:'auto',bottom:'auto',width:cs.width,height:cs.height};
    (boxes??=new Map()).set(node,{style,exit,playing:cs.animationName==='none'?'':cs.animation});
  }
  return boxes;
}
function exitLeave(node,boxes){
  const box=boxes?.get(node);
  if(!box){node.remove();return;}
  node._exit=true;
  node.inert=true;
  delete node.dataset.k;
  delete node._k;
  delete node._row;
  const {style,exit,playing}=box;
  Object.assign(node.style,style);
  node.style.animation=exit;
  const count=node.style.animationName.split(',').length;
  if(playing)node.style.animation=playing+','+exit;
  // Finish all placement writes before getAnimations flushes layout.
  queueMicrotask(()=>{
    // CSS matches repeated names from the end and can reuse a running animation.
    const exits=node.getAnimations().filter(a=>a instanceof CSSAnimation).slice(-count);
    if(playing)for(const a of exits)a.currentTime=0;
    const remove=()=>node.remove();
    exitMotion.addEventListener('change',remove,{once:true});
    Promise.allSettled(exits.map(a=>a.finished)).then(()=>{
      exitMotion.removeEventListener('change',remove);
      remove();
    });
  });
}
