import {expect,test} from 'bun:test';
import {readFileSync} from 'node:fs';
import {chromium,firefox,webkit} from 'playwright-core';

// Run the published reader against actual IndexedDB. The host records every
// delivered window and named outcome so the model can inspect offscreen rows.
const runtime=['store','reader'].map(part=>readFileSync(new URL('../src/local-'+part+'.js',import.meta.url),'utf8')).join('\n');
const fixture=`<!doctype html><body><script>
const r=document.body,localBase=location.pathname,localApp='schedule';
const args=new URLSearchParams(location.search),next=args.has('next');
const localWindows=Array.from({length:+args.get('n')},(_,i)=>({
  name:'notes'+i,key:'id',order:'rank',desc:!i,slot:i,pending:i+2,current:i+4,failure:i+6,
  fields:[['id',['s']],['rank',['n']],...(next?[['tag',['s'],'new']]:[])]
}));
const slots=[],open=IDBFactory.prototype.open;
addEventListener('pageshow',event=>window.restored=event.persisted);
if(args.has('blocked'))IDBFactory.prototype.open=()=>{throw new DOMException('blocked','SecurityError')};
function write(i,v){slots[i]=v;}
function turn(body){
  const outer=localEdit;
  try{localEdit=[];body();localCommit();}
  finally{localEdit=outer;}
}
${runtime}
async function run({ops,full,trap}){
  const proto=IDBObjectStore.prototype,originals={};
  let request=0;
  for(const method of ['add','put','delete']) {
    originals[method]=proto[method];
    proto[method]=function(...args){
      if(++request===full)throw new DOMException('quota','QuotaExceededError');
      return originals[method].apply(this,args);
    };
  }
  const keys=[];
  try{
    try{
      turn(()=>{
        for(const [i,op,id,rank] of ops){
          const w=localWindows[i];
          localPoint(w,op,op==='Remove'?id:[id,rank,'new'],w.fields.map(f=>f[0]),8,9);
          keys.push(op==='Add'?localMadeKey():id);
          if(trap)throw Error('stopped');
        }
      });
    }catch(e){if(e.message!=='stopped')throw e;return {failure:e.message};}
    while(localLatest.size)await new Promise(resolve=>setTimeout(resolve,0));
    return {keys,failure:slots[9]?.[1]};
  }finally{Object.assign(proto,originals);}
}
async function snapshot(){
  const all=[];
  for(const w of localAll){
    const rows=[];
    for(let seek=0;seek===0||seek<w.total;seek+=128){
      w.seek=seek;
      await localRun([w]);
      if(slots[w.failure])throw Error(slots[w.failure][1]);
      rows.push(...slots[w.slot].slice(seek-w.start));
    }
    all.push(rows);
  }
  return all;
}
</script>`;

async function scenario(context,pages,url,seed){
  let state=Math.imul(seed,2654435761);
  const draw=n=>Math.floor(((state=(Math.imul(state,1664525)+1013904223)>>>0)/2**32)*n);
  const n=1+draw(2),size=(seed*179)%401,model=Array.from({length:n},()=>new Map());
  const tabs=pages.slice(0,2+draw(2));
  const home=url+seed+'?n='+n;
  const load=async(page,href)=>{
    await page.goto(href);
    await page.waitForFunction(()=>localAll.every(w=>slots[w.pending]===false));
  };
  const [a,b]=tabs;
  const blocked=draw(5)===0;
  await Promise.all(tabs.map(page=>load(page,home+(blocked&&page===a?'&blocked':''))));
  if(blocked){
    expect(await a.evaluate(()=>!!slots[6])).toBe(true);
    await a.evaluate(()=>{IDBFactory.prototype.open=open;history.replaceState(null,'',location.href.split('&blocked')[0]);dispatchEvent(new Event('focus'));});
    await a.waitForFunction(()=>slots[4]);
  }
  const initial=[];
  for(let i=0;i<size;i++){
    const index=draw(n),id=String(i),rank=draw(30);
    model[index].set(id,rank);
    initial.push([index,id,rank]);
  }
  await a.evaluate(async rows=>{
    const tx=localDB.transaction(['catalog','rows'],'readwrite');
    const meta=tx.objectStore('catalog'),catalog=await localRequest(meta.get('collections'));
    for(const [i,id,rank] of rows){
      const w=localAll[i];
      tx.objectStore('rows').add(localPosition(w,{id,rank}));
      catalog[w.name].count++;
    }
    meta.put(catalog,'collections');
    await new Promise((resolve,reject)=>{tx.oncomplete=resolve;tx.onabort=reject;});
  },initial);
  const action=async(page,ops,reason)=>{
    const result=await page.evaluate(arg=>run(arg),{ops,trap:reason==='stopped',full:reason==='full'?1+draw(ops.length+1):0});
    if(reason){expect(result.failure).toContain(reason);return;}
    expect(result.failure).toBeUndefined();
    ops.forEach(([i,op,,rank],k)=>{
      if(op==='Remove')model[i].delete(result.keys[k]);
      else model[i].set(result.keys[k],rank);
    });
  };
  const put=()=>[draw(n),'Put',String(draw(size+10)),draw(25)];
  const add=()=>[draw(n),'Add','',draw(25)];
  const near=()=>{const i=draw(n),keys=[...model[i].keys()];return [i,'Set',keys[draw(keys.length)],draw(30)];};
  await action(a,[add(),put()]);
  await action(b,[put(),add()],'full');
  await action(a,[add(),put()],'stopped');
  await action(b,[put(),[0,'Set','gone',2]],'no longer');
  const upgrade=draw(2);
  if(upgrade){
    await load(b,home+'&next');
    await action(a,[add()],'matches');
    await Promise.all(tabs.filter(t=>t!==b).map(t=>load(t,home+'&next')));
  }
  const offline=draw(4)===0;
  if(offline)await context.setOffline(true);
  await Promise.all([action(a,[add()]),action(b,[add()])]);
  const set=near();
  if(set[2]!==undefined)await action(b,[set]);
  const remove=near();
  await action(tabs.at(-1),[[remove[0],'Remove',remove[2]??'gone'],put()]);
  if(offline)await context.setOffline(false);
  switch(draw(5)){
    case 0:await a.reload();break;
    case 1:{
      const before=a.url();
      await a.evaluate(()=>{location.href='/away';});
      await a.waitForURL('**/away');
      await a.evaluate(()=>history.back());
      await a.waitForURL(before,{waitUntil:'commit'});
      break;
    }
    case 2:await a.evaluate(()=>localDB.dispatchEvent(new Event('versionchange')));break;
    case 3:await a.close();tabs[0]=pages[0]=await context.newPage();await load(tabs[0],home+(upgrade?'&next':''));break;
    case 4:await a.evaluate(()=>{for(const w of localAll){w.seek=200;localRun([w]);}});break;
  }
  const fresh=await context.newPage();
  try{
    await load(fresh,home+(upgrade?'&next':''));
    const expected=model.map((m,i)=>[...m].sort(([a,x],[b,y])=>(i?x-y:y-x)||(a<b?-1:1))
      .map(row=>upgrade?[...row,'new']:row));
    await Promise.all([...tabs,fresh].map(async page=>{
      await page.waitForFunction(()=>localAll.every(w=>w.ready)&&!!localDB);
      expect(await page.evaluate(()=>snapshot())).toEqual(expected);
    }));
    return await tabs[0].evaluate(()=>!!window.restored);
  }finally{await fresh.close();}
}

for(const engine of [chromium,firefox,webkit])test(engine.name()+' collection schedules',async()=>{
  const server=Bun.serve({hostname:'127.0.0.1',port:0,fetch:req=>new Response(req.url.endsWith('/away')?'<!doctype html><title>Away</title>':fixture,{headers:{'Content-Type':'text/html'}})});
  const browser=await engine.launch(engine===chromium?{channel:'chromium',ignoreDefaultArgs:['--disable-back-forward-cache']}:{});
  const count=Number(process.env.EXACT_SCHEDULES|| (engine===chromium?1500:200));
  try{
    let at=0,restored=0;
    await Promise.all(Array.from({length:2},async()=>{
      const context=await browser.newContext();
      const pages=await Promise.all(Array.from({length:3},()=>context.newPage()));
      while(at<count){
        const seed=at++;
        try{if(await scenario(context,pages,server.url.href,seed))restored++;}
        catch(e){console.error('seed',seed);throw e;}
        if(seed%50===0)console.log(engine.name(),seed);
      }
    }));
    console.log(engine.name(),count,'schedules,',restored,'cache restores');
  }finally{await browser.close();server.stop(true);}
},3600000);
