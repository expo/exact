// Asks before a person's move removes a page whose root has `-exact-confirm-leave` set
// (LLP 1212.001, "Departure from an editor"). The turn that would remove it is undone as a refused
// turn is, and only the router it settled on is kept for the answer.
const leaveStop={reason:'Withheld'};
let leaveHeld=null,leaveDialog=null,leaveReset=false,leaveUnloads=false;
/* The browser entry of the visible page, the traversal back to it, and the entry that may pass. */
let leaveAt,leaveTrip=null,leavePass=null;
const leaveVisits=router=>/*tabs{*/router.tabs.flatMap(t=>t[1])/*}else{*/router.stack/*}tabs*/.map(e=>e[0]);
/* The last pair in the key of a page's root is its visit. A page that no loop draws has no pair. */
function leaveVisit(node){
  const frame=node.dataset.k.match(/\[.*/);
  return frame?Number(JSON.parse(frame[0]).at(-1)[1].match(/\d+/)[0]):(published||nav).stack.at(-1)[0];
}
/* A removed page can still play its exit, so only live visits count. */
function leavePages(){
  const live=new Set(leaveVisits(published||nav));
  return [...r.querySelectorAll('[data-exact-leave]')].map(leaveVisit).filter(id=>live.has(id));
}
/* A turn that a person started. Timers, answers and other windows move without a question. */
function leaveTurn(body){
  body.asks=true;
  const result=turn(body);
  return result==='CommitRefused'&&turn.error===leaveStop?verdict='Accepted':result;
}
function leaveCheck(body){
  if(!published||publishing||nav===published)return;
  const arrives=traversing===true,key=arrives?historyEntry().key:null,visits=leaveVisits(nav);
  if(!arrives&&!body.asks||leaveReset&&visits.every(id=>id>=published.next))return;
  if(arrives&&key===leavePass)return;
  if(!leavePages().some(id=>!visits.includes(id)))return;
  /* The question on the screen is about the first move. */
  leaveHeld??={nav,key,from:published/*split-push{*/,push:routeSplitPush/*}else{*//*}split-push*/};
  if(arrives)leaveReturn();
  else leaveShow();
  throw leaveStop;
}
/* The browser moves before it tells the page. Going back to the entry keeps those around it. */
function leaveReturn(){
  const entries=navigation.entries(),top=published.stack.at(-1)[0];
  const own=e=>{const s=e.getState();return s?.scope===routeScope&&s.router?.stack?.at(-1)?.[0]===top;};
  const home=entries.find(e=>e.key===leaveAt&&own(e))||entries.findLast(own)||entries.find(e=>e.key===leaveAt);
  const trip=leaveTrip={key:home?.key};
  const lost=()=>{if(leaveTrip===trip){leaveTrip=null;leaveShow();}};
  /* A turn of its own ends first. */
  queueMicrotask(()=>leaveTravel(trip.key,lost));
}
function leaveTravel(key,lost){
  try{
    const trip=navigation.traverseTo(key);
    trip.committed.catch(lost);
    trip.finished.catch(()=>{});
  }catch{lost();}
}
/* Whether an arrival in the browser's history belongs to the question and needs no turn. */
function leaveArrives(){
  const {key}=historyEntry();
  if(key!==leavePass)leavePass=null;
  if(!leaveTrip)return false;
  if(key===leaveTrip.key){
    leaveTrip=null;
    /*route-scroll{*/routeScrollRestore(true);
    /*}else{*//*}route-scroll*/leaveShow();
  }else leaveReturn();
  return true;
}
function leaveShow(){
  if(!leaveHeld||leaveDialog||leaveTrip)return;
  const dialog=leaveDialog=document.createElement('dialog'),text=document.createElement('div');
  const button=(label,discard)=>{
    const node=document.createElement('button');
    node.type='button';
    node.textContent=label;
    node.onclick=()=>leaveAnswer(discard);
    return node;
  };
  dialog.setAttribute('role','alertdialog');
  dialog.setAttribute('aria-label','Discard unsaved changes?');
  dialog.dataset.exactLeaving='';
  text.textContent='Your edits to this draft will be lost.';
  dialog.append(text,button('Keep Editing',false),button('Discard',true));
  dialog.onclose=()=>{if(leaveDialog===dialog)leaveAnswer(false);};
  /* A patch removes every child of `r` that it did not draw. */
  r.parentNode.append(dialog);
  dialog.showModal();
}
function leaveClose(){
  const dialog=leaveDialog,held=leaveHeld;
  leaveDialog=leaveHeld=null;
  dialog?.close();
  dialog?.remove();
  return held;
}
function leaveAnswer(discard){
  /* A Back under the question is still returning. */
  if(leaveTrip)return;
  const {nav:next,key/*split-push{*/,push/*}else{*//*}split-push*/}=leaveClose();
  if(!discard)return;
  /*owner-kept{*/leaveForget(next);
  /*}else{*//*}owner-kept*/if(key){
    leavePass=key;
    leaveTravel(key,()=>{if(leavePass===key)leavePass=null;});
  }else /*slide{*/routeSlide(()=>/*}else{*//*}slide*/turn(()=>{nav=next;/*split-push{*/routeSplitPush=push;/*}else{*//*}split-push*/})/*slide{*/)/*}else{*//*}slide*/;
}
/*owner-kept{*//* The entries of the browser carry the state of their pages. Forward must not bring back a draft
that was discarded, so the entry at hand loses it, and a copy in another entry is not read. */
function leaveForget(next){
  const visits=leaveVisits(next),kept=keptCopy();
  for(const id in kept)if(!visits.includes(+id)){
    leaveGone.add(+id);
    delete kept[id];
  }
  writeRecord({kept});
}
/*}else{*//*}owner-kept*//* After a turn that was accepted. The listener can keep a page out of the browser's back-forward
cache, so it stands only while a page would ask. */
function leaveSettle(){
  if(leaveHeld&&leaveHeld.from!==published)leaveClose();
  const unloads=leavePages().length>0;
  if(unloads===leaveUnloads)return;
  leaveUnloads=unloads;
  (unloads?addEventListener:removeEventListener)('beforeunload',leaveUnload);
}
function leaveUnload(event){event.preventDefault();}
/*embed{*//* A mount that ends takes its question with it, as it does its listeners. */
routeEmbedAc.signal.addEventListener('abort',leaveClose,{once:true});
/*}else{*//*}embed*/