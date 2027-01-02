const localAll=Object.values(localWindows);
const localName='exact:'+JSON.stringify([localBase,localApp]);
let localEdit=[],localDB,localChannel,localClosed=false,localRefresh=false;
let localQueue=Promise.resolve();
const localLatest=new Map();
function localMadeKey(){
  const p=localEdit.at(-1);
  return p.row[p.w.key];
}
function localPoint(w,op,value,names,pending,failure){
  const row=op==='Remove'?{[w.key]:value}:Object.fromEntries(names.map((name,i)=>[name,value[i]]));
  if(op==='Add')row[w.key]=Array.from(crypto.getRandomValues(new Uint8Array(16)),n=>n.toString(16).padStart(2,'0')).join('');
  localEdit.push({w,op,row,pending,failure});
}
function localCommit(){
  if(!localEdit.length)return;
  const edit=localEdit;
  for(const p of edit)if(p.pending!==undefined)localLatest.set(p.pending,edit);
  localRun([...new Set(edit.map(p=>p.w))],edit);
  queueMicrotask(()=>turn(()=>{
    for(const p of edit)if(localLatest.get(p.pending)===edit){
      write(p.pending,true);
      write(p.failure,null);
    }
  }));
}
function localRun(windows,points=[],install=false){
  localQueue=localQueue.then(async()=>{
    if(localClosed)return;
    if(!points.length)localRefresh=false;
    let result=[],failure=null;
    try{
      if(!localDB){
        localDB=await localOpen(localName);
        if(localClosed)return localDB.close();
        localDB.onversionchange=()=>{
          localDB.close();
          localReload();
        };
      }
      result=await localTransaction(localDB,windows,points,install);
      if(points.length)localChannel?.postMessage(1);
    }catch(e){
      failure=['storage',e.name==='QuotaExceededError'?'Storage is full. Free space and try again.':
        e.name==='VersionError'?'Open the newer publication to use these rows.':
        e instanceof DOMException?'Allow site storage and reopen the page.':e.message,String(e.name)];
    }
    if(localClosed)return;
    turn(()=>{
      for(const w of windows){
        write(w.pending,false);
        write(w.current,!failure);
        write(w.failure,failure);
      }
      for(const {w,total,start,values} of result){
        w.start=start;
        w.total=total;
        write(w.slot,values);
      }
      for(const p of points)if(localLatest.get(p.pending)===points){
        localLatest.delete(p.pending);
        write(p.pending,false);
        write(p.failure,failure);
      }
    });
  });
}
function localReload(){
  if(!localRefresh){
    localRefresh=true;
    localRun(localAll);
  }
}
function localScroll(w,node,pitch){
  const at=Math.floor(node.scrollTop/pitch);
  const seek=Math.min(Math.max(0,at-48),Math.max(0,w.total-128));
  if(seek!==w.seek&&(at<w.start+24||at>=w.start+80)){
    w.seek=seek;
    localReload();
  }
}
function localRestore(event){
  if(event.persisted)localReload();
}
function localClose(event){
  if(event.persisted)return;
  localClosed=true;
  localDB?.close();
  localChannel?.close();
  removeEventListener('pageshow',localRestore);
  removeEventListener('focus',localReload);
  removeEventListener('pagehide',localClose);
}
addEventListener('pagehide',localClose);
addEventListener('pageshow',localRestore);
addEventListener('focus',localReload);
r.addEventListener('exact-retire',localClose,{once:true});
try{
  localChannel=new BroadcastChannel(localName);
  localChannel.onmessage=localReload;
}catch{}
localRun(localAll,[],true);
