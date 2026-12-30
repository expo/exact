{
// An observer runs before the page paints, so no frame shows an animation at another time.
const root=/*root*/null,known=new WeakMap();
function place(node){
  const start=node.getAttribute('data-exact-start');
  if(start===null)return;
  // The browser no longer lists an animation that ended without a fill. A later start plays it.
  const all=new Set([...known.get(node)??[],...node.getAnimations()]);
  for(const animation of all){
    // A start would play an animation that is paused or cancelled.
    if(animation.playState==='idle')all.delete(animation);
    else if(animation instanceof CSSAnimation&&animation.timeline===document.timeline&&animation.playState!=='paused'&&animation.startTime!==+start)animation.startTime=+start;
  }
  known.set(node,all);
}
function find(records){
  for(const {type,target,addedNodes} of records){
    if(type==='attributes')place(target);
    for(const added of addedNodes)if(added.nodeType===1){
      place(added);
      added.querySelectorAll('[data-exact-start]').forEach(place);
    }
  }
}
/*added*/
root.querySelectorAll('[data-exact-start]').forEach(place);
}
