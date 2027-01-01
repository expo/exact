// The store of `host.web.pictureCache` (LLP 1162.003 D4). `caches` exists only in a secure context.
// Without it, or when it refuses, each picture comes from the server.
const PICTURE_COUNT=4096,PICTURE_BYTES=134217728,PICTURE_SAVES=64;
let pictureAccount,pictureLogin=0,pictureFresh=new Set(),pictureCleared,pictureSaving,pictureRoom=null;
// The pictures that are not saved yet, by key. A row can come back before the browser has saved one.
const pictureWaiting=new Map();
// Before a turn sends its requests. A page also starts here, so an empty account clears the store
// that another visit left. A reply for the account before it is not saved.
function observeAccount(){
  const account=read()[/*account*/];
  if(account===pictureAccount)return;
  pictureAccount=account;pictureLogin++;pictureRoom=null;pictureWaiting.clear();
  if(!account)pictureCleared=(async()=>{await pictureCleared;await caches.delete(PICTURE_STORE);})().catch(()=>{});
}
// Lets the transport ask the store before it sends the request of `entry`.
function askStore({request,resource}){
  const {url,kept}=request,account=pictureAccount,login=pictureLogin;
  // An entry's `forced` also holds for a resource that opens again.
  const fresh=pictureFresh.has(resources[resource].family??resource);
  if(account)request.ask=async options=>{
    let keep;
    try{
      await pictureCleared;
      // Clearing the store orphans this handle, so what is still written to it is never read.
      const store=await caches.open(PICTURE_STORE);
      const key=location.origin+'/?'+encodeURIComponent(JSON.stringify([account,kept,url]));
      if(fresh){pictureWaiting.delete(key);await store.delete(key);}
      else{
        const picture=pictureWaiting.get(key)??await (await store.match(key))?.blob();
        if(picture&&login===pictureLogin)return new Response(picture);
      }
      keep=picture=>login===pictureLogin&&savePicture(store,key,picture);
    }catch{}
    const response=await fetch(url,options);
    if(keep&&permitsKeeping(response))response.keep=()=>keep(response.picture);
    return response;
  };
}
// The store belongs to one origin, so `Origin` tells no two replies apart.
function permitsKeeping({status,headers}){
  const every=(name,allows)=>(headers.get(name)||'').split(',').every(part=>allows(part.trim().toLowerCase()));
  return status===200&&every('vary',name=>!name||name==='origin'||name==='accept-encoding')
    &&every('cache-control',part=>!/^(no-store|no-cache|max-age\s*=\s*"?0+"?$)/.test(part));
}
// One picture at a time, so that each finds the room that the one before it left.
function savePicture(store,key,picture){
  const {size}=picture;
  pictureWaiting.set(key,picture);
  pictureSaving=(async()=>{
    await pictureSaving;
    // A sign-out or a `refresh` has taken it back.
    if(pictureWaiting.get(key)!==picture)return;
    // Other tabs save too, so count again now and then.
    if(!pictureRoom||!pictureRoom.saves||!pictureRoom.count||pictureRoom.bytes<size)pictureRoom=await makeRoom(store,size);
    pictureRoom.saves--;pictureRoom.count--;pictureRoom.bytes-=size;
    // The size is on the key, because `keys` reads no picture.
    await store.put(new Request(key,{headers:{'exact-size':size}}),new Response(picture,{headers:{'content-type':picture.type}}));
  })().catch(error=>console.warn('Cannot save a picture. '+error))
    .then(()=>{if(pictureWaiting.get(key)===picture)pictureWaiting.delete(key);});
}
// `keys` gives the oldest first. A full store loses a sixteenth, so that not every save counts.
async function makeRoom(store,size){
  const keys=await store.keys(),sizes=keys.map(key=>+key.headers.get('exact-size'));
  let count=keys.length,bytes=sizes.reduce((sum,size)=>sum+size,0);
  if(count>=PICTURE_COUNT||bytes+size>PICTURE_BYTES)
    for(let i=0;i<keys.length&&(count>PICTURE_COUNT*15/16||bytes+size>PICTURE_BYTES*15/16);i++){
      await store.delete(keys[i]);count--;bytes-=sizes[i];
    }
  return {saves:PICTURE_SAVES,count:PICTURE_COUNT-count,bytes:PICTURE_BYTES-bytes};
}
