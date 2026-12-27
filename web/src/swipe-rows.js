{
// The browser scrolls a row to its actions and rests it open or closed. This script closes an open row for
// a tap, a choice, a focus elsewhere or the drag of another row, and tells a row where it came to rest.
const root=/*root*/null,open=new Map(),closing=new WeakSet(),boxes=new MutationObserver(moved),end=new AbortController();
const on=(type,run)=>root.addEventListener(type,run,{capture:true,passive:true,signal:end.signal});
const swipe=node=>node?.closest?.('[data-exact-swipe]');
const key=node=>node._k??node.dataset.k;
const shown=node=>Math.abs(node.scrollLeft)>=1;
// `hears` is the row's action. An open row keeps the one that it opened with, for when it has left.
function rest(node,now,hears=node._swiped?.()){
  if(now===open.has(node))return;
  if(now){
    open.set(node,{key:key(node),hears});
    boxes.observe(root,{childList:true,subtree:true,attributeFilter:['data-k']});
  }else{
    open.delete(node);
    if(!open.size)boxes.disconnect();
  }
  const [oldState,newState]=now?['closed','open']:['open','closed'];
  hears?.({target:node,oldState,newState,stopPropagation(){}});
}
function close(node){
  if(closing.has(node))return;
  if(!shown(node))return rest(node,false);
  closing.add(node);
  const still=matchMedia('(prefers-reduced-motion:reduce)').matches;
  node.scrollTo({left:0,behavior:still?'instant':'smooth'});
}
// A row that leaves is closed. So is one that moves, which puts it back at its start, and the
// element of a windowed row that now shows another one.
function moved(){
  for(const [node,was] of [...open]){
    const other=key(node)!==was.key;
    if(other)node.scrollTo({left:0,behavior:'instant'});
    if(other||!root.contains(node))rest(node,false,was.hears);
    else if(!shown(node))rest(node,false);
  }
}
on('scroll',({target})=>{
  if(target===swipe(target)&&!closing.has(target))for(const node of open.keys())if(node!==target)close(node);
});
on('scrollend',({target})=>{
  if(target!==swipe(target))return;
  closing.delete(target);
  rest(target,shown(target));
});
// A scroll of the page cancels the pointer, so it closes nothing.
let down;
on('pointerdown',e=>{down=e.isPrimary?e:null});
on('pointerup',e=>{
  if(down?.pointerId===e.pointerId&&Math.hypot(e.clientX-down.clientX,e.clientY-down.clientY)<10)for(const node of open.keys())close(node);
});
// A click from the keyboard has no pointer.
on('click',e=>{
  const node=swipe(e.target);
  if(!e.detail&&open.has(node))close(node);
});
on('focusout',e=>{
  const node=swipe(e.target);
  if(e.relatedTarget&&open.has(node)&&!node.contains(e.relatedTarget))close(node);
});
/*added*/
}
