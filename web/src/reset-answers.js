// Every resource goes back to its first value, as if its gate had been closed, and asks again.
const $first={/*first*/};
function $dropRows(){
  for(const [index,row]of resources.entries()){
    if(row.members||!((row.family??index)in $first))continue;
    row.enabled=false;
    row.identity=row.answered=null;
    if(!row.pageLimit)row.value=$first[row.family??index];
  }
  /*drops{*/$dropAnswers();/*}else{*//*}drops*/
}
let $reset=routeAfRead()?.g;
function $hearReset(){
  const now=routeAfRead()?.g;
  if(!now||now===$reset)return;
  $reset=now;
  // The event of a saved state can come later, or never to a page from the back/forward cache.
  if(typeof persistChange==='function')for(const [,key]of PERSIST_SLOTS)persistChange({storageArea:localStorage,key,newValue:localStorage.getItem(key)});
  turn($dropRows);
  if(typeof keptAsked==='object')for(const row of resources)keptAsked.delete(row.active?.request);
}
addEventListener('storage',({key})=>{if(key===routeAfKey)$hearReset();});
addEventListener('pageshow',({persisted})=>{if(persisted)$hearReset();});
