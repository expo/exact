// Runs in the page of an authored test. A request stays here, in the order the app made it,
// until the test has its reply. Only then does the browser send it.
export function holdRequests(){
  const {fetch:load,Worker}=self,rows=[];
  // Calls, and requests that the app has no record of, have no tickets of the app's.
  let next=0,calls=2**40;
  const requests=()=>document.body?.sessionHost?.frame().requests??[];
  const painted=()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
  const login=({state,subject})=>state==='signed-in'?'exact-test-login-0000000'+
    [...new TextEncoder().encode(subject)].map(byte=>byte.toString(16).padStart(2,'0')).join(''):'none';
  // The app's own record of a request, which one row takes.
  const claim=(method,href)=>requests().find(w=>w.method===method&&new URL(w.url,location).href===href&&
    !rows.some(r=>r.record?.ticket===w.ticket));
  // The test answers the source `name`, or its own function runs. `caller` has the name of the
  // mutation and says whether the app still waits.
  const call=(name,run,caller)=>new Promise((resolve,reject)=>
    rows.push({caller,ticket:calls++,run,resolve,reject,method:'call',url:name,headers:[],body:''}));
  // The page asks who is signed in, or signs a person in or out.
  function account(name,method,href){
    let record;
    queueMicrotask(()=>record=claim(method,href));
    return call(name,()=>({state:'signed-out',subject:'',error:''}),
      {get target(){return record?.target??'';},get ticket(){return record?.ticket;},live:()=>!record||requests().some(w=>w.ticket===record.ticket)});
  }
  // Whether a step of the test answers this path of the page's origin. A folder of files that the
  // publisher made takes a prefix inside it, so that `"/"` leaves the texts and images alone.
  const answered=(method,path)=>exactRequests.paths.some(rule=>path.startsWith(rule.prefix)&&(!rule.method||rule.method===method)&&
    rule.prefix.startsWith(/^\/(assets|exact-texts)\//.exec(path)?.[0]??'/'));
  function hold(row){
    // The app has a record of each request it makes once the turn ends, except for a stream and for
    // a request that one of its functions makes. The page loads its own files, such as texts,
    // without one.
    queueMicrotask(()=>{
      const {method,href,stream}=row,{origin,protocol}=new URL(href);
      const record=claim(method,href);
      if(record||stream)return rows.push({...row,record});
      const published=origin===location.origin,url=published?href.slice(origin.length).split('#')[0]:row.url;
      if(published?!answered(method,url):!protocol.startsWith('http'))return row.send();
      // Without a step, a request to the page's origin goes to the published files.
      rows.push({...row,url,published,bare:{awaited:!published&&!!self.exactCase?.busy()},record:{ticket:calls++}});
    });
  }
  // The requests without a record that will still get a reply.
  const open=()=>rows.filter(r=>r.bare&&!r.bare.done&&!r.bare.skipped&&!r.signal?.aborted);
  self.exactRequests={
    // The addresses that sign a person in and out, and the calls that wait: each one, or named sources.
    accounts:[],
    calls:[],
    // The paths of the page's origin that the test answers.
    paths:[],
    // The oldest request the test has not read.
    async next(){
      const row=rows[next];
      if(!row)return null;
      next++;
      const {signal,stream=false,method,bare}=row;
      const body=typeof row.body==='string'?row.body:[...new Uint8Array(await row.body.arrayBuffer())];
      const {ticket=0,target='',forced=false,headers=row.headers}=
        row.caller?{ticket:row.ticket,target:row.caller.target}:row.record??{};
      // The test server's port is not the app's. A source of the page's origin declares a path.
      const {origin}=location,url=row.url.startsWith(origin+'/')?row.url.slice(origin.length):row.url;
      return {live:!signal?.aborted,stream,imported:!!row.caller?.imported,awaited:bare?.awaited,work:{ticket,target,method,url,body,headers,forced:!!forced}};
    },
    waiting:()=>next<rows.length,
    open:()=>open().length>0,
    skip(ticket){
      const row=rows.find(r=>r.record?.ticket===ticket);
      row.bare.skipped=true;
      if(row.published)row.send();
    },
    unanswered:()=>rows.filter(r=>r.stream||r.bare?.skipped&&!r.published).map(r=>r.method+' '+r.href),
    // Empty if the app cancelled the request.
    url(ticket){
      const {signal,href}=rows.find(r=>r.record?.ticket===ticket);
      return signal?.aborted?'':href.split('#')[0];
    },
    // The app has the reply once the request leaves its list, and a function once its `fetch` ends.
    async send(ticket,failure){
      const {bare,send,reject}=rows.find(r=>r.record?.ticket===ticket);
      if(bare){
        bare.done=true;
        if(!failure)await send();
        else reject(failure.kind==='Timeout'?new DOMException(failure.message,'TimeoutError'):new TypeError(failure.message));
      }else if(failure)document.body.sessionHost.reply(ticket,failure);
      else send();
      do await painted();while(requests().some(w=>w.ticket===ticket));
    },
    // Run the call's own function, or give the app a result.
    async call({ticket,run,value,failure}){
      const row=rows.find(r=>r.ticket===ticket);
      if(run){
        row.own=new Promise(done=>done(exactCase.run(row.url,row.run)));
        row.own.catch(()=>{});
      }else if(failure)row.reject(Object.assign(Error(failure.message),{code:failure.code}));
      else row.resolve(value===undefined?row.own:value);
      await painted();
    },
    live:()=>[...requests(),...rows.filter(r=>r.caller?.live()),...open().map(r=>r.record)].map(w=>w.ticket),
    // The runner knows a call by the ticket of its row.
    failed:found=>found.map(({read,...f})=>({...f,ticket:rows.find(({caller})=>caller&&
      (f.ticket?caller.ticket===f.ticket:read&&caller.read===read))?.ticket??f.ticket})),
  };
  self.fetch=(url,options)=>new Promise((resolve,reject)=>{
    const whole=url instanceof Request,sent=new Request(whole?url.clone():url,options);
    const {method,url:href}=sent,given=[...sent.headers],signal=options?.signal??(whole?url.signal:undefined);
    signal?.throwIfAborted();
    signal?.addEventListener('abort',()=>reject(signal.reason));
    const asked=exactRequests.accounts.find(a=>a.method===method&&new URL(a.url,location).href===href);
    if(asked)return account(asked.name,method,href).then(value=>{
      const [,sent]=given.find(([name])=>name==='exact-login')??[];
      resolve(Response.json(value,{headers:{'Exact-Login':sent??login(value),'Cache-Control':'no-store'}}));
    },reject);
    hold({url:whole?href:String(url),href,method,headers:given,signal,reject,
      body:typeof options?.body==='string'?options.body:sent.body?sent:'',
      stream:!!options?.eventStream,
      send:()=>load(url,options).then(resolve,reject)});
  });
  // A socket stays unconnected.
  self.WebSocket=class{
    static OPEN=1;
    readyState=0;
    constructor(url){hold({url,href:new URL(url,location).href,method:'GET',headers:[],body:'',stream:true});}
    close(){}
  };
  // A public client keeps its tokens in this worker and sends the app's requests from there.
  self.Worker=function(url,options){
    if(url!=='/exact-oauth-worker.js')return new Worker(url,options);
    return {postMessage({check,change,login:sent,url,method,headers,body},[port]=[]){
      if(!port)return;
      const cancel=new AbortController(),name=check?'exactAccount':change;
      port.onmessage=()=>cancel.abort();
      const failed=()=>port.postMessage({failed:true});
      if(name)return account(name,method,new URL(url,location).href)
        .then(record=>port.postMessage({login:sent??login(record),record}),failed);
      self.fetch(url,{method,headers,body,signal:cancel.signal}).then(
        ({status,body})=>port.postMessage({login:sent,status,stream:body},body?[body]:[]),failed);
    }};
  };
  self.__exactSourceCall=(name,args,run,entry)=>{
    const {calls}=exactRequests;
    return calls===true||calls.includes(name)?call(name,run,entry):exactCase.run(name,run);
  };
}
