let regionShown=globalThis.navigation?.currentEntry.key;
function regionSeen(){if(routeTop()[2]===location.pathname+location.search)regionShown=historyEntry().key;}
function regionFailed(error,to,moved,current){
  console.error(error);
  fetch('/'+error.path,{method:'HEAD',cache:'no-store'}).then(x=>x.status===404||x.status===410||x.ok&&!/javascript/.test(x.headers.get('content-type')),()=>false).then(gone=>{
    if(!current())return;
    if(gone&&!moved)return location.assign(to);
    if(!moved)return;
    if(!gone&&regionShown!==historyEntry().key&&globalThis.navigation?.entries().some(e=>e.key===regionShown))navigation.traverseTo(regionShown);
    else location.reload();
  });
}
