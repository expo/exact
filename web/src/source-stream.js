function $sourceCall(fn,args,receiver){
  const pure=fn.pure===true, value=Reflect.apply(fn,receiver,args);
  if(!pure)return value;
  if(value instanceof ReadableStream)value.cancel().catch(()=>{});
  else if(typeof value?.then==='function')Promise.resolve(value).catch(()=>{});
  else return value;
  throw TypeError('A pure source must return a synchronous value');
}
// Readers belong to committed requests. Retire after commit so rollback leaves
// the previous reader live. A late module may return a stream after retirement.
const $readers=new Map();
function $retireSources(all=false){
  for (const [i,{seq,reader}] of $readers) {
    if (all||resources[i]?.seq!==seq) {
      $readers.delete(i);
      reader.cancel().catch(()=>{});
    }
  }
}
addEventListener('pagehide',e=>{if(!e.persisted)$retireSources(true)});
r.addEventListener('exact-retire',()=>{hidden=true;$retireSources(true)});
async function $sourceResult(i, seq, value, settle){
  /*client{*/const iterator=value instanceof $clientReader;
  if(iterator&&value.signal.aborted){
    value.cancel().catch(()=>{});
    return settle(false,value.signal.reason);
  }
  if(!iterator&&!(value instanceof ReadableStream))return settle(true,value);
  /*}else{*/if (!(value instanceof ReadableStream)) return settle(true,value);/*}client*/
  if (hidden || resources[i]?.seq!==seq) return value.cancel().catch(()=>{});
  let reader;
  try {
    reader=/*client{*/iterator?value.getReader(i,settle):/*}else{*//*}client*/value.getReader();
    $readers.set(i,{seq,reader});
    for (;;) {
      const {done,value}=await reader.read();
      if ($readers.get(i)?.reader!==reader) break;
      if (done) {
        if (resources[i]?.pending) settle(false,Error("Stream ended without a reply"));
        break;
      }
      settle(true,value);/*client{*/
      if($readers.get(i)?.reader!==reader)break;
      if(iterator&&resources[i]?.failed){
        reader.cancel().catch(()=>{});
        break;
      }/*}else{*//*}client*/
    }
  } catch (e) {
    /*client{*/if(iterator){
      if($readers.get(i)?.reader!==reader)return;
      reader.cancel().catch(()=>{});
    }
    /*}else{*//*}client*/settle(false,e);
  } finally {
    reader?.releaseLock();
    if ($readers.get(i)?.reader===reader) $readers.delete(i);
  }
}
