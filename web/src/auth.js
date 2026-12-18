const accountApp=/*account.app*/'',accountIssuer=/*account.issuer*/'',accountSession=/*account.session*/'',accountRows=/*account.rows*/[],accountScoped=/*account.scoped*/[],accountSignIn=/*account.sign-in*/-1,accountSignOut=/*account.sign-out*/-1;
// What each source and send held before any login asked: a fence puts these back.
const accountBlank=resources.map(row=>row.value),accountUnsent=mutations.map(m=>m.value);
// A name for this tab and for the request session: outside a secure context `randomUUID` is
// missing.
function accountId(){return typeof crypto.randomUUID==='function'?crypto.randomUUID():Math.random().toString(36).slice(2)+Date.now().toString(36);}
const accountTab=accountId();
// The login this page holds: null until the session confirms one, '' signed out, else the
// partition key [issuer, subject]. `accountWait` is a login another tab named, until the
// session confirms it; `accountHold` keeps every account-scoped source unasked and send
// unsent meanwhile. A page with no reader numbers its session asks; a reply is applied only
// if it is newer than the last applied and than the last fence.
let accountGen=0,accountKey=null,accountWait=null,accountHold=true,accountPart=null,accountOpening=Promise.resolve(null),accountAnswer=null,accountSeenNow=null,accountStage=0,accountAsked=0,accountApplied=0,accountRefusals=0,accountRetryTimer=null;
const accountPendingLeaves=new Map(),accountLeaveTtl=15000,accountMaxRefusals=3;
function accountClearLeaves(){for(const id of accountPendingLeaves.values())if(id!=null)clearTimeout(id);accountPendingLeaves.clear();}
function accountDropLeave(tab){const id=accountPendingLeaves.get(tab);if(id!=null)clearTimeout(id);return accountPendingLeaves.delete(tab);}
function accountCancelRetry(){if(accountRetryTimer!=null){clearTimeout(accountRetryTimer);accountRetryTimer=null;}}
// One channel per app and configured issuer: configurations on one origin never fence each
// other.
const accountChannel=(()=>{try{const c=new BroadcastChannel('exact-auth:'+accountApp+':'+accountIssuer);c.onmessage=e=>accountHeard(e.data);return c;}catch{return null;}})();
let accountPaused=false;
const accountRoutes=/*account.routes*/null;
/*routed{*/
// A tab opened after the broadcast cannot know a cookie change is pending.
// Readers hold a shared lock from the session check until they clear their
// answers. The writer queues its exclusive lock before asking them to yield.
function routedAccount(){
  const locks=globalThis.navigator?.locks,initial=read();
  let lease=null;
  function release(){
    lease?.end?.();
    lease=null;
  }
  return {
    release,
    ready:()=>!!lease?.end,
    acquire(){
      if(lease||!locks||!accountChannel)return;
      const reader=lease={};
      locks.request(accountChannel.name,{mode:'shared'},()=>{
        if(reader!==lease)return;
        return new Promise(end=>{reader.end=end;accountAsk();});
      }).catch(()=>{if(reader===lease)release();});
    },
    check(){
      if(!locks||!accountChannel)throw Error('routed sign-in needs Web Locks and BroadcastChannel');
      if(accountPendingLeaves.size||accountLeaving())throw Error('another login is pending');
    },
    fetch(request,options){
      const send=()=>fetch(request.url,options);
      if(!request.change)return send();
      release();
      const result=locks.request(accountChannel.name,{signal:options.signal},send);
      accountNotify();
      return result;
    },
    validate(raw){
      const valid=raw.subject?raw.state==='signed-in':raw.state==='signed-out';
      if(!valid||raw.error)throw Error('session unavailable');
      if(accountWait!==null&&accountKeyOf(raw.subject)!==accountWait)throw Error('session changed');
    },
    clear(){
      restore(initial);
      if(typeof routeLocals!=='undefined')routeLocals.clear();
      // A cached subtree can otherwise reuse a cleared local's rendered value.
      if(typeof bindingVersions!=='undefined')bindingVersions=bindingVersions.map(v=>v+1);
    },
    navigate(url){
      // The provider's URL belongs to the server. Skip link interception.
      publishing++;
      try{location.assign(url);}finally{publishing--;}
    },
  };
}
/*}else{*//*}routed*/
// A frozen document can miss a login change. Cache only the signed-out
// view and confirm the cookie again on restoration.
if(typeof addEventListener==='function'){
  addEventListener('pagehide',e=>{
    accountCancelRetry();
    accountPaused=true;
    accountRoutes?.release();
    if(!e.persisted){accountClearLeaves();accountChannel?.close();}
    else if(!accountLeaving())turn(()=>{accountFence();accountKey=null;});
  });
  addEventListener('pageshow',e=>{if(e.persisted){accountPaused=false;accountAsk();}});
}
// Route changes can reopen a reader while a peer's sign-out is in flight.
// Preserve the receiver and item of a component's mount gate.
function accountGate(indices,blocked){
  for(const i of indices){
    const gate=resources[i].gate;
    resources[i].gate=function(item){return !blocked()&&gate.call(this,item);};
  }
}
accountGate(accountScoped,()=>accountHold);
accountGate(accountRows,()=>accountPendingLeaves.size||accountLeaving()||accountRoutes&&!accountRoutes.ready());
function accountLeaving(){return mutations.some(m=>m.active.some(e=>e.source===accountSignOut||accountRoutes&&e.source===accountSignIn));}
// An account-scoped send, refused while the login is fenced.
function accountSend(){if(accountHold)throw Error('signed out');}
// The public account record a session answers (LLP 1172.009 E5), checked before any login
// changes.
function accountValid(raw){
  if(!raw||typeof raw!=='object'||Array.isArray(raw)||!['state','subject','error'].every(k=>typeof raw[k]==='string'))throw Error('expected the account record {state, subject, error}');
  accountRoutes?.validate(raw);
  return raw;
}
// The partition key of `subject` under the configured issuer: '' when signed out.
function accountKeyOf(subject){return subject?JSON.stringify([accountIssuer,subject]):'';}
function accountOut(i){try{return resources[i].decode({state:'signed-out',subject:'',error:''});}catch{return accountBlank[i];}}
// The fence, inside a turn: a new login generation, the partition closed, every account
// reader signed out and every account-scoped answer and send put back, so what the previous
// login asked lands nowhere (LLP 1172.009 E15). Account-scoped sources stay unasked until
// the session confirms the login.
function accountFence(){
  if(accountKey)accountRoutes?.clear();
  accountGen++;accountApplied=accountAsked;accountPart=null;accountOpening=Promise.resolve(null);accountHold=true;
  for(const i of accountRows)Object.assign(resources[i],{value:accountOut(i),pending:false,failed:false,failure:null,active:null});
  for(const i of accountScoped)Object.assign(resources[i],{value:accountBlank[i],pending:false,failed:false,failure:null,active:null});
  mutations.forEach((m,i)=>{m.value=accountUnsent[i];Object.assign(m,{failure:null,active:[],waiting:[],due:Infinity,next:Infinity,stalled:null});});
}
// Asks the session who is signed in: through the page's account readers, or itself when the
// page has none, never while a sign-out is in flight.
function accountAsk(){
  if(accountPaused||accountPendingLeaves.size||accountLeaving())return;
  if(accountRoutes&&!accountRoutes.ready())return accountRoutes.acquire();
  if(accountRows.length){turn(()=>{for(const i of accountRows)forced.add(i);});return;}
  const ask=++accountAsked;
  fetch(accountSession,{headers:{Accept:'application/json'},credentials:'same-origin',cache:'no-store',redirect:'error'})
    .then(response=>response.ok?response.json():null)
    .then(raw=>{
      if(!raw||ask<=accountApplied)return;
      let valid;try{valid=accountValid(raw);}catch{return;}
      if(accountCommit(turn(()=>accountSeen(valid)))!=='CommitRefused'){accountApplied=Math.max(accountApplied,ask);land();}
    })
    .catch(()=>{});
}
// A session answer, inside the turn that accepts it: every reader shows it, and a login
// other than the one held fences first (a first login raises the generation). Once the
// session confirms the login, every account-scoped source is asked again in this turn.
function accountSeen(raw){
  const subject=raw.state==='signed-in'?raw.subject:'',key=accountKeyOf(subject),moved=key!==accountKey,held=accountHold;
  if(moved){if(accountKey!==null)accountFence();else accountGen++;}
  for(const i of accountRows){try{resources[i].value=resources[i].decode(raw);}catch{}}
  if(moved)accountKey=key;
  accountWait=null;accountClearLeaves();
  accountSeenNow={key,subject,moved,tell:moved||held};
  if(accountHold){accountHold=false;for(const i of accountScoped)forced.add(i);}
}
// After the turn that took a session answer: once it committed, a new login opens its own
// partition and a new or confirmed one is told to the app's other tabs; a refused turn is
// fenced and retried with bounded exponential backoff.
function accountCommit(result){
  const seen=accountSeenNow;accountSeenNow=null;
  if(!seen)return result;
  if(result==='CommitRefused'){
    turn(()=>{accountFence();accountKey=null;});
    if(accountRefusals<accountMaxRefusals){
      const delay=Math.min(250*2**accountRefusals++,4000);
      accountCancelRetry();
      accountRetryTimer=setTimeout(()=>{accountRetryTimer=null;accountAsk();},delay);
    }
    return result;
  }
  accountRefusals=0;accountCancelRetry();
  if(seen.moved){accountOpening=seen.key?accountOpen(accountGen,seen.key):Promise.resolve(null);accountOpening.catch(()=>{});}
  if(seen.tell)accountChannel?.postMessage({tab:accountTab,subject:seen.subject,sure:true});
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
function accountNotify(){
  accountChannel?.postMessage({tab:accountTab,subject:'',sure:false});
}
function accountLeave(){
  accountRoutes?.check();
  accountFence();
  accountKey='';
  accountWait=null;
  accountClearLeaves();
  if(!accountRoutes)accountNotify();
}
// Another tab's login, the subject its session named: a different one fences at once, then
// the session is asked to confirm it. Every pending sign-out is tracked by its originating tab
// with a bounded TTL so a tab that closes mid-sign-out cannot permanently fence live peers.
// A tab whose own sign-out is in flight hears nothing until its own request settles.
function accountHeard(data){
  if(!data||data.tab===accountTab||typeof data.subject!=='string'||accountLeaving())return;
  const key=accountKeyOf(data.subject);
  if(!data.sure&&!key){
    accountDropLeave(data.tab);
    const id=setTimeout(()=>{if(accountPendingLeaves.delete(data.tab)&&!accountPendingLeaves.size&&accountHold)accountAsk();},accountLeaveTtl);
    accountPendingLeaves.set(data.tab,id);
    const result=turn(()=>{accountFence();accountKey='';accountWait=null;});
    if(result==='Accepted')accountRoutes?.release();
    land();
    return;
  }
  if(accountPendingLeaves.size){
    // A redirect returns in a new document with a different tab id. A
    // routed reader still has to acquire its lock behind every writer.
    if(!data.sure)return;
    if(accountRoutes)accountClearLeaves();
    else if(!accountDropLeave(data.tab)||accountPendingLeaves.size)return;
    accountWait=key;
    accountAsk();
    return;
  }
  if(key===accountKey||key===accountWait){if(data.sure&&accountHold)accountAsk();return;}
  turn(()=>{accountFence();accountKey=key?null:'';accountWait=key;});
  if(data.sure)accountAsk();
  land();
}
// After a delivery: a session answer takes effect, and a sign-in or sign-out that settled
// asks the session again (a sign-out's readers were asked in its own turn).
function accountAfter(entry,result){
  const answer=accountAnswer;accountAnswer=null;
  if(accountCommit(result)==='CommitRefused')return result;
  if(answer&&entry.mutation!==undefined&&(entry.source===accountSignIn||entry.source===accountSignOut)){
    if(entry.source===accountSignIn&&!answer.failure){
      if(accountContinue(answer.raw)&&accountRoutes)return result;
    }
    if(accountRoutes&&entry.source===accountSignOut&&answer.raw?.ok===true)accountWait='';
    if(accountRoutes||entry.source===accountSignIn||!accountRows.length)accountAsk();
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
    if(accountRoutes)accountRoutes.navigate(next.href);
    else location.assign(next.href);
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
if(accountRoutes||!accountRows.length)accountAsk();
