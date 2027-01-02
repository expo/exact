for(const slot of /*slots*/){
  if(typeof keptRows==='object'&&routeOwn[slot]!==undefined){
    const at=routeOwn[slot];
    for(const id in keptRows)if(at in keptRows[id]){
      const row=keptRows[id].slice();
      /*blur{*/const value=row[at];
      $dropped?.undo.push(()=>{const next=keptRows[id].slice();next[at]=value;keptSet(id,next);});
      /*}else{*//*}blur*/delete row[at];
      keptSet(id,row);
    }
  }else{
    for(const key of routeLocals.keys())if(key.startsWith('['+slot+',')){
      /*blur{*/const cell=routeLocals.get(key);
      $dropped?.undo.push(()=>routeLocals.set(key,cell));
      /*}else{*//*}blur*/routeLocals.delete(key);
    }
  }
  if(typeof $bv==='object'){
    /*blur{*/const version=$bv[slot];
    $dropped?.undo.push(()=>$bv[slot]=version);
    /*}else{*//*}blur*/$bv[slot]++;
  }
}
