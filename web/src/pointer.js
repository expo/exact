const pointerHandlers=new WeakMap();
let draggedNode,pointerOwner;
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
/*cancel{*/function lostPress(e,id){
  if(e.type==='blur')return e.target===window;
  if(e.type==='visibilitychange')return document.hidden;
  if(e.type==='pagehide')return true;
  // An unfocused frame can miss the window blur as well as the release.
  return e.pointerId===id&&(e.type==='pointerdown'||(!e.buttons&&!e.relatedTarget));
}/*}else{*//*}cancel*/
function pressPointer(node,handlers,start,run){
  if(!handlers.pointerup&&!handlers.pointercancel){run(start);return;}
  if(start.button!==0||handlers.press)return;
  const id=start.pointerId,listeners=new AbortController(),options={signal:listeners.signal};
  const capture={capture:true,...options};
  const moved=e=>handlers.pointermove&&Math.hypot(e.clientX-start.clientX,e.clientY-start.clientY)>4;
  const outside=e=>!e.composedPath().includes(node);
  const tell=(e,handler=handlers.pointermove)=>tellPointer(node,handlers,handler,e);
  handlers.suppress=null;
  handlers.press={id,retire};
  function retire(){
    handlers.press=null;
    listeners.abort();
    if(draggedNode!==node)return;
    draggedNode=null;
    if(node.hasPointerCapture(id))node.releasePointerCapture(id);
  }
  function lift(e){
    if(e.type!=='pointerup'||moved(e))handlers.suppress=id;
    if(draggedNode===node)handlers.stopped=e;
    const end=(e.type!=='pointerup'&&handlers.pointercancel)||handlers.pointerup;
    // The end action may itself take focus away.
    retire();
    if(end)tell(e,end);
  }
  function sample(e){
    if(e.pointerId!==id)return;
    if(e.type!=='pointermove')return lift(e);
    /*cancel{*/last=e;
    if(!handlers.pointermove)return;/*}else{*//*}cancel*/
    if(!draggedNode&&moved(e)){
      draggedNode=node;
      handlers.suppress=id;
      node.setPointerCapture(id);
    }
    if(draggedNode===node&&outside(e))tell(e);
  }
  function watch(types,fn=sample){
    for(const type of types)window.addEventListener(type,fn,capture);
  }
  watch(['pointerup','pointercancel']);
  if(handlers.pointermove/*cancel{*/||handlers.pointercancel/*}else{*//*}cancel*/)watch(['pointermove']);
  /*cancel{*/let last=start;
  // An Up action can send a take. Only an explicit Cancel action gets these interruptions.
  if(handlers.pointercancel){
    watch(['blur','pagehide','visibilitychange','pointerdown','pointerout'],e=>{
      if(lostPress(e,id))lift(Object.assign(new Event('pointercancel'),{lastPointer:last}));
    });
  }/*}else{*//*}cancel*/
  r.addEventListener('exact-retire',retire,options);
  if(handlers.pointermove){
    node.addEventListener('lostpointercapture',e=>{if(e.target===node)sample(e);},options);
    // Before the drag, a move outside the node reaches the window only if no element kept it.
    window.addEventListener('pointermove',e=>{
      if(e.pointerId!==id||draggedNode||e.cancelBubble||!outside(e))return;
      tell(e);
      e.stopPropagation();
    },options);
  }
  run(start);
  return handlers.press;
}
function attachPointer(node,type,run/*every{*/,every/*}else{*//*}every*/){
  let handlers=pointerHandlers.get(node);
  if(!handlers)pointerHandlers.set(node,handlers={suppress:null});
  handlers[type]=run;
  node.addEventListener(type,e=>{
    if(handlers.stopped===e)return e.stopPropagation();
/*every{*/    // Another finger starts no hold and no drag. The browser sends the rest of it to this node.
    if(every&&!e.isPrimary&&!node._retired)return run(e);
/*}else{*//*}every*/    if(!e.isPrimary||node._retired||(draggedNode&&draggedNode!==node))return;
    if(type==='pointermove')return handlers.press&&handlers.press.id!==e.pointerId?undefined:run(e);
    if(type==='pointerup'||type==='pointercancel')return handlers.pointerdown?undefined:run(e);
    if(!pressPointer(node,handlers,e,run)||!handlers.pointermove)return;
    // The gestures around a node that can be dragged leave its press alone. The elements around it
    // still hear the press.
    for(let p=node.parentElement;p&&!e.cancelBubble&&handlers.stopped!==e;p=p.parentElement){
      const around=pointerHandlers.get(p);
      if(around?.pointerdown&&!p._retired)tellPointer(p,handlers,e=>pressPointer(p,around,e,around.pointerdown),e);
    }
    e.stopPropagation();
  });
  if(type==='pointermove'/*cancel{*/||type==='pointercancel'/*}else{*//*}cancel*/)node.addEventListener('click',guardPointerClick,true);
}
function guardPointerClick(e){
  const handlers=pointerHandlers.get(e.currentTarget);
  if(e.detail&&handlers.suppress===e.pointerId){
    handlers.suppress=null;
    e.preventDefault();
    e.stopImmediatePropagation();
  }
}
