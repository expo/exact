import {expect, test} from 'bun:test';
import {mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {staticPublication} from '../serve/static-publication.mjs';
import {webPublisher} from './support/browser.mjs';

const cli=webPublisher(process.env.EXACT_WEB_PUBLISHER);
async function until(predicate,description){
  for(let i=0;i<400;i++){
    if(await predicate())return;
    await Bun.sleep(10);
  }
  throw Error('No '+description);
}

const socketApp = (origin, header='') => `type Book = { price: number }
source book() -> Book:
  url "${origin}/ws"
${header}component App:
  state following = true
  state count = 0
  state opens = 0
  state ends = 0
  resource last = book() when following as shape Book?
  action opened:
    opens = opens + 1
  action closed:
    ends = ends + 1
  action record:
    count = count + 1
  action reconnect:
    refresh last
  action toggle:
    following = !following
  view:
    column:
      text count testId="count"
      text (match last { case some(value) => value.price, case none => 0 }) testId="price"
      text opens testId="opens"
      text ends testId="ends"
      text (match failure(last) { case some(f) => f.message, case none => "ok" }) testId="error"
      button "Reconnect" press=reconnect
      button "Follow" press=toggle
`;
function socketFiles(root,origin,source,grants=['net.websocket '+origin]){
  writeFileSync(join(root,'app.contract'),source);
  writeFileSync(join(root,'app.json'),JSON.stringify({
    app:{id:'dev.exact.feed',name:'Feed'},grants,
    event_streams:{last:{on_open:'opened',on_event:'record',on_end:'closed',idle_ms:60000}}
  }));
}

test('WebSocket admission checks the origin, request headers and owner',()=>{
  const root=mkdtempSync(join(tmpdir(),'exact-grant-'));
  const origin='wss://stream.example.com';
  const check=(source,grants,target='web')=>{
    socketFiles(root,origin,source,grants);
    return Bun.spawnSync([cli,'check',target,'--json'],{cwd:root});
  };
  try{
    const good=check(socketApp(origin,'  header "Sec-WebSocket-Protocol" "graphql-transport-ws"\n'));
    expect(good.exitCode,good.stdout.toString()).toBe(0);
    for(const [source,grants,why] of [
      [socketApp(origin),['net.fetch https://stream.example.com'],'net.websocket '+origin],
      [socketApp(origin,'  header "Authorization" "token"\n'),undefined,'single-use ticket'],
      [socketApp('ws://127.0.0.1'),['net.websocket ws://127.0.0.1'],'loopback'],
      [socketApp(origin).replace('resource last','resource other'),undefined,'event_streams']
    ]){
      const bad=check(source,grants);
      expect(bad.exitCode).toBe(1);
      expect(bad.stdout.toString()).toContain(why);
    }
    expect(check(socketApp(origin),undefined,'windows').stdout.toString()).toContain('WebSocket');
  }finally{rmSync(root,{recursive:true,force:true});}
},30000);

test('WebSocket turns, idle deadline and retirement',async()=>{
  const root=mkdtempSync(join(tmpdir(),'exact-socket-'));
  const out=join(root,'site'),sockets=[],closes=[];
  let browser,serve;
  const server=Bun.serve({hostname:'127.0.0.1',port:0,
    async fetch(req,srv){
      if(srv.upgrade(req))return;
      const {found}=await serve('/');
      return new Response(found.body,{headers:{'Content-Type':'text/html','Content-Security-Policy':found.policy}});
    },
    websocket:{
      open(ws){sockets.push(ws);},
      message(){},
      close(ws,code){closes.push([sockets.indexOf(ws),code]);}
    }
  });
  try{
    const origin='ws://127.0.0.1:'+server.port;
    socketFiles(root,origin,socketApp(origin));
    const build=Bun.spawnSync([cli,'--static-web','build',root,'--dev','--out',out,'--json']);
    expect(build.exitCode,build.stdout.toString()).toBe(0);
    writeFileSync(out+'.json',build.stdout);
    serve=staticPublication(out);
    browser=await suiteBrowser();
    const page=await browser.newPage();
    await page.clock.install();
    await page.addInitScript(()=>{
      window.sockets=[];
      window.WebSocket=class extends WebSocket {
        constructor(...args){super(...args);window.sockets.push(this);}
      };
    });
    const show=(id,value)=>until(async()=>await page.getByTestId(id).textContent()===String(value),id+'='+value);
    const click=name=>page.getByRole('button',{name}).click();
    await page.goto(server.url.href);
    await show('opens',1);
    await page.clock.fastForward(40000);
    sockets[0].send('{"price":10}');
    await show('price',10);
    await page.clock.fastForward(40000);
    sockets[0].send('{"price":11}');
    await show('count',2);
    await click('Reconnect');
    await show('opens',2);
    await until(()=>closes.length===1,'refresh close');
    expect(closes).toEqual([[0,1000]]);
    await page.evaluate(()=>window.sockets[0].dispatchEvent(new MessageEvent('message',{data:'{"price":99}'})));
    await show('price',11);
    await page.clock.fastForward(60001);
    await show('ends',1);
    await show('error','Stream idle');
    for(const [i,frame] of [new Uint8Array([0]),'é'.repeat(32769),'{}'].entries()){
      await click('Reconnect');
      await show('opens',3+i);
      sockets[2+i].send(frame);
      await show('ends',2+i);
      if(!i)await show('error','Binary WebSocket message');
      if(i===1)await show('error','Event exceeds 64 KiB');
      await show('count',2);
    }
    await click('Reconnect');
    await show('opens',6);
    await click('Follow');
    await until(()=>closes.length===6,'gate close');
    await click('Follow');
    await show('opens',7);
    await page.goto('about:blank');
    await until(()=>closes.length===7,'page close');
    expect(closes.slice(-2)).toEqual([[5,1000],[6,1000]]);
  }finally{
    await browser?.close();
    server.stop(true);
    rmSync(root,{recursive:true,force:true});
  }
},45000);
