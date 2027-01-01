import {expect, test} from 'bun:test';
import {mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {staticPublication} from '../serve/static-publication.mjs';
import {until,webPublisher} from './support/browser.mjs';

const cli=webPublisher(process.env.EXACT_WEB_PUBLISHER);

// Serves a routed app whose Markdown reader answers as `answer(n)` says for its n-th request.
async function readerSite(client_shell,answer,run,attributes=''){
  const root=mkdtempSync(join(tmpdir(),'exact-reader-retry-')),app=join(root,'app'),out=join(root,'site');
  let browser,server;
  const errors=[],asked=[];
  try{
    mkdirSync(app);
    writeFileSync(join(app,'app.json'),JSON.stringify({
      app:{id:'dev.exact.retry',name:'Retry'},name:'Retry',web_live_markdown:true,web_routes:{client_shell}
    }));
    writeFileSync(join(app,'app.contract'),`routes nav:
  home "/"
    about "/about"
component App:
  state draft = "**first**"
  state more = false
  state count = 0
  action edit(text: string):
    draft = text
  action toggle:
    more = !more
  action bump:
    count = count + 1
  action about:
    nav = push(nav, "/about")
  action leave:
    nav = back(nav)
  view:
    main navigationKey=\`\${top(nav).id}\`:
      for visit in stack(nav) key=visit.id:
        column navigationKey=\`\${visit.id}\`${attributes}:
          if visit.name == "home":
            input value=draft input=edit aria-label="Draft"
            text draft markup="markdown" testId="preview"
            button "More" press=toggle
            button "About" press=about
            if more:
              text draft markup="markdown" testId="more"
          if visit.name == "about":
            button "Count" press=bump
            text count testId="count"
            button "Leave" press=leave
`);
    const built=Bun.spawnSync([cli,'--static-web','build',app,'--out',out,'--json']);
    expect(built.exitCode,built.stdout.toString().slice(0,1300)).toBe(0);
    writeFileSync(out+'.json',built.stdout);
    const serve=staticPublication(out);
    server=Bun.serve({hostname:'127.0.0.1',port:0,fetch:async req=>{
      const {pathname}=new URL(req.url),{found}=await serve(pathname);
      if(!found)return new Response('',{status:404});
      const headers={'Content-Type':found.policy?'text/html; charset=utf-8':pathname.endsWith('.wasm')?'application/wasm':'text/javascript','Cache-Control':'no-store'};
      if(found.policy)headers['Content-Security-Policy']=found.policy;
      if(pathname.endsWith('.wasm')&&!answer(asked.push(pathname)))return new Response('busy',{status:503,headers});
      return new Response(found.body,{headers});
    }});
    browser=await suiteBrowser();
    const page=await browser.newPage();
    page.on('pageerror',error=>errors.push(error.message));
    page.setDefaultTimeout(4000);
    // The reader asks again after a pause. Only the test moves this clock.
    await page.clock.install({time:0});
    await page.clock.pauseAt(1000);
    const refused=n=>until(()=>page.evaluate(n=>globalThis.refusals>=n,n),'refusal '+n);
    await page.addInitScript(()=>{
      globalThis.refusals=0;
      const ask=fetch;
      globalThis.fetch=(...args)=>{
        const reply=ask(...args);
        // A task later, the page has handled the refusal.
        reply.catch(()=>{const {port1,port2}=new MessageChannel();port1.onmessage=()=>refusals++;port2.postMessage(0);});
        return reply;
      };
    });
    await run({page,asked,refused,url:path=>new URL(path,server.url).href,
      reads:(id,text)=>until(async()=>await page.getByTestId(id).textContent()===text,id+'='+text)});
    expect(errors).toEqual([]);
  }finally{
    await browser?.close();
    server?.stop(true);
    rmSync(root,{recursive:true,force:true});
  }
}

for(const shell of [false,true])test('the Markdown reader is asked for again after a failure, client shell='+shell,async()=>{
  let available=2;
  await readerSite(shell,n=>n>=available,async({page,asked,refused,url,reads})=>{
    const press=name=>page.getByRole('button',{name,exact:true}).click();
    // Another text that mounts asks at once. An edit of the first one does not.
    await page.goto(url('/'));
    await page.getByLabel('Draft').fill('*draft*');
    await refused(1);
    await reads('preview','*draft*');
    await page.clock.runFor(1500);
    await page.getByLabel('Draft').fill('**draft**');
    await reads('preview','**draft**');
    expect(asked.length).toBe(1);
    await press('More');
    await page.clock.runFor(1);
    await reads('preview','draft');
    await reads('more','draft');
    await press('More');
    await press('More');
    await reads('more','draft');
    await page.evaluate(()=>dispatchEvent(new Event('online')));
    await page.clock.runFor(60000);
    expect(asked.length).toBe(2);

    // A connection that is back asks at once.
    asked.length=0;
    await page.goto(url('/'));
    await page.getByLabel('Draft').fill('*draft*');
    await refused(1);
    await reads('preview','*draft*');
    expect(asked.length).toBe(1);
    await page.evaluate(()=>dispatchEvent(new Event('online')));
    await reads('preview','draft');
    expect(asked.length).toBe(2);

    // Each pause is twice as long as the one before.
    asked.length=0;
    available=4;
    await page.goto(url('/'));
    await page.getByLabel('Draft').fill('*draft*');
    for(const [n,pause] of [[1,2000],[2,4000],[3,8000]]){
      await refused(n);
      await page.clock.runFor(pause-1);
      expect(asked.length).toBe(n);
      await page.clock.runFor(1);
      await until(()=>asked.length===n+1,'request '+(n+1));
    }
    await reads('preview','draft');
    await page.clock.runFor(60000);
    expect(asked.length).toBe(4);
  });
},30000);

for(const shell of [false,true])test('a covered page does not load the Markdown reader, client shell='+shell,async()=>{
  let available=1;
  await readerSite(shell,n=>n>=available,async({page,asked,refused,url,reads})=>{
    const press=name=>page.getByRole('button',{name,exact:true}).click();
    const online=()=>page.evaluate(()=>dispatchEvent(new Event('online')));
    await page.goto(url('/about'));
    await press('Count');
    await reads('count','1');
    await online();
    await page.clock.runFor(60000);
    expect(asked).toEqual([]);
    await press('Leave');
    await reads('preview','first');
    expect(asked.length).toBe(1);

    // A page that asked in vain waits while another covers it.
    asked.length=0;
    available=2;
    await page.goto(url('/'));
    await page.getByLabel('Draft').fill('*draft*');
    await refused(1);
    await press('About');
    await press('Count');
    await online();
    await page.clock.runFor(60000);
    expect(asked.length).toBe(1);
    await press('Leave');
    await reads('preview','draft');
    expect(asked.length).toBe(2);
  });
},30000);

test('a page below an open sheet loads the Markdown reader',async()=>{
  const presentation=' navigationPresentation=(visit.name == "about" ? "modal" : "")';
  for(const shell of [false,true])await readerSite(shell,()=>true,async({page,asked,url,reads})=>{
    await page.goto(url('/about'));
    await page.getByRole('button',{name:'Count'}).click();
    await reads('preview','first');
    expect(asked.length).toBe(1);
  },presentation);
},30000);
