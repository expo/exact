// The answers that this page starts from can be from before a `reset` during its load.
let $reset=routeAfRead()?.g,$started=false;
if($reset>performance.timeOrigin)$reset=null;
function $hearReset(now=routeAfRead()?.g,inside=false){
  if(!$started||!now||now===$reset)return;
  $reset=now;
  // The event of a saved state can come later, or never to a page from the back/forward cache.
  if(inside)$dropRows();
  else /*saves{*/if(typeof persistAdopt==='function')persistAdopt($dropRows);
  else /*}else{*//*}saves*/turn($dropRows);
  if(typeof keptAsked==='object')for(const row of resources)keptAsked.delete(row.active?.request);
}
addEventListener('storage',({key})=>{if(key===routeAfKey)$hearReset();});
addEventListener('pageshow',({persisted})=>{if(persisted)$hearReset();});
