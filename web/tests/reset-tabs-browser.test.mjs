// LLP 1172.007.000 D5: one tab signs a person out with `reset`, and the next one in. The other tab
// drops the rows of the first person when it hears of the `reset`, whatever it heard before.
import {afterAll, beforeAll, expect, test} from 'bun:test';
import {mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {staticPublication} from '../serve/static-publication.mjs';
import {webPublisher} from './support/browser.mjs';

const source=(guard,out)=>`routes nav:
  tab home "/"${guard}
  tab login "/login"
source list(token: string) -> string[]:
  origin serving
  url "/rows"
  header "Authorization" "Bearer {token}"
component App:
  state token = "" persist
  resource rows = list(token) when token != ""
  action enter(who: string):
    token = who
    nav = go(nav, "/")
  action leave:
    token = ""
    nav = reset(nav, "${out}")
  view:
    column:
      button "Ann" press=enter("ann")
      button "Bo" press=enter("bo")
      button "Leave" press=leave
      text token testId="token"
      text rows.join(", ") testId="rows"
`;
// The server knows the person by a cookie, so no saved state changes. Each kind of resource keeps its
// answer in its own way.
const session=`routes nav:
  tab home "/"
  tab login "/login"
source list(part: string) -> string[]:
  origin serving
  url "/session?part={part}"
component App:
  resource plain = list("plain")
  resource each = list(part) for part in ["a", "b"] key=part
  resource paged = list(cursor ?? "paged")
    pages cursor: string
    next p => none
    limit 2
  action leave:
    nav = reset(nav, "/")
  view:
    column:
      button "Leave" press=leave
      text plain.join(", ") testId="plain"
      text each.map(rows => rows.join(", ")).join("; ") testId="each"
      text paged.map(rows => rows.join(", ")).join("; ") testId="paged"
`;
const servers={},answers={'Bearer ann':['Oak']};
let root,browser,person;
beforeAll(async()=>{
  root=mkdtempSync(join(tmpdir(),'exact-reset-tabs-'));
  servers.plain=publish('plain',source('','/'));
  servers.guarded=publish('guarded',source('\n    when token != "" else redirect login','/login'));
  servers.session=publish('session',session);
  browser=await suiteBrowser('chromium',{needs:['bfcache'],ignoreDefaultArgs:['--disable-back-forward-cache']});
},120000);
afterAll(async()=>{
  await browser?.close();
  for(const server of Object.values(servers))server.stop(true);
  if(root)rmSync(root,{recursive:true,force:true});
});

function publish(name,source){
  const app=join(root,name),out=app+'-site';
  mkdirSync(app);
  writeFileSync(join(app,'app.json'),JSON.stringify({name:'Rows',app:{id:'dev.exact.rows',name:'Rows'}}));
  writeFileSync(join(app,'app.contract'),source);
  const built=Bun.spawnSync([webPublisher(process.env.EXACT_WEB_PUBLISHER),'--static-web','build',app,'--out',out,'--json']);
  expect(built.exitCode,built.stdout.toString().slice(0,1300)).toBe(0);
  writeFileSync(out+'.json',built.stdout);
  const serve=staticPublication(out);
  return Bun.serve({hostname:'127.0.0.1',port:0,fetch:async request=>{
    const {pathname}=new URL(request.url);
    if(pathname==='/elsewhere')return new Response('<p>Elsewhere',{headers:{'Content-Type':'text/html'}});
    if(pathname==='/session')return person?Response.json([person]):new Response('',{status:503});
    if(pathname==='/rows'){
      const rows=answers[request.headers.get('Authorization')];
      return rows?Response.json(rows):new Response('',{status:503});
    }
    return new Response((await serve(pathname)).found.body,
      {headers:{'Content-Type':/\.m?js$/.test(pathname)?'text/javascript':'text/html; charset=utf-8'}});
  }});
}
const press=(page,name)=>page.getByRole('button',{name,exact:true}).click();
const shows=(page,id,text)=>page.waitForFunction(([id,text])=>document.querySelector(`[data-testid="${id}"]`)?.textContent===text,[id,text]);

async function visit(page,server){
  page.setDefaultTimeout(5000);
  await page.addInitScript(()=>{
    // Whether the browser took the page from its back/forward cache.
    addEventListener('pageshow',event=>{if(event.persisted)sessionStorage.kept=1;});
    // Chromium hands such a page the events that it missed. Safari and Firefox do not.
    addEventListener('pagehide',()=>{window.left=true;});
    addEventListener('storage',event=>{if(window.left)event.stopImmediatePropagation();});
  });
  await page.goto(server.url.href);
}

// How the first tab misses the moment without a token, and comes back.
const away={
  async busy(page){
    // Its events wait in a queue until it has time, and the storage then holds the last value.
    const busy=page.evaluate(()=>{for(const end=Date.now()+2500;Date.now()<end;);return Date.now();});
    await Bun.sleep(100);
    return async()=>expect(Date.now(),'the other tab was done first').toBeLessThan(await busy);
  },
  async 'in the back/forward cache'(page){
    await page.goto(new URL('/elsewhere',page.url()).href);
    return async()=>{
      await page.goBack({waitUntil:'commit'});
      await page.waitForFunction(()=>sessionStorage.kept);
    };
  },
};
for(const name of ['plain','guarded'])for(const [how,leave] of Object.entries(away))
  test(`${name}: a tab that was ${how} during a reset does not show the first person's rows to the next`,async()=>{
    const context=await browser.newContext();
    try{
      const [first,second]=[await context.newPage(),await context.newPage()];
      for(const page of [first,second])await visit(page,servers[name]);
      await press(first,'Ann');
      await shows(first,'rows','Oak');
      await shows(second,'token','ann');
      const back=await leave(first);
      await press(second,'Leave');
      await shows(second,'rows','');
      await press(second,'Bo');
      await shows(second,'token','bo');
      await back();
      await shows(first,'token','bo');
      await shows(first,'rows','');
    }finally{await context.close();}
  },30000);

for(const [how,leave] of Object.entries(away))
  test(`guarded: a tab that was ${how} leaves the next person's screen alone`,async()=>{
    const context=await browser.newContext();
    answers['Bearer bo']=['Fir'];
    try{
      const [first,second]=[await context.newPage(),await context.newPage()];
      for(const page of [first,second])await visit(page,servers.guarded);
      await press(first,'Ann');
      await shows(first,'rows','Oak');
      await shows(second,'rows','Oak');
      const back=await leave(first);
      await press(second,'Leave');
      await shows(second,'rows','');
      await press(second,'Bo');
      await shows(second,'rows','Fir');
      // What the first tab says while it catches up arrives before this.
      await second.evaluate(()=>{window.told=new Promise(done=>addEventListener('storage',event=>event.key==='done'&&done()));});
      await back();
      await shows(first,'token','bo');
      await first.evaluate(()=>localStorage.setItem('done','1'));
      await second.evaluate(()=>window.told);
      expect(new URL(second.url()).pathname).toBe('/');
      await second.reload();
      await shows(second,'rows','Fir');
    }finally{
      delete answers['Bearer bo'];
      await context.close();
    }
  },30000);

test('a page from the back/forward cache stays if no tab called reset',async()=>{
  const context=await browser.newContext();
  try{
    const page=await context.newPage();
    await visit(page,servers.plain);
    await press(page,'Ann');
    await shows(page,'rows','Oak');
    await page.evaluate(()=>window.same=true);
    await (await away['in the back/forward cache'](page))();
    expect(await page.evaluate(()=>window.same)).toBe(true);
    await shows(page,'rows','Oak');
  }finally{await context.close();}
});

for(const [how,leave] of Object.entries({...away,awake:async()=>async()=>{}}))
  test(`a session in a cookie: a tab that was ${how} drops the rows of every kind of resource`,async()=>{
    const context=await browser.newContext();
    person='Oak';
    try{
      const [first,second]=[await context.newPage(),await context.newPage()];
      for(const page of [first,second])await visit(page,servers.session);
      for(const [id,text] of [['plain','Oak'],['each','Oak; Oak'],['paged','Oak']])await shows(first,id,text);
      const back=await leave(first);
      person=null;
      await press(second,'Leave');
      await back();
      for(const [id,text] of [['plain',''],['each','; '],['paged','']])await shows(first,id,text);
      person='Fir';
      await first.evaluate(()=>{window.left=false;});
      await press(second,'Leave');
      for(const [id,text] of [['plain','Fir'],['each','Fir; Fir'],['paged','Fir']])await shows(first,id,text);
    }finally{await context.close();}
  },30000);

test('the same person signs in again: the token is the same, and the rows are asked for again',async()=>{
  const context=await browser.newContext();
  try{
    const [first,second]=[await context.newPage(),await context.newPage()];
    for(const page of [first,second])await visit(page,servers.plain);
    await press(first,'Ann');
    await shows(first,'rows','Oak');
    await shows(second,'rows','Oak');
    const back=await away.busy(first);
    answers['Bearer ann']=['Elm'];
    await press(second,'Leave');
    await press(second,'Ann');
    await back();
    await shows(first,'rows','Elm');
  }finally{
    answers['Bearer ann']=['Oak'];
    await context.close();
  }
},30000);

// A browser promises no order between the two events, and a page can paint between them.
for(const last of ['token','reset'])
  test(`the event of the ${last} comes last: the rows are gone after both`,async()=>{
    const context=await browser.newContext();
    try{
      const page=await context.newPage();
      await visit(page,servers.plain);
      await press(page,'Ann');
      await shows(page,'rows','Oak');
      await page.evaluate(last=>{
        const changes=[];
        for(const [name,value] of [['token','"bo"'],['reset',JSON.stringify({g:String(Date.now()+1)})]]){
          const key=Object.keys(localStorage).find(key=>name==='token'?key.endsWith(':token'):key.startsWith('exact:af:'))??document.documentElement.outerHTML.match(/exact:af:[\w-]+/)[0];
          const oldValue=localStorage.getItem(key);
          localStorage.setItem(key,value);
          changes[name===last?1:0]=new StorageEvent('storage',{key,oldValue,newValue:value,storageArea:localStorage});
        }
        for(const event of changes)dispatchEvent(event);
      },last);
      await shows(page,'token','bo');
      expect(await page.getByTestId('rows').textContent()).toBe('');
    }finally{await context.close();}
  },30000);
