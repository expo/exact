import {afterAll,beforeAll,expect,test} from 'bun:test';
import {execFileSync} from 'node:child_process';
import {mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {tmpdir} from 'node:os';
import {chromium,firefox,webkit} from 'playwright-core';

const root = resolve(import.meta.dir, '../..');
const exact = process.env.EXACT_BIN || join(root, 'target/debug/exact');
const fixture=join(root,'apps/notes/fixtures/local');
const source = readFileSync(join(fixture, 'app.contract'), 'utf8');
const manifest=JSON.parse(readFileSync(join(fixture,'app.json')));
const tmp=mkdtempSync(join(tmpdir(),'exact-notes-'));
function publish(text,name,settings=manifest) {
  writeFileSync(join(tmp,'app.contract'),text);
  writeFileSync(join(tmp,'app.json'),JSON.stringify(settings));
  const checked=JSON.parse(execFileSync(exact,['check','web','app.contract','--json'],{cwd:tmp}).toString());
  expect(checked.result.ok).toBe(true);
  execFileSync(exact,['--static-web','build','.', '--out',join(tmp,name)],{cwd:tmp});
  return join(tmp,name);
}
let first,second;
beforeAll(()=>{
  first=publish(source,'first');
  const next=source.replace('title: string,','title: string, color: string = "blue", label: string?,')
    .replaceAll('Note(', 'Note(label=none, ')
    .replace('text n.title','text n.title testId=`color-${n.color}`');
  second=publish(next,'second');
},180000);
afterAll(()=>rmSync(tmp,{recursive:true,force:true}));

function serve(site=first){
  const server=Bun.serve({hostname:'127.0.0.1',port:0,fetch(req){
    const file=new URL(req.url).pathname.slice(1)||'index.html';
    return new Response(Bun.file(join(site,file)),{headers:{'Cache-Control':'no-store'}});
  }});
  return {server,upgrade(){site=second;}};
}
async function add(page,title){
  await page.getByTestId('draft').fill(title);
  await page.getByTestId('add').click();
  await page.getByTestId('open-'+title).waitFor();
}
async function rows(page){
  return page.locator('[data-testid^="row-"]').evaluateAll(nodes=>nodes.map(n=>[n.dataset.testid,n.innerText.trim()]));
}
for(const engine of [chromium,firefox,webkit])test(engine.name()+' signed-out Notes',async()=>{
  const {server,upgrade}=serve();
  const browser=await engine.launch();
  try{
    const context=await browser.newContext();
    const page=await context.newPage();
    page.setDefaultTimeout(20000);
    page.on('pageerror',e=>console.error(e));
    await page.goto(server.url.href);
    await add(page,'first');
    await add(page,'second');
    const before=await rows(page);
    expect(before.map(r=>r[1])).toEqual(['second','first']);
    for(const [key] of before)expect(key).toMatch(/^row-[a-f0-9]{32}$/);
    await page.getByTestId('open-first').click();
    await page.getByTestId('title').fill('edited');
    await page.getByTestId('save').click();
    await page.getByTestId('open-edited').waitFor();
    await page.getByTestId('done').click();
    const expected=[[before[1][0],'edited'],before[0]];
    expect(await rows(page)).toEqual(expected);
    await page.reload();
    await page.getByTestId('open-edited').waitFor();
    expect(await rows(page)).toEqual(expected);
    upgrade();
    const a=await context.newPage(),b=await context.newPage();
    await Promise.all([a,b].map(async tab=>{
      await tab.goto(server.url.href);
      await tab.getByTestId('open-edited').waitFor();
      expect(await rows(tab)).toEqual(expected);
      expect(await tab.getByTestId('color-blue').count()).toBe(2);
    }));
    // The old publisher still has an open connection. It cannot erase the new fields.
    await page.getByTestId('draft').fill('stale');
    await page.getByTestId('add').click();
    await page.getByTestId('add-failed').waitFor();
    expect(await page.getByTestId('draft').inputValue()).toBe('stale');
    await page.close();
    await context.setOffline(true);
    await Promise.all([add(a,'left'),add(b,'right')]);
    await a.getByTestId('open-right').waitFor();
    await b.getByTestId('open-left').waitFor();
    for(const tab of [b,a]){
      await tab.bringToFront();
      await tab.waitForFunction(()=>document.querySelectorAll('[data-testid^="row-"]').length===4);
    }
    expect(await rows(a)).toEqual(await rows(b));
    expect((await rows(a)).length).toBe(4);
    await a.evaluate(()=>{
      IDBObjectStore.prototype.add=()=>{throw new DOMException('full','QuotaExceededError');};
    });
    await a.getByTestId('draft').fill('keep');
    await a.getByTestId('add').click();
    await a.getByTestId('add-failed').waitFor();
    expect(await a.getByTestId('unavailable').isVisible()).toBe(true);
    expect(await a.getByTestId('draft').inputValue()).toBe('keep');
    expect(await a.getByTestId('add-failed').innerText()).toContain('full');
    expect(await rows(a)).toEqual(await rows(b));
  }finally{await browser.close();server.stop(true);}
},180000);

test('reopen after the browser closes during an edit',async()=>{
  const {server}=serve();
  const launch=()=>chromium.launchPersistentContext(join(tmp,'profile'));
  let context=await launch();
  try{
    const page=await context.newPage();
    await page.goto(server.url.href);
    await add(page,'saved');
    const saved=await rows(page);
    // Keep the transaction alive after the insert, before its commit.
    await page.evaluate(()=>{
      const insert=IDBObjectStore.prototype.add;
      IDBObjectStore.prototype.add=function(...args){
        const request=insert.apply(this,args);
        request.addEventListener('success',()=>{
          const hold=()=>{this.get(request.result).onsuccess=hold;};
          hold();
          window.inserted=true;
        });
        return request;
      };
    });
    await page.getByTestId('draft').fill('interrupted');
    await page.getByTestId('add').click();
    await page.waitForFunction(()=>window.inserted);
    await context.close();
    context=await launch();
    const opened=await context.newPage();
    await opened.goto(server.url.href);
    await opened.getByTestId('open-saved').waitFor();
    expect(await rows(opened)).toEqual(saved);
  }finally{await context.close();server.stop(true);}
},120000);

test('two lists share an atomic edit, a made key and an offline publication',async()=>{
  const two=source.replace('type Clock','collection copies: Note key id origin:\n  order (title desc)\n\ntype Clock')
    .replace('  action open',`    write copies.put(Note(id=added.id,title=draft,updatedAt=0))
  action rename(k: string):
    write copies.set(k, title=draft)
  action erase(k: string):
    write copies.remove(k)
  action open`)+`      list virtualized=true height=192 estimated-item-height=48 testId="copies":
        for n in copies:
          row height=48 testId=\`copy-\${n.id}\`:
            button "Rename" press=rename(n.id) testId=\`rename-\${n.title}\`
            button "Erase" press=erase(n.id) testId=\`erase-\${n.title}\`
`;
  const site=publish(two,'offline',{...manifest,host:{web:{offline:true}}});
  const {server}=serve(site);
  const browser=await chromium.launch();
  try{
    const page=await browser.newPage();
    await page.goto(server.url.href);
    await page.evaluate(()=>navigator.serviceWorker.ready.then(()=>true));
    await add(page,'A');
    const id=(await rows(page))[0][0].slice(4);
    await page.getByTestId('copy-'+id).waitFor();
    await page.context().setOffline(true);
    await page.reload();
    await page.getByTestId('copy-'+id).waitFor();
    await page.getByTestId('draft').fill('Z');
    await page.getByTestId('rename-A').click();
    await page.getByTestId('erase-Z').click();
    await page.getByTestId('copy-'+id).waitFor({state:'detached'});
    expect(await rows(page)).toEqual([['row-'+id,'A']]);
  }finally{await browser.close();server.stop(true);}
},120000);

test('blocked, full, damaged and newer stores leave the draft available',async()=>{
  const {server}=serve();
  const browser=await chromium.launch();
  try{
    for(const reason of ['blocked','full','damaged','newer']){
      const page=await browser.newPage();
      if(reason==='full'){
        const cdp=await page.context().newCDPSession(page);
        await cdp.send('Storage.overrideQuotaForOrigin',{origin:server.url.origin,quotaSize:1});
      }else if(reason==='blocked'){
        await page.addInitScript(()=>{
          IDBFactory.prototype.open=()=>{throw new DOMException('blocked','SecurityError');};
        });
      }else{
        await page.goto(server.url.href);
        await add(page,'original');
        await page.goto('about:blank');
        await page.route('**/empty',route=>route.fulfill({contentType:'text/html',body:'<!doctype html>'}));
        await page.goto(server.url.href+'empty');
        await page.evaluate(async reason=>{
          const [{name}]=await indexedDB.databases();
          await new Promise((resolve,reject)=>{
            const open=indexedDB.open(name,reason==='newer'?2:1);
            open.onerror=()=>reject(open.error);
            open.onsuccess=()=>{
              const db=open.result;
              if(reason==='damaged'){
                const tx=db.transaction('catalog','readwrite');
                tx.objectStore('catalog').clear();
                tx.oncomplete=()=>resolve();
              }else resolve();
              db.close();
            };
          });
        },reason);
      }
      await page.goto(server.url.href);
      await page.getByTestId('unavailable').waitFor();
      await page.getByTestId('draft').fill('keep');
      await page.getByTestId('add').click();
      await page.getByTestId('add-failed').waitFor();
      expect(await page.getByTestId('draft').inputValue()).toBe('keep');
      expect(await rows(page)).toEqual([]);
      await page.close();
    }
  }finally{await browser.close();server.stop(true);}
},180000);

test('two publications under separate directories keep separate rows',async()=>{
  const server=Bun.serve({hostname:'127.0.0.1',port:0,fetch:()=>new Response(Bun.file(join(first,'index.html')))});
  const browser=await chromium.launch();
  try{
    const page=await browser.newPage();
    await page.goto(server.url.href+'one/');
    await add(page,'one');
    await page.goto(server.url.href+'two/');
    await add(page,'two');
    expect((await rows(page)).map(r=>r[1])).toEqual(['two']);
    await page.goto(server.url.href+'one/');
    await page.getByTestId('open-one').waitFor();
    expect((await rows(page)).map(r=>r[1])).toEqual(['one']);
  }finally{await browser.close();server.stop(true);}
},120000);

test('a mixed app identifies the account collection at its declaration',()=>{
  const mixed=source.replace('type Clock',`collection shared: Note key id origin:
  order (updatedAt desc)
  partition account keep-sealed

type Clock`);
  writeFileSync(join(tmp,'app.contract'),mixed);
  const check=Bun.spawnSync([exact,'check','web','app.contract','--json'],{cwd:tmp});
  expect(check.exitCode).toBe(1);
  const finding=JSON.parse(check.stdout.toString()).findings[0];
  expect(finding.message).toContain('shared');
  expect(finding.message).toContain('without a partition');
  expect(finding.range.line).toBe(mixed.split('\n').findIndex(s=>s.startsWith('collection shared'))+1);
},30000);
