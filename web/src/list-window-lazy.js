const windowKeyCache=new WeakMap();
function windowKeysMoved(state,before,rows,changed,direct,prior){
  /*measured{*/const heights=state.heights;
  if(/*either-extent{*/state.observer&&/*}else{*//*}either-extent*/(before.length||state.rows?.length||state.reuse||state.indexed?.length||heights?.size)){
    const n=Math.max(rows.length,before.length);
    // Only measured keys contribute to the prefix sums. A section gap or end
    // tracking can also depend on an unmeasured position.
    if(heights?.size*2<n&&!state.node._edgeQueue/*section-gaps{*/&&!heights.lacks?.size/*}else{*//*}section-gaps*/){
      for(const key of heights.keys()){
        const from=state.keys.get(key),to=direct.get(key);
        if(from===to)continue;
        if(from!==undefined)changed.push(from);
        if(to!==undefined)changed.push(to);
      }
    }else{
      const numeric=prior?.head===direct.head;
      for(let i=0;i<n;i++){
        if(numeric?prior.idAt(i)!==direct.idAt(i):before[i]?.key!==rows[i]?.key)changed.push(i);
      }
      return changed[0]<before.length;
    }
  }
  /*}else{*//*}measured*/// A movement within the mounted band requires a patch even when no height changed.
  for(const [i,slot]of state.slots)if(direct.get(windowSlotKey(slot))!==i)return true;
  return false;
}
// Each view captures its own site. Only rows read from that view need a stub.
function windowStubs(length,make){
  const rows=Object.create(Array.prototype);
  rows.length=length;
  // Array methods such as `some` and `map` skip a position that `in` denies.
  const holds=k=>typeof k==='string'&&Number.isInteger(+k)&&+k>=0&&+k<length;
  return new Proxy(rows,{has:(out,k)=>k in out||holds(k),get:(out,k)=>
    k in out||!holds(k)?out[k]:out[k]=make(+k)
  });
}
function windowEach(src,keyFn,emitFn,site,nodeKey,regionId,itemOnly/*row-content{*/,inputs/*}else{*//*}row-content*//*section-gaps{*/,labelled/*}else{*//*}section-gaps*/){
  /*pages{*/if(src.chain)return /*section-gaps{*/Object.assign(/*}else{*//*}section-gaps*/windowPageRows(src,keyFn,emitFn,site,nodeKey,regionId/*row-content{*/,inputs/*}else{*//*}row-content*/)/*section-gaps{*/,{labelled})/*}else{*//*}section-gaps*/;/*}else{*//*}pages*/const parentKey=site[0]||'';
  let entry=itemOnly&&windowKeyCache.get(src);
  const n=src.length;
  const hit=entry&&entry.parentKey===parentKey&&entry.keyFn===keyFn&&entry.regionId===regionId&&entry.nodeKey===nodeKey;
  if(!hit){
    /*qualified{*/const pre=parentKey&&parentKey!=='[]'?parentKey.slice(0,-1)+',['+regionId+',':'[['+regionId+',';/*}else{*/const pre='r'+regionId+':';/*}qualified*/
    /*indexed{*/// The generated key function reads the item and index synchronously.
    const pair=[];
    /*}else{*//*}indexed*/let ids=itemOnly?null:new Array(n),first,prefix=itemOnly?n:0,positions;
    for(let i=0;i<n;i++){
      /*indexed{*/pair[0]=src[i];
      pair[1]=i;
      /*}else{*//*}indexed*/const id=keyFn(/*indexed{*/pair/*}else{*/src[i]/*}indexed*/,site);
      if(!ids){
        if(i===0)first=id;
        if(Number.isSafeInteger(id)&&id===first+i)continue;
        // A late gap needs an index only for the suffix.
        prefix=i;
        ids=new Array(n-i);
        if(Number.isSafeInteger(id))positions=new Map();
      }
      ids[i-prefix]=id;
      if(positions){
        if(Number.isSafeInteger(id)&&(id<first||id>=first+prefix)&&!positions.has(id))positions.set(id,i);
        else positions=null;
      }
    }
    let raw,index,full;
    const idAt=i=>i>=n?undefined:i<prefix?first+i:ids[i-prefix];
    if(!ids||positions){
      raw=[];
      // Integers have one decimal spelling. Check the entire key to reject another site or ordinal.
      const head=nodeKey+pre/*qualified{*/+'"'/*}else{*//*}qualified*/,tail=':0'/*qualified{*/+'"]]'/*}else{*//*}qualified*/;
      full=i=>{
        const id=idAt(i);
        raw[i]=id+':0';
        return head+id+tail;
      };
      const findItem=id=>{
        if(!Number.isSafeInteger(id))return;
        const i=id-first;
        if(i>=0&&i<prefix)return i;
        return positions?.get(id);
      };
      const get=key=>{
        if(typeof key!=='string')return;
        const id=Number(key.slice(head.length,-tail.length));
        if(head+id+tail===key)return findItem(id);
      };
      index={get,has:key=>get(key)!==undefined,size:n,head,idAt,findItem};
    }else{
      raw=new Array(n);
      const counts=new Map(),keys=prefix?new Array(n):ids;
      for(let i=0;i<n;i++){
        const id=JSON.stringify(idAt(i)),ord=counts.get(id)||0;
        counts.set(id,ord+1);
        const rk=id+':'+ord;
        raw[i]=rk;
        keys[i]=nodeKey+pre+/*qualified{*/JSON.stringify(rk)+']]'/*}else{*/rk/*}qualified*/;
      }
      full=i=>keys[i];
    }
    entry={parentKey,keyFn,regionId,nodeKey,raw,full,index/*height-field{*/,src/*}else{*//*}height-field*//*indexed{*/,pairs:windowStubs(n,i=>[src[i],i])/*}else{*//*}indexed*/};
    if(itemOnly)windowKeyCache.set(src,entry);
  }
  const {raw,full,index}=entry;
  // Keys need every index, but only rows read from this view need to keep their pair.
  const owner={src/*indexed{*/:entry.pairs/*}else{*//*}indexed*/,raw,emit:emitFn,site/*row-content{*/,inputs/*}else{*//*}row-content*/};
  const stub=i=>({key:full(i),_i:i,_w:owner});
  const out=hit||index?windowStubs(n,stub):new Array(n);
  // A numeric index can reconstruct an evicted row without evaluating a key.
  if(index)owner.clear=i=>{delete out[i];/*indexed{*/delete owner.src[i];/*}else{*//*}indexed*/};
  if(!hit&&!index)for(let i=0;i<n;i++)out[i]=stub(i);
  /*section-roles{*/out.projectSection=project=>{owner.emit=(...args)=>emitFn(...args).map(project);};/*}else{*//*}section-roles*/
  /*section-gaps{*/out.labelled=labelled;/*}else{*//*}section-gaps*/if(itemOnly)out._same=entry;
  return out;
}
/*row-content{*/
// Read derives with the same key and temporary scope as a preview of the row.
function windowInputs({_w,_i}){
  if(!_w.inputs)return;
  let row={_w,_i,read:_w.inputs};
  /*list.preview*/
  return row;
}
/*}else{*//*}row-content*/function windowResolve(slot,row){
  if(!row?._w)return row;
  if(!row._r){
    const w=row._w,i=row._i,rk=w.raw[i];
    /*scoped{*/const prev=routeSeen,scope=scopeNew();routeSeen=scope;/*}else{*//*}scoped*//*scoped-ids{*//*suffix{*/const outer=$ids.suffix;$ids.suffix=null;/*}else{*//*}suffix*/$ids.push(rk);/*}else{*//*}scoped-ids*/
    try{row._r=/*row-content{*/row.read?row.read(w.src[i],rk,w.site):/*}else{*//*}row-content*/w.emit(w.src[i],rk,w.site)[0];}
    finally{/*scoped-ids{*/$ids.pop();/*suffix{*/$ids.suffix=outer;/*}else{*//*}suffix*//*}else{*//*}scoped-ids*//*scoped{*/routeSeen=prev;row._scope=scope;/*}else{*//*}scoped*/}
  }
  /*scoped{*/if(slot&&slot._windowScope!==row._scope){scopeRetire(slot._windowScope,row._scope);slot._windowScope=row._scope;}/*}else{*//*}scoped*/
  return row._r;
}
function windowClearStub(row){
  if(row?._w){row._r=null;/*scoped{*/row._scope=null;/*}else{*//*}scoped*/row._w.clear?.(row._i);}
}
