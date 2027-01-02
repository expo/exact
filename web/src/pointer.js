const pointerHandlers=new WeakMap();
let draggedNode,draggedId,pointerOwner;
// Without an `id`, every contact of the node ends.
function retirePointer(node,id){
  const held=pointerHandlers.get(node)?.held;
  held?.forEach((listeners,key)=>{
    if((id??key)!==key)return;
    held.delete(key);
    listeners.abort();
    if(draggedNode!==node||draggedId!==key)return;
    draggedNode=null;
    if(node.hasPointerCapture(key))node.releasePointerCapture(key);
  });
}
// Runs a handler for an event that another target heard. The node's own listener makes a stop
// take effect, because a stop at the window would keep the event from every element.
function tellPointer(node,handlers,run,e){
  e.stopPropagation=()=>{handlers.stopped=e;};
  pointerOwner=node;
  try{run(e);}finally{
    pointerOwner=null;
    delete e.stopPropagation;
  }
}
function pressPointer(node,handlers,start,run){
  if(!handlers.pointerup&&!handlers.pointercancel)return run(start);
  const id=start.pointerId,listeners=new AbortController();
  // A touch, a pen and a mouse are each primary for their own type, so they can be down together.
  if(start.button!==0||handlers.held.has(id))return;
  const options={signal:listeners.signal};
  const moved=e=>Math.hypot(e.clientX-start.clientX,e.clientY-start.clientY)>4;
  handlers.suppress=null;
  handlers.held.set(id,listeners);
  function lift(e){
    if(e.pointerId!==id||(e.type==='lostpointercapture'&&e.target!==node))return;
    if(e.type!=='pointerup'||moved(e))handlers.suppress=id;
    if(draggedNode===node)handlers.stopped=e;
    // A press that the system takes ends with `pointerup` where nothing hears `pointercancel`.
    const end=(e.type!=='pointerup'&&handlers.pointercancel)||handlers.pointerup;
    try{if(end)tellPointer(node,handlers,end,e);}finally{retirePointer(node,id);}
  }
  for(const type of ['pointerup','pointercancel'])window.addEventListener(type,lift,{capture:true,...options});
  r.addEventListener('exact-retire',()=>retirePointer(node),options);
  if(handlers.drags){
    node.addEventListener('lostpointercapture',lift,options);
    const outside=e=>!e.composedPath().includes(node);
    const tell=e=>tellPointer(node,handlers,handlers.pointermove,e);
    // The window begins the drag, because an element inside keeps its moves to itself.
    window.addEventListener('pointermove',e=>{
      if(e.pointerId!==id)return;
      if(!draggedNode&&moved(e)){
        draggedNode=node;
        draggedId=id;
        handlers.suppress=id;
        node.setPointerCapture(id);
      }
      if(draggedNode===node&&outside(e))tell(e);
    },{capture:true,...options});
    // Before the drag, a move outside the node reaches the window only if no element kept it.
    window.addEventListener('pointermove',e=>{
      if(e.pointerId!==id||draggedNode||e.cancelBubble||!outside(e))return;
      tell(e);
      e.stopPropagation();
    },options);
  }
  run(start);
}
function attachPointer(node,type,run/*every{*/,every/*}else{*//*}every*/){
  let handlers=pointerHandlers.get(node);
  if(!handlers)pointerHandlers.set(node,handlers={held:new Map()});
  handlers[type]=run;
  node.addEventListener(type,e=>{
    if(handlers.stopped===e)return e.stopPropagation();
/*every{*/    // Another finger starts no hold and no drag. The browser sends the rest of it to this node.
    if(every&&!e.isPrimary&&!node._retired)return run(e);
/*}else{*//*}every*/    if(!e.isPrimary||node._retired||(draggedNode&&draggedNode!==node&&draggedId===e.pointerId))return;
    const held=handlers.held.has(e.pointerId);
    if(type==='pointermove')return held||!handlers.held.size?run(e):undefined;
    if(type==='pointerup'||type==='pointercancel')return handlers.pointerdown?undefined:run(e);
    pressPointer(node,handlers,e,run);
    if(!handlers.drags||held||!handlers.held.has(e.pointerId))return;
    // The gestures around a node that can be dragged leave its press alone. The elements around it
    // still hear the press.
    for(let p=node.parentElement;p&&!e.cancelBubble&&handlers.stopped!==e;p=p.parentElement){
      const around=pointerHandlers.get(p);
      if(around?.pointerdown&&!p._retired)tellPointer(p,handlers,e=>pressPointer(p,around,e,around.pointerdown),e);
    }
    e.stopPropagation();
  });
  if(handlers.drags||!handlers.pointerdown||!handlers.pointermove||!(handlers.pointerup||handlers.pointercancel))return;
  handlers.drags=true;
  node.addEventListener('click',e=>{
    if(e.detail&&handlers.suppress===e.pointerId){
      handlers.suppress=null;
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  },true);
}
