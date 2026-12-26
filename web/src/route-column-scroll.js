const exposedIn=new WeakMap();
let keptColumns,exposure=0;
function scrollColumn(node,panes){
  for(let p=node;p&&p!==r;p=p.parentElement)if(panes.has(p))return p;
}
function captureColumns(){
  const ports=routeScrollers(null,true),sides=new WeakMap();
  for(const [pane] of routeSplitNodes)sides.set(pane,pane.dataset.routeTop==='false');
  for(const node of ports){
    /*overlay-scroll{*/if(node.closest('dialog,[popover]'))continue;/*}else{*//*}overlay-scroll*/
    const pane=scrollColumn(node,sides);
    if(!pane)continue;
    if(!exposedIn.has(pane))exposedIn.set(pane,new WeakMap());
    const first=exposedIn.get(pane);
    if(!first.has(node))first.set(node,++exposure);
  }
  keptColumns={sides,exposure};
  return ports;
}
function keepsScroll(node,columns){
  if(!node||!columns)return false;
  /*overlay-scroll{*/if(node.closest('dialog,[popover]'))return false;/*}else{*//*}overlay-scroll*/
  const pane=scrollColumn(node,routeSplitNodes);
  /* A restore queued before this scroller was first shown must still place it. */
  return columns.sides.has(pane)&&exposedIn.get(pane)?.get(node)<=columns.exposure&&
    (columns.sides.get(pane)||pane.dataset.routeTop==='false');
}
