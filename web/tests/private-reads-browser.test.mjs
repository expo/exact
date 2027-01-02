// LLP 1172.011 E6: the browser's HTTP cache knows an answer by its address. An answer that a header
// from the app chose must not reach the next person who asks at the same address.
import {afterAll, beforeAll, expect, test} from 'bun:test';
import {mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {staticPublication} from '../serve/static-publication.mjs';
import {webPublisher} from './support/browser.mjs';

const png=readFileSync(join(import.meta.dir,'pictures/assets/thumb.png'));
const read=(name,header,{type='string',params='session: string',more=''}={})=>`source ${name}(${params}) -> ${type}:
  origin serving
  url "/api/${name}"
  header ${header}
${more}`;
const shared=`type Page = { rows: string[], next: string }
${read('title','"X-Session" "{session}"')}${read('bearer','"authorization" "Bearer {session}"')}${read('thumb','"X-Api-Key" "{session}"',{type:'Image'})}source feed(after: string, session: string) -> Page:
  origin serving
  url "/api/feed?after={after}"
  header "Token" "{session}"
${read('order','"X-Session" "{session}"',{more:'  header "Idempotency-Key" "{operation}"\n'})}component App:
  state session = "" persist
  resource name = title(session) when session != ""
  resource bearing = bearer(session) when session != ""
  resource picture = thumb(session) when session != ""
  resource rows = feed(after ?? "", session) pages after: string next page => (page.next == "" ? none : some(page.next)) limit 3 when session != ""
  mutation bought as shape string
    keep 5m for session
  action enter(who: string):
    session = who
  action leave:
    session = ""
  action further:
    more rows
  action buy:
    send bought = order(session)
  view:
    column:
      button "Ann" press=enter("ann")
      button "Bo" press=enter("bo")
      button "Leave" press=leave
      button "More" press=further
      button "Buy" press=buy
      text name testId="name"
      text bearing testId="bearing"
      image picture.src alt="Face" width=40 height=40
      text \`\${picture.width}\` testId="width"
      text rows.map(page => page.rows).flat().join(" ") testId="rows"
      text (bought ?? "-") testId="bought"
`;
// Each answer of these is the same for everybody, or differs only by language.
const open=`${read('shop','"X-Api-Key" "shop"',{params:''})}${read('words','"accept-language" "{tag}"',{params:'tag: string'})}component App:
  state tag = "en" persist
  resource shop = shop()
  resource words = words(tag)
  action french:
    tag = "fr"
  view:
    column:
      button "French" press=french
      text shop testId="shop"
      text words testId="words"
`;
// Without saved state, pages or sends, the script of a page has a transport of its own.
const plain=`${read('title','"X-Session" "{session}"')}component App:
  state session = ""
  resource name = title(session) when session != ""
  action enter(who: string):
    session = who
  view:
    column:
      button "Ann" press=enter("ann")
      button "Bo" press=enter("bo")
      text name testId="name"
`;
const written=`${read('title','"X-Session" "{session}"',{more:'  method POST\n'})}component App:
  state session = "ann"
  mutation name as shape string
  action ask:
    send name = title(session)
  view:
    button "Ask" press=ask
`;
const servers={},asked=[];
let root,browser;
beforeAll(async()=>{
  root=mkdtempSync(join(tmpdir(),'exact-private-reads-'));
  for(const [name,source] of Object.entries({shared,open,plain,written}))servers[name]=publish(name,source);
  browser=await suiteBrowser('chromium');
},120000);
afterAll(async()=>{
  await browser?.close();
  for(const server of Object.values(servers))server.stop(true);
  if(root)rmSync(root,{recursive:true,force:true});
});

// Every answer may be kept for an hour, and none says that it depends on a header.
function answer(request,name,after){
  const who=['X-Session','Token','X-Api-Key','Authorization'].map(header=>request.headers.get(header)).find(Boolean)?.replace('Bearer ','');
  const language=request.headers.get('Accept-Language')?.slice(0,2);
  asked.push([name+(after??''),name==='words'?language:who].join(' '));
  const body=name==='feed'?{rows:[who+(after||1)],next:after?'':'2'}:name==='words'?language:who;
  return new Response(name==='thumb'?png:JSON.stringify(body),
    {headers:{'Cache-Control':'max-age=3600','Content-Type':name==='thumb'?'image/png':'application/json'}});
}
function publish(name,source){
  const app=join(root,name),out=app+'-site';
  mkdirSync(app);
  writeFileSync(join(app,'app.json'),JSON.stringify({name:'Reads',app:{id:'dev.exact.reads',name:'Reads'}}));
  writeFileSync(join(app,'app.contract'),source);
  const built=Bun.spawnSync([webPublisher(process.env.EXACT_WEB_PUBLISHER),'--static-web','build',app,'--out',out,'--json']);
  expect(built.exitCode,built.stdout.toString().slice(0,1300)).toBe(0);
  writeFileSync(out+'.json',built.stdout);
  const serve=staticPublication(out);
  return Bun.serve({hostname:'127.0.0.1',port:0,fetch:async request=>{
    const {pathname,searchParams}=new URL(request.url);
    if(pathname.startsWith('/api/'))return answer(request,pathname.slice(5),searchParams.get('after'));
    return new Response((await serve(pathname)).found.body,
      {headers:{'Content-Type':/\.m?js$/.test(pathname)?'text/javascript':'text/html; charset=utf-8'}});
  }});
}
const press=(page,name)=>page.getByRole('button',{name,exact:true}).click();
const shows=(page,id,text)=>page.waitForFunction(([id,text])=>document.querySelector(`[data-testid="${id}"]`)?.textContent===text,[id,text]);

async function visit(context,name){
  const page=await context.newPage();
  page.setDefaultTimeout(5000);
  await page.goto(servers[name].url.href);
  return page;
}
async function inContext(run){
  asked.length=0;
  const context=await browser.newContext({locale:'en-US'});
  try{await run(context);}finally{await context.close();}
}

for(const leaves of [true,false])
  test(`the next person gets no answer kept for the last one ${leaves?'after':'without'} a sign-out`,()=>inContext(async context=>{
    const page=await visit(context,'shared');
    for(const [button,who] of [['Ann','ann'],['Bo','bo']]){
      await press(page,button);
      await shows(page,'width','16');
      for(const [id,text] of [['name',who],['bearing',who],['rows',who+'1']])await shows(page,id,text);
      await press(page,'More');
      await shows(page,'rows',`${who}1 ${who}2`);
      await press(page,'Buy');
      await shows(page,'bought',who);
      if(!leaves)continue;
      await press(page,'Leave');
      await shows(page,'name','');
    }
    expect(asked.toSorted()).toEqual(['bearer','feed','feed2','order','thumb','title'].flatMap(name=>[name+' ann',name+' bo']));
  }),30000);

test('a page that opens with a saved login asks for that person',()=>inContext(async context=>{
  for(const [button,who] of [['Ann','ann'],['Bo','bo']]){
    const page=await visit(context,'shared');
    await press(page,button);
    await shows(page,'name',who);
    await page.reload();
    await shows(page,'name',who);
    await page.close();
  }
}),30000);

test('a page that saves nothing asks for the next person too',()=>inContext(async context=>{
  for(const [button,who] of [['Ann','ann'],['Bo','bo']]){
    const page=await visit(context,'plain');
    await press(page,button);
    await shows(page,'name',who);
  }
  expect(asked).toEqual(['title ann','title bo']);
}),30000);

test('a fixed header and a language leave the answer to the cache of the browser',()=>inContext(async context=>{
  for(let i=0;i<2;i++){
    const page=await visit(context,'open');
    await shows(page,'shop','shop');
    await shows(page,'words','en');
  }
  expect(asked.toSorted()).toEqual(['shop shop','words en']);
}),30000);

test('only an app that reads with such a header has the rule in its script',()=>{
  const script=name=>readFileSync(join(root,name+'-site/index.html'),'utf8');
  const names=['shared','plain','open','written'];
  expect(names.map(name=>script(name).includes("'no-store'"))).toEqual([true,true,false,false]);
});
