const accountApp=/*account.app*/'',accountIssuer=/*account.issuer*/'',accountSession=/*account.session*/'',accountRows=/*account.rows*/[],accountScoped=/*account.scoped*/[],accountSignIn=/*account.sign-in*/-1,accountSignOut=/*account.sign-out*/-1;
// What each source and send held before any login asked: a fence puts these back.
const accountBlank=resources.map(row=>row.value),accountUnsent=mutations.map(m=>m.value);
// A name for this tab and for the request session: outside a secure context `randomUUID` is
// missing.
function accountId(){return typeof crypto.randomUUID==='function'?crypto.randomUUID():Math.random().toString(36).slice(2)+Date.now().toString(36);}
const accountTab=accountId();
const initial=read(),loginHeader='Exact-Login',locks=navigator.locks;
let accountGen=0,accountLogin=null,accountRejected=null,accountWait=null,accountHold=true,accountPart=null;
let accountOpening=Promise.resolve(null),accountStage=0,accountAsked=0,accountSeenNow=null,accountTell='arrival';
let accountLease=null,accountPaused=false,accountRefusals=0,accountRetryTimer=null,accountCheck=null;
const accountPendingLeaves=new Map();
function accountClearLeaves(){for(const id of accountPendingLeaves.values())clearTimeout(id);accountPendingLeaves.clear();}
const accountChannel=new BroadcastChannel('exact-auth:'+accountApp+':'+accountIssuer);
accountChannel.onmessage=e=>accountHeard(e.data);

// Queue the writer before asking readers to yield. Even a new tab that
// missed the notice must wait behind that writer before checking its cookie.
function accountRelease(){
  accountLease?.end?.();
  accountLease=null;
}
function accountAcquire(){
  if(accountLease)return;
  const reader=accountLease={};
  locks.request(accountChannel.name,{mode:'shared'},()=>{
    if(reader!==accountLease)return;
    return new Promise(end=>{reader.end=end;accountAsk();});
  }).catch(()=>{if(reader===accountLease)accountRelease();});
}
addEventListener('pagehide',e=>{
  accountPaused=true;
  clearTimeout(accountRetryTimer);
  accountRelease();
  accountClearLeaves();
  if(!e.persisted)accountChannel.close();
  else turn(()=>accountFence());
});
addEventListener('pageshow',e=>{if(e.persisted){accountPaused=false;accountAsk();}});

function accountGate(indices,blocked){
  for(const i of indices){
    const gate=resources[i].gate;
    resources[i].gate=function(item){return !blocked()&&gate.call(this,item);};
  }
}
accountGate(accountScoped,()=>accountHold);
accountGate(accountRows,()=>!accountLease?.end||accountPendingLeaves.size||accountLeaving());
function accountLeaving(fresh=false){return mutations.some(m=>m.active.some(e=>e.request?.change&&(!fresh||!e.capability)));}
function accountSend(request,change=false){
  if(accountHold)throw Error('login changed');
  request.login=accountLogin;
  if(change){
    accountFence();
    request.change=true;
    accountTell=true;
  }
  return request;
}
// Copy the headers at dispatch. The development request trace retains
// the formatter's headers and must never see the login generation.
async function accountFetch(request,options){
  const url=new URL(request.url,location.href);
  const send=()=>fetch(url.href,options);
  if(url.origin!==location.origin)return send();
  if(request.check)request.ask=++accountAsked;
  else options.headers=[...options.headers,[loginHeader,request.login]];
  const gen=accountGen;
  let response;
  if(request.change){
    accountRelease();
    const result=locks.request(accountChannel.name,{signal:options.signal},send);
    accountChannel.postMessage({tab:accountTab,subject:'',sure:false});
    response=await result;
  }else response=await send();
  const value=response.headers.get(loginHeader);
  if(request.check){
    if(!value||!/(^|,)\s*no-store\s*(,|$)/i.test(response.headers.get('Cache-Control')))
      throw Error('Session needs Exact-Login and Cache-Control: no-store');
    request.login=value;
  }else if(value!==request.login){
    if(gen===accountGen&&!options.signal.aborted){
      accountRejected=request.login;
      accountTell=false;
      turn(()=>accountFence());
      accountChannel.postMessage({tab:accountTab,changed:true});
      accountAsk();
    }
    throw Error('Source did not confirm Exact-Login');
  }
  return response;
}
function accountValid(raw){
  if(!raw||typeof raw.subject!=='string'||raw.error!==''||raw.state!==(raw.subject?'signed-in':'signed-out'))
    throw Error('expected the account record {state, subject, error}');
}
function accountKeyOf(subject){return subject?JSON.stringify([accountIssuer,subject]):'';}
function accountReaders(raw){
  for(const i of accountRows){
    const row=resources[i],failure=raw.error?['error',raw.error,'']:null;
    const state={value:row.decode(raw),pending:false,failed:!!failure,failure,active:null};
    Object.assign(row,state);
    for(const j of row.members||[])Object.assign(resources[j],state);
  }
}
// A draft can copy any reply. Invalidate the whole login's slots, cached
// bindings and request owners together, including queued writes.
function accountFence(error=''){
  if(!accountHold){
    restore(initial);
    if(typeof routeLocals!=='undefined')routeLocals.clear();
    if(typeof bindingVersions!=='undefined')bindingVersions=bindingVersions.map(v=>v+1);
  }
  accountGen++;
  accountAsked++;
  accountCheck?.abort();
  accountPart=null;
  accountOpening=Promise.resolve(null);
  accountHold=true;
  accountLogin=null;
  accountReaders({state:error?'error':'signed-out',subject:'',error});
  for(const i of accountScoped){
    const row=resources[i],blank={value:accountBlank[i],pending:false,failed:false,failure:null,active:null};
    Object.assign(row,blank);
    for(const j of row.members||[])Object.assign(resources[j],blank,{value:row.initial()});
  }
  mutations.forEach((m,i)=>{
    const cancelled=m.waiting?.length||m.active.length||m.failure?.[0]==='login-changed';
    const failure=cancelled?['login-changed','login changed','']:null;
    m.value=accountUnsent[i];
    Object.assign(m,{failure,active:[],waiting:[],due:Infinity,next:Infinity,stalled:null});
  });
}
function accountAsk(){
  if(accountPaused||accountPendingLeaves.size||accountLeaving())return;
  if(!accountLease?.end)return accountAcquire();
  if(accountRows.length){turn(()=>{for(const i of accountRows)forced.add(i);});return;}
  accountCheck?.abort();
  accountCheck=new AbortController();
  const request={url:accountSession,check:true};
  accountFetch(request,{headers:{Accept:'application/json'},credentials:'same-origin',cache:'no-store',redirect:'error',signal:accountCheck.signal})
    .then(response=>response.ok?response.json():null)
    .then(raw=>accountConfirm(request,raw),error=>accountConfirm(request,null,error.message));
}
function accountConfirm(request,raw,error){
  if(request.ask!==accountAsked)return;
  const login=request.login;
  try{
    if(error)throw Error(error);
    accountValid(raw);
    const valid=raw.subject?login.length%4!==1&&/^[A-Za-z0-9_-]{22,}$/.test(login):login==='none';
    if(login===accountRejected||!valid)
      throw Error('Session needs a new Exact-Login');
    if(accountWait!==null&&raw.subject!==accountWait)throw Error('session changed');
  }catch(e){
    if(!accountRows.length)console.error('auth.web could not confirm the session and Exact-Login');
    return turn(()=>accountFence(e.message));
  }
  const result=accountCommit(turn(()=>accountSeen(raw,login)));
  if(result==='Accepted')land();
  return result;
}
function accountSeen(raw,login){
  const moved=accountLogin!==login;
  if(moved&&!accountHold){accountFence();accountTell=true;}
  accountReaders(raw);
  accountLogin=login;
  accountRejected=accountWait=null;
  accountSeenNow={subject:raw.subject,moved};
  if(accountHold){accountHold=false;for(const i of accountScoped)forced.add(i);}
}
function accountCommit(result){
  const seen=accountSeenNow;
  accountSeenNow=null;
  clearTimeout(accountRetryTimer);
  if(result==='CommitRefused'){
    turn(()=>accountFence());
    if(accountRefusals<3)accountRetryTimer=setTimeout(accountAsk,250*2**accountRefusals++);
    return result;
  }
  if(result!=='Accepted')return result;
  accountRefusals=0;
  if(seen.moved&&seen.subject){
    accountOpening=accountOpen(accountGen,accountKeyOf(seen.subject));
    accountOpening.catch(()=>{});
  }
  if(accountTell)accountChannel.postMessage({tab:accountTab,subject:seen.subject,sure:true,arrival:accountTell==='arrival'});
  accountTell=false;
  return result;
}
async function accountOpen(gen,key){
  let name,dir;
  try{
    const digest=new Uint8Array(await crypto.subtle.digest('SHA-256',new TextEncoder().encode(accountApp+'\n'+key)));
    name='account-'+Array.from(digest.subarray(0,16),b=>b.toString(16).padStart(2,'0')).join('');
    dir=await(await navigator.storage.getDirectory()).getDirectoryHandle(name,{create:true});
  }catch(error){throw Error('account storage is unavailable: '+(error?.message||error),{cause:error});}
  return gen===accountGen?accountPart={gen,name,dir}:null;
}
function accountHeard(data){
  if(!data||data.tab===accountTab||accountLeaving()||accountPaused)return;
  accountTell=false;
  if(data.sure===false){
    clearTimeout(accountPendingLeaves.get(data.tab));
    const id=setTimeout(()=>{if(accountPendingLeaves.delete(data.tab))accountAsk();},15000);
    accountPendingLeaves.set(data.tab,id);
    if(turn(()=>accountFence())==='Accepted')accountRelease();
    return;
  }
  // A provider can return in a different document. The lock still
  // orders its session check after every pending account POST.
  if(data.arrival)accountClearLeaves();
  else if(accountPendingLeaves.size){
    clearTimeout(accountPendingLeaves.get(data.tab));
    if(!accountPendingLeaves.delete(data.tab)||accountPendingLeaves.size)return;
  }
  accountWait=data.changed?null:data.subject;
  turn(()=>accountFence());
  accountAsk();
}
function accountReceive(entry,reply,apply){
  const answer=decodeReply(entry,reply),request=entry.request;
  if(request.check)return accountConfirm(request,answer.raw,answer.failure?.[1]);
  const result=turn(apply(answer));
  if(request.change){
    if(entry.source===accountSignIn&&!answer.failure&&accountContinue(answer.raw))return result;
    if(entry.source===accountSignOut&&answer.raw?.ok===true)accountWait='';
    accountAsk();
  }
  return result;
}
// A sign-in that succeeded may continue at another page, a provider's authorization page:
// one on this page's origin or the configured issuer's, whose own URL is HTTPS or HTTP to a
// loopback host (a `blob:` URL carries the origin inside it). Every other origin and scheme
// is refused.
function accountContinue(raw){
  if(!raw||raw.ok!==true||typeof raw.location!=='string')return;
  let next,issuer;
  try{next=new URL(raw.location,location.href);issuer=new URL(accountIssuer);}catch{return;}
  const web=next.protocol==='https:'||next.protocol==='http:'&&['127.0.0.1','localhost','[::1]'].includes(next.hostname);
  if(web&&(next.origin===location.origin||next.origin===issuer.origin)){
    // A continuation belongs to the server. Skip the router's link interception.
    /*routed{*/publishing++;
    try{location.assign(next.href);}finally{publishing--;}/*}else{*/location.assign(next.href);/*}routed*/
    return true;
  }
}
function accountStill(gen){if(gen!==accountGen)throw Error('signed out');}
// The open partition of the login that holds, with its generation. A partition that cannot
// open rejects with why storage is unavailable (LLP 1172.009 E11).
async function accountFile(name){
  if(name!==undefined&&(typeof name!=='string'||!name||name.startsWith('.')||/[/\\\0]/.test(name)))throw TypeError('a note name is a file name not beginning with "."');
  const gen=accountGen,part=await accountOpening;
  if(!part||part.gen!==gen)throw Error('signed out');
  accountStill(gen);
  return {gen,part};
}
r.exactAccount=Object.freeze({
  partition:()=>accountPart&&accountPart.gen===accountGen?accountPart.name:null,
  async list(){
    const {gen,part}=await accountFile(),names=[];
    for await(const name of part.dir.keys())if(!name.startsWith('.'))names.push(name);
    accountStill(gen);
    return names.sort();
  },
  async read(name){
    const {gen,part}=await accountFile(name);
    let text=null;
    try{text=await(await(await part.dir.getFileHandle(name)).getFile()).text();}
    catch(error){if(error.name!=='NotFoundError'){accountStill(gen);throw error;}}
    accountStill(gen);
    return text;
  },
  // A write is staged under a hidden name and moved into place only while the login it began
  // under holds, and checked again once in place. A refused write removes its stage, and the
  // name too once it was placed or created, from the directory of the login it began under,
  // so the name it would have written never appears.
  async write(name,text){
    const {gen,part}=await accountFile(name),stage='.stage-'+accountTab+'-'+ ++accountStage;
    const put=async handle=>{
      const out=await handle.createWritable();
      try{await out.write(text);accountStill(gen);await out.close();}
      catch(error){await out.abort().catch(()=>{});throw error;}
    };
    let prior=null;
    try{prior=await(await(await part.dir.getFileHandle(name)).getFile()).arrayBuffer();}
    catch(error){if(error.name!=='NotFoundError'){accountStill(gen);throw error;}}
    accountStill(gen);
    const file=await part.dir.getFileHandle(stage,{create:true});
    let placed=false;
    try{
      await put(file);
      accountStill(gen);
      if(typeof file.move==='function'){await file.move(name);placed=true;}
      else{
        placed=prior===null;
        await put(await part.dir.getFileHandle(name,{create:true}));
        placed=true;
        await part.dir.removeEntry(stage);
      }
      accountStill(gen);
    }catch(error){
      await part.dir.removeEntry(stage).catch(()=>{});
      if(placed){
        if(prior===null)await part.dir.removeEntry(name).catch(()=>{});
        else{
          try{
            const out=await(await part.dir.getFileHandle(name,{create:true})).createWritable();
            await out.write(prior);await out.close();
          }catch{}
        }
      }
      throw error;
    }
  },
});
accountAsk();
