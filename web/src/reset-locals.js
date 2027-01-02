for(const slot of /*slots*/){
  if(typeof keptRows==='object'&&routeOwn[slot]!==undefined){
    const at=routeOwn[slot];
    for(const id in keptRows)if(at in keptRows[id]){
      const row=keptRows[id].slice();
      row[at]=read()[slot];
      keptSet(id,row);
    }
  }else{
    for(const key of routeLocals.keys())if(key.startsWith('['+slot+','))routeLocals.delete(key);
  }
  if(typeof $bv==='object')$bv[slot]++;
}
