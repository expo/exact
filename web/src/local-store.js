function localRequest(request){
  return new Promise((resolve,reject)=>{
    request.onsuccess=()=>resolve(request.result);
    request.onerror=()=>reject(request.error);
  });
}
function localOpen(name){
  const request=indexedDB.open(name,1);
  request.onupgradeneeded=()=>{
    const db=request.result;
    db.createObjectStore('catalog').add({},'collections');
    db.createObjectStore('rows',{keyPath:['name','id']}).createIndex('order',['name','rank','tie'],{unique:true});
  };
  return localRequest(request);
}
function localCheck(condition){
  if(!condition)throw Error('The saved collection is damaged. Restore a backup before editing.');
}
function localPosition(w,row){
  const encode=text=>new TextEncoder().encode(text);
  const tie=encode(row[w.key]),value=row[w.order];
  let rank;
  if(typeof value==='number')rank=w.desc?-value:value;
  else if(!w.desc)rank=encode(value);
  else{
    // The terminator sorts after every complemented UTF-8 byte, including zero's complement.
    const bytes=encode(value);
    rank=new Uint8Array(bytes.length*2+1);
    bytes.forEach((b,i)=>{rank[2*i+1]=255-b;});
    rank[bytes.length*2]=1;
  }
  return {name:w.name,id:row[w.key],rank,tie,row};
}
function localValues(w,row){
  const valid=(v,[kind,arg])=>kind==='?'?v===null||valid(v,arg):
    kind==='n'?Number.isFinite(v):typeof v===(kind==='b'?'boolean':'string');
  return w.fields.map(([field,type])=>{
    localCheck(Object.hasOwn(row,field)&&valid(row[field],type));
    return row[field];
  });
}
function localRead(w,entry){
  const pos=localPosition(w,entry.row);
  localCheck(entry.name===w.name&&entry.id===pos.id&&!indexedDB.cmp(pos.rank,entry.rank)&&!indexedDB.cmp(pos.tie,entry.tie));
  return localValues(w,entry.row);
}
function localRange(w){
  return IDBKeyRange.bound([w.name],[w.name,[]]);
}
async function localSchema(w,rows,catalog,install){
  const shape={key:w.key,order:w.order,desc:w.desc,fields:w.fields.map(([name,type])=>[name,type])};
  const saved=Object.hasOwn(catalog,w.name)?catalog[w.name]:undefined;
  if(saved!==undefined)localCheck(saved?.shape&&Number.isSafeInteger(saved.count)&&saved.count>=0);
  const old=saved?.shape;
  const same=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
  if(same(old,shape))return false;
  const incompatible=()=>{throw Error('Open the publication that matches the saved collection before editing.');};
  if(!install)incompatible();
  if(old){
    if(old.key!==w.key||old.order!==w.order||old.desc!==w.desc)incompatible();
    const added=new Map(w.fields.map(f=>[f[0],f]));
    for(const [name,type] of old.fields){
      if(!same(added.get(name)?.[1],type))incompatible();
      added.delete(name);
    }
    for(const field of added.values())if(field.length!==3)incompatible();
    if(added.size){
      const request=rows.openCursor(localRange(w));
      for(let cursor=await localRequest(request);cursor;cursor=await localRequest(request)){
        const entry=cursor.value;
        for(const [key,,value] of added.values())Object.defineProperty(entry.row,key,{value,enumerable:true});
        localRead(w,entry);
        await localRequest(cursor.update(entry));
        cursor.continue();
      }
    }
  }else localCheck(!await localRequest(rows.count(localRange(w))));
  Object.defineProperty(catalog,w.name,{value:{shape,count:saved?.count??0},enumerable:true,configurable:true});
  return true;
}
async function localApply(rows,p,catalog){
  const {w,op,row}=p,id=row[w.key],key=[w.name,id];
  const old=await localRequest(rows.get(key));
  if(old)localRead(w,old);
  const state=catalog[w.name];
  if(op==='Remove'){
    if(old)state.count--;
    return localRequest(rows.delete(key));
  }
  if(op==='Set'&&!old)throw Error('This row no longer exists. Select another row.');
  const next=op==='Set'?{...old.row,...row}:row;
  localValues(w,next);
  if(w.stamps){
    const first=await localRequest(rows.index('order').get(localRange(w)));
    const floor=first?.row[w.order];
    if(next[w.order]<=floor){
      const number=new Float64Array([floor===0?0:floor]);
      new BigUint64Array(number.buffer)[0]+=floor<0?-1n:1n;
      if(!Number.isFinite(number[0]))throw Error('No later timestamp is available.');
      next[w.order]=number[0];
    }
  }
  if(!old)state.count++;
  const entry=localPosition(w,next);
  await localRequest(op==='Add'?rows.add(entry):rows.put(entry));
}
async function localWindow(rows,w,total){
  const order=rows.index('order'),range=localRange(w);
  localCheck(Number.isSafeInteger(total)&&total>=0);
  const start=Math.max(0,Math.min(w.seek||0,total-128));
  let from=range;
  if(start){
    const request=order.openKeyCursor(range);
    const cursor=await localRequest(request);
    cursor.advance(start);
    from=IDBKeyRange.bound((await localRequest(request)).key,range.upper);
  }
  const entries=await localRequest(order.getAll(from,128));
  localCheck(entries.length===Math.min(total,128));
  return {w,total,start,values:entries.map(e=>localRead(w,e))};
}
async function localTransaction(db,windows,points,install){
  const edit=install||points.length;
  const tx=db.transaction(['catalog','rows'],edit?'readwrite':'readonly',{durability:edit?'strict':'default'});
  const done=new Promise((resolve,reject)=>{
    tx.oncomplete=resolve;
    tx.onabort=()=>reject(tx.error||Error('Storage interrupted. Reopen the page.'));
  });
  try{
    const rows=tx.objectStore('rows'),meta=tx.objectStore('catalog');
    const catalog=await localRequest(meta.get('collections'));
    localCheck(catalog&&Object.getPrototypeOf(catalog)===Object.prototype);
    let changed=false;
    for(const w of windows)if(await localSchema(w,rows,catalog,install))changed=true;
    for(const p of points)await localApply(rows,p,catalog);
    if(changed||points.length)await localRequest(meta.put(catalog,'collections'));
    const result=[];
    for(const w of windows)result.push(await localWindow(rows,w,catalog[w.name].count));
    await done;
    return result;
  }catch(error){
    try{tx.abort();}catch{}
    await done.catch(()=>{});
    throw error;
  }
}
