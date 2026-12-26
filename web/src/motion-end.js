// `motion("card", then=advance)`. The action runs once each motion that its update starts on the
// element has ended. It never runs if another change takes one of them over.
const motionWaits=new Set(),lessMotion=matchMedia('(prefers-reduced-motion: reduce)');
// The browser cancels a transition when it reads the styles again. Without this read, a transition
// that another update reversed could still report its end in the next frame.
const motionChanges=new MutationObserver(checkMotions);
function checkMotions(){
  for(const wait of motionWaits)for(const node of wait.nodes){
    if(node.getAnimations().some(a=>wait.names.has(a.transitionProperty)&&!wait.motions.includes(a)))wait.lost=true;
  }
}
const elementMotions=node=>node.getAnimations().filter(a=>a.id!=='exact-move'&&a.timeline===document.timeline&&
  a.effect.getComputedTiming().endTime<Infinity&&!(a instanceof CSSAnimation&&a.playState==='paused'));
function motionTarget(id,key){
  refreshFocusRecords(focusObserver.takeRecords());
  const group=focusTargets.get(id),nodes=group&&(/*motion.targets*/);
  return nodes?.size===1?nodes.values().next().value:null;
}
// Notes what already moves before the patch.
function beginMotion(id,key,after){
  const node=motionTarget(id,key);
  return {id,after,node,held:node?elementMotions(node):[],own:node?._move};
}
function awaitMotion({id,after,node:before,held,own},key){
  const nodes=new Set([before,motionTarget(id,key)].filter(Boolean));
  // The scripts that play layout changes and exits start in the microtasks before this one.
  queueMicrotask(()=>{
    const motions=[...nodes].flatMap(elementMotions).filter(a=>!held.includes(a));
    const ends=[...nodes].map(node=>node._move).filter(end=>end&&end!==own);
    const wait={nodes,motions,names:new Set(motions.map(a=>a.transitionProperty).filter(Boolean))};
    // Reduce Motion lands a spring that a script plays. CSS transitions and animations keep their time.
    for(const a of motions)ends.push(a.finished.then(()=>true,()=>lessMotion.matches&&a.constructor===Animation));
    if(!motionWaits.size)motionChanges.observe(r,{subtree:true,childList:true,attributes:true});
    motionWaits.add(wait);
    Promise.all(ends).then(ends=>{
      motionWaits.delete(wait);
      if(!motionWaits.size)motionChanges.disconnect();
      if(!wait.lost&&ends.every(Boolean))turn(after());
    });
  });
}
