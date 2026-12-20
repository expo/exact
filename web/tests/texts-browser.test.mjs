// A page reads its texts in the viewer's locale: the base table inline, any
// other from its own asset, with the subtag lookup the runner uses. A key a
// table lacks reads the base table's text, as in the runner.
import {test,expect} from 'bun:test';
import {cpSync,mkdtempSync,readFileSync,rmSync,existsSync,writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {resolve} from 'node:path';
import {cdpBrowser} from '../../tools/browser/launch.mjs';
import {fixtureReady} from './support/browser.mjs';
const root=resolve(import.meta.dir,'../..');

test('a page shows the texts of the table its locale resolves to, before and after a press',async()=>{
  const dir=mkdtempSync(resolve(tmpdir(),'exact-texts-'));let browser,server;
  try{
    const build=Bun.spawn(['cargo','run','-q','-p','exact-cli','--bin','exact','--','--static-web','build','apps/web-fixture/texts','--out',resolve(dir,'site'),'--json'],{cwd:root,stdout:'pipe',stderr:'inherit'});
    const out=await new Response(build.stdout).text();expect(await build.exited,out).toBe(0);
    const site=resolve(dir,'site');
    expect(existsSync(resolve(site,'exact-texts/en.json'))).toBe(false);
    let html=readFileSync(resolve(site,'index.html'),'utf8');const requests=[];
    server=Bun.serve({hostname:'127.0.0.1',port:0,fetch(req){const path=new URL(req.url).pathname;if(path==='/')return new Response(html,{headers:{'content-type':'text/html'}});requests.push(path);const file=resolve(site,'.'+path);return existsSync(file)?new Response(readFileSync(file),{headers:{'content-type':'application/json'}}):new Response('',{status:404});}});
    browser=await cdpBrowser();
    const read="[...document.querySelectorAll('[data-testid]')].map(n=>n.textContent)";
    for(const [locale,before,after,asset] of [['en-US',['1 items','Add'],['2 items','Add'],null],['de-DE',['1 Dinge','Mehr'],['2 Dinge','Mehr'],'/exact-texts/de.json'],['de-AT',['1 Sachen','Add'],['2 Sachen','Add'],'/exact-texts/de-AT.json']]){
      requests.length=0;
      const {sessionId}=await browser.page('about:blank');const send=(m,p={})=>browser.cdp.send(m,p,sessionId);
      const evaluate=async expression=>{const r=await send('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true});if(r.exceptionDetails)throw Error(JSON.stringify(r.exceptionDetails));return r.result.value;};
      await send('Emulation.setLocaleOverride',{locale});
      await send('Network.setUserAgentOverride',{userAgent:'Exact test',acceptLanguage:locale});
      await send('Page.enable');await send('Page.navigate',{url:server.url.href});
      await fixtureReady({evaluate},locale,`navigator.language===${JSON.stringify(locale)}&&${read}[0]===${JSON.stringify(before[0])}`);
      expect(await evaluate(read),locale).toEqual(before);
      await evaluate("document.querySelector('[data-testid=run]').click()");
      expect(await evaluate(read),locale).toEqual(after);
      expect(requests,locale).toEqual(asset?[asset]:[]);
    }
  }finally{server?.stop(true);await browser?.close();rmSync(dir,{recursive:true,force:true});}
},120000);

test('setLocale switches the page to a chosen table and keeps the choice across loads',async()=>{
  const dir=mkdtempSync(resolve(tmpdir(),'exact-set-locale-'));let browser,server;
  try{
    const app=resolve(dir,'app');cpSync(resolve(root,'apps/web-fixture/texts'),app,{recursive:true});
    writeFileSync(resolve(app,'app.contract'),`component App:
  state count = 1
  action german:
    setLocale("de")
  action system:
    setLocale("")
  view:
    column:
      text t("count", n=count.toString()) testId="label"
      button press=german testId="german":
        text t("add")
      button press=system testId="system":
        text "System"
`);
    const build=Bun.spawn(['cargo','run','-q','-p','exact-cli','--bin','exact','--','--static-web','build',app,'--out',resolve(dir,'site'),'--json'],{cwd:root,stdout:'pipe',stderr:'inherit'});
    const out=await new Response(build.stdout).text();expect(await build.exited,out).toBe(0);
    const site=resolve(dir,'site');const html=readFileSync(resolve(site,'index.html'),'utf8');const requests=[];
    server=Bun.serve({hostname:'127.0.0.1',port:0,fetch(req){const path=new URL(req.url).pathname;if(path==='/')return new Response(html,{headers:{'content-type':'text/html'}});requests.push(path);const file=resolve(site,'.'+path);return existsSync(file)?new Response(readFileSync(file),{headers:{'content-type':'application/json'}}):new Response('',{status:404});}});
    browser=await cdpBrowser();
    const {sessionId}=await browser.page('about:blank');const send=(m,p={})=>browser.cdp.send(m,p,sessionId);
    const evaluate=async expression=>{const r=await send('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true});if(r.exceptionDetails)throw Error(JSON.stringify(r.exceptionDetails));return r.result.value;};
    const read="[...document.querySelectorAll('[data-testid]')].map(n=>n.textContent).slice(0,2)";
    const shows=async (label,texts)=>{await fixtureReady({evaluate},label,`JSON.stringify(${read})===${JSON.stringify(JSON.stringify(texts))}`);expect(await evaluate(read),label).toEqual(texts);};
    await send('Emulation.setLocaleOverride',{locale:'en-US'});
    await send('Page.enable');await send('Page.navigate',{url:server.url.href});
    await shows('first load',['1 items','Add']);
    await evaluate("document.querySelector('[data-testid=german]').click()");
    await shows('after setLocale("de")',['1 Dinge','Mehr']);
    expect(requests).toEqual(['/exact-texts/de.json']);
    await send('Page.navigate',{url:server.url.href});
    await shows('reloaded',['1 Dinge','Mehr']);
    await evaluate("document.querySelector('[data-testid=system]').click()");
    await shows('after setLocale("")',['1 items','Add']);
    await send('Page.navigate',{url:server.url.href});
    await shows('reloaded on the system locale',['1 items','Add']);
  }finally{server?.stop(true);await browser?.close();rmSync(dir,{recursive:true,force:true});}
},120000);
