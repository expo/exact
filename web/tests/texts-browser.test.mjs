// A page reads its texts in the viewer's locale: the base table inline, any
// other from its own asset, with the subtag lookup the runner uses. A key a
// table lacks reads the base table's text, as in the runner.
import {test,expect} from 'bun:test';
import {mkdtempSync,readFileSync,rmSync,existsSync} from 'node:fs';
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
