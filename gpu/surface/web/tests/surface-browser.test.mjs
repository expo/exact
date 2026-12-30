// An app's own surfaces in Chromium (LLP 1009 D17): apps/surface-meter, and a probe that tells what
// it hears. The builds need wasm-bindgen's tool, since the probe wakes from a timer.
import {afterAll, beforeAll, expect, setDefaultTimeout, test} from 'bun:test';
import {cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {staticPublication} from '../../../../web/serve/static-publication.mjs';
import {cdpBrowser} from '../../../../tools/browser/launch.mjs';
import {fixtureReady, webPublisher} from '../../../../web/tests/support/browser.mjs';

const ROOT=fileURLToPath(new URL('../../../..',import.meta.url));
// The headless shell presents a WebGPU canvas only when Skia draws with Vulkan too.
const SOFTWARE=['--enable-unsafe-webgpu','--use-webgpu-adapter=swiftshader','--use-angle=swiftshader','--enable-features=Vulkan','--use-vulkan=swiftshader','--disable-vulkan-surface'];
const NO_GPU=`Object.defineProperty(Navigator.prototype,'gpu',{value:undefined});`;
// The worker tells the page of each animation frame and each device that it asks for, and loses its
// device when the page says so. Its first frame has a time before its own start, as a browser can give.
const COUNTED=`const channel=new BroadcastChannel('asked'),ask=self.requestAnimationFrame.bind(self);
let first=-5;
self.requestAnimationFrame=f=>{
  channel.postMessage('frames');
  return ask(now=>{
    f(first??now);
    first=undefined;
  });
};
const make=GPUAdapter.prototype.requestDevice;
GPUAdapter.prototype.requestDevice=async function(...args){
  const device=await make.apply(this,args);
  new BroadcastChannel('lose').onmessage=()=>device.destroy();
  channel.postMessage('devices');
  return device;
};`;
/** A display that updates when the page says so, and counts the pictures. */
const DISPLAY=`let asked,clock=1000,pictures=0;
const heard=new BroadcastChannel('asked');
self.requestAnimationFrame=f=>{asked=f;heard.postMessage('frames');return 1;};
self.cancelAnimationFrame=()=>{asked=undefined;};
const take=GPUCanvasContext.prototype.getCurrentTexture;
GPUCanvasContext.prototype.getCurrentTexture=function(){pictures++;return take.call(this);};
const channel=new BroadcastChannel('display');
channel.onmessage=async({data:[hz,updates]})=>{
  const before=pictures;
  for(let i=0;i<updates;i++){
    while(!asked)await new Promise(done=>setTimeout(done));
    const f=asked;
    asked=undefined;
    f(clock+=1000/hz);
  }
  channel.postMessage([pictures-before,!asked]);
};`;
/** Keeps every size from the page until `resize()`. */
const UNSIZED=`const late=[];let sizes=false;
window.ResizeObserver=class extends ResizeObserver{
  constructor(heard){super((...given)=>sizes?heard(...given):late.push(()=>heard(...given)));}
};
window.resize=()=>{sizes=true;late.forEach(heard=>heard());};`;
const COUNT=`window.frames=window.devices=0;new BroadcastChannel('asked').onmessage=({data})=>window[data]++;`;

// Two canvases and the boxes that name the same tokens. One pair keeps the dark scheme.
const PAINT={
  'app.json':'{"app":{"id":"dev.exact.paint","name":"Paint"},"surfaces":{"paint":"probe_view::Paint"}}',
  'app.forma':`forma paint

theme
  surface.board = light-dark(#fafafa, oklch(0.3 0.04 250))
  board.dot = light-dark(#336699, #ffcc0080)
`,
  'app.contract':`component PaintApp:
  state page = ""
  state night = ""
  state on = false
  action day(text: string):
    page = \`\${page}\${text};\`
  action dark(text: string):
    night = \`\${night}\${text};\`
  action darken:
    setScheme("dark")
  action flip:
    on = !on
  view:
    column width=200:
      canvas surface=paint(ground=color("surface.board"), on=on, dot=color("board.dot")) message=day height=40
      column background-color="surface.board" height=40 testId="page-box"
      column color-scheme="dark":
        canvas surface=paint(ground=color("surface.board"), on=false, dot=color("LinkText")) message=dark height=40
        column background-color="surface.board" height=40 testId="night-box"
      button "Dark" press=darken testId="dark"
      button "Flip" press=flip testId="flip"
      text page testId="page"
      text night testId="night"
`};

// The same for tokens that a mode or a dial changes. One pair pins a mode, and one canvas has no box.
const MODES={
  // Its own id, since the browser keeps the scheme of each app.
  'app.json':PAINT['app.json'].replace('dev.exact.paint','dev.exact.modes'),
  'app.forma':`forma modes

axes
  palette = calm | vivid

dials
  hue: number = 295 in 0..360 step=1 runtime

theme
  chart.ground = light-dark(#fafafa, oklch(0.3 0.04 250))
    when palette=vivid: light-dark(#ffffff, #000000)
  chart.line = light-dark(oklch(0.54 0.11 hue), oklch(0.8 0.1 hue))
`,
  'app.contract':`component ModesApp:
  state page = ""
  action hear(text: string):
    page = \`\${page}\${text};\`
  action quiet(text: string):
    page = page
  action darken:
    setScheme("dark")
  action more:
    setMode("palette", "vivid")
  action turn:
    setDial("hue", 40)
  view:
    column width=200:
      canvas surface=paint(ground=color("chart.ground"), on=false, dot=color("chart.line")) message=hear height=40
      column background-color="chart.ground" height=40 testId="ground-box"
      canvas surface=paint(ground=color("chart.ground"), on=true, dot=color("chart.line")) message=quiet height=40
      column background-color="chart.line" height=40 testId="line-box"
      column -exact-mode="palette=vivid":
        canvas surface=paint(ground=color("chart.ground"), on=false, dot=color("chart.line")) message=quiet height=40
        column background-color="chart.ground" height=40 testId="pinned-box"
      button "Dark" press=darken testId="dark"
      button "More" press=more testId="more"
      button "Turn" press=turn testId="turn"
      text page testId="page"
`};

const tmp=mkdtempSync(join(tmpdir(),'exact-surface-')),sites={},policies={};
let browser;
setDefaultTimeout(30000);

async function freePort() {
  const server=Bun.serve({hostname:'127.0.0.1',port:0,fetch:()=>new Response()}),{port}=server;
  await server.stop(true);
  return port;
}

async function publish(name,app) {
  const out=join(tmp,name,'site');
  const build=Bun.spawn([webPublisher(process.env.EXACT_WEB_PUBLISHER),'--static-web','build',app,'--out',out,'--json'],{stdout:'pipe',stderr:'pipe'});
  const [text,errors]=await Promise.all([new Response(build.stdout).text(),new Response(build.stderr).text()]);
  const built=JSON.parse(text);
  expect(built.verdict,JSON.stringify(built.findings)+errors).toBe('pass');
  sites[name]=out;
  writeFileSync(out+'.json',text);
  staticPublication(out);
  policies[name]=built.result.head_policies?.['index.html'];
}

beforeAll(async()=>{
  const probe=join(tmp,'probe-app');
  cpSync(new URL('./probe',import.meta.url),probe,{recursive:true});
  const manifest=join(probe,'Cargo.toml');
  writeFileSync(manifest,readFileSync(manifest,'utf8').replace('ENGINE/',ROOT));
  const [paint,modes]=[['paint-app',PAINT],['modes-app',MODES]].map(([name,files])=>{
    const app=join(tmp,name);
    cpSync(probe,app,{recursive:true});
    for(const [file,text] of Object.entries(files))writeFileSync(join(app,file),text);
    return app;
  });
  mkdirSync(join(probe,'assets'));
  // A script in the head gives the page a policy.
  writeFileSync(join(probe,'assets/head.js'),'');
  cpSync(join(ROOT,'web/tests/fixtures/InterVariable.ttf'),join(probe,'assets/Term.ttf'));
  const plain=join(tmp,'plain-app');
  cpSync(probe,plain,{recursive:true});
  const contract=join(plain,'app.contract');
  writeFileSync(contract,readFileSync(contract,'utf8').replace(/:\n +:focus-visible:\n.+/,''));
  [browser]=await Promise.all([
    cdpBrowser({args:SOFTWARE}),
    publish('meter',join(ROOT,'apps/surface-meter')),
    publish('probe',probe),
    publish('paint',paint),
    publish('modes',modes),
    publish('plain',plain),
  ]);
},300000);
afterAll(async()=>{
  await browser?.close();
  rmSync(tmp,{recursive:true,force:true});
});

async function open(name,setup='',serve=text=>text,worker=COUNTED) {
  const server=Bun.serve({hostname:'127.0.0.1',port:0,async fetch(request){
    const {pathname}=new URL(request.url),file=Bun.file(join(sites[name],pathname==='/'?'index.html':pathname));
    if(!await file.exists())return new Response(null,{status:404});
    const headers=policies[name]&&pathname==='/'?{'Content-Security-Policy':policies[name]}:{};
    if(pathname==='/')return new Response(serve(await file.text()),{headers:{...headers,'Content-Type':'text/html'}});
    if(!pathname.endsWith('/worker.mjs'))return new Response(file,{headers});
    return new Response(worker+await file.text(),{headers:{'Content-Type':'text/javascript'}});
  }});
  const {targetId,sessionId}=await browser.page();
  const send=(method,params={})=>browser.cdp.send(method,params,sessionId);
  const evaluate=async expression=>{
    const {result,exceptionDetails}=await send('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});
    if(exceptionDetails)throw Error(exceptionDetails.exception?.description??exceptionDetails.text);
    return result.value;
  };
  await send('Page.enable');
  await send('Emulation.setFocusEmulationEnabled',{enabled:true});
  await send('Page.addScriptToEvaluateOnNewDocument',{source:COUNT+setup});
  await send('Page.navigate',{url:server.url.href});
  const page={
    send,evaluate,
    until:(what,signal)=>fixtureReady({evaluate},what,signal),
    text:id=>evaluate(`document.querySelector('[data-testid=${id}]').textContent`),
    press:id=>evaluate(`document.querySelector('[data-testid=${id}]').click()`),
    /** The pictures in a number of updates of `DISPLAY`, and whether nothing asks for another. */
    display:(hz,updates)=>evaluate(`new Promise(done=>{
      const channel=new BroadcastChannel('display');
      channel.onmessage=({data})=>done(data);
      channel.postMessage([${hz},${updates}]);
    })`),
    /** What the probe has told the app. */
    heard:async()=>(await page.text('heard')).split(';').slice(0,-1),
    says:(id,text)=>page.until(`${id} ${text}`,`document.querySelector('[data-testid=${id}]').textContent.includes(${JSON.stringify(text)})`),
    box:()=>evaluate(`(({x,y,width,height})=>({x,y,width,height}))(document.querySelector('canvas').getBoundingClientRect())`),
    /** What the screen shows at parts of the canvas's width, halfway down. */
    async colors(...parts){
      const clip={...await page.box(),scale:1};
      const {data}=await send('Page.captureScreenshot',{format:'png',clip});
      return evaluate(`(async()=>{
        const image=await createImageBitmap(await (await fetch('data:image/png;base64,${data}')).blob());
        const c=new OffscreenCanvas(image.width,image.height).getContext('2d');
        c.drawImage(image,0,0);
        return ${JSON.stringify(parts)}.map(part=>c.getImageData(Math.floor(image.width*part),image.height/2,1,1).data.slice(0,3).join());
      })()`);
    },
    async shows(parts,colors){
      let now;
      for(let end=Date.now()+10000;Date.now()<end;){
        now=await page.colors(...parts);
        if(now.join(' ')===colors.join(' '))return;
        await Bun.sleep(50);
      }
      expect(now).toEqual(colors);
    },
    async mouse(type,x,y,more={}){
      const at=await page.box();
      await send('Input.dispatchMouseEvent',{type,x:at.x+x,y:at.y+y,...more});
    },
    async touch(type,...points){
      const at=await page.box();
      await send('Input.dispatchTouchEvent',{type,touchPoints:points.map(([x,y],id)=>({x:at.x+x,y:at.y+y,id}))});
    },
    async close(){
      await browser.cdp.send('Target.closeTarget',{targetId});
      server.stop(true);
    },
  };
  await page.until('the canvas',`!!document.querySelector('canvas')`);
  return page;
}
const using=(name,setup,run,serve,worker)=>async()=>{
  const page=await open(name,setup,serve,worker);
  try{await run(page);}finally{await page.close();}
};

const GREEN='40,180,90',GREY='204,204,204';

test('the meter draws each level that the canvas passes, and nothing between them',using('meter','',async page=>{
  await page.shows([0.35,0.45],[GREEN,GREY]);
  await page.press('high');
  await page.shows([0.7,0.8],[GREEN,GREY]);
  await page.press('low');
  await page.shows([0.2,0.3],[GREEN,GREY]);
  expect(await page.evaluate(`document.querySelector('canvas').getAttribute('aria-description')`)).toBe('25 percent');
  const before=await page.evaluate('frames');
  await Bun.sleep(10000);
  expect(await page.evaluate('frames')).toBe(before);
}));

test('a surface that asks for every frame gets them, which the count at rest would show',using('probe','',async page=>{
  await page.shows([0.5],['128,0,0']);
  const before=await page.evaluate('frames');
  await page.press('busy');
  await page.until('frames',`frames>${before}+10`);
}));

test('a surface that asks for every frame draws at most 120 in a second, and an event at once',using('probe','',async page=>{
  await page.until('the first frame','frames>0');
  await page.display(60,1);
  await page.shows([0.5],['128,0,0']);
  expect(await page.display(240,0)).toEqual([0,true]);
  await page.mouse('mouseMoved',10,20);
  expect((await page.display(240,1))[0]).toBe(1);
  await page.press('busy');
  await page.display(60,1);
  for(const hz of [60,120,240])expect([hz,(await page.display(hz,hz))[0]]).toEqual([hz,Math.min(hz,120)]);
  expect((await page.display(240,2))[0]).toBe(1);
  await page.press('busy');
  await page.says('count','2');
  expect((await page.display(240,1))[0]).toBe(1);
},undefined,DISPLAY));

test('a tap runs message=, and a pinch of a trackpad zooms',using('meter','',async page=>{
  await page.shows([0.35,0.45],[GREEN,GREY]);
  await page.mouse('mousePressed',50,20,{button:'left',clickCount:1});
  await page.mouse('mouseReleased',50,20,{button:'left',clickCount:1});
  await page.says('taps','Taps 1');
  await page.mouse('mouseWheel',50,20,{deltaX:0,deltaY:-50,modifiers:2});
  await page.says('zoom','Zoom 1.6');
  await page.shows([0.6,0.7],[GREEN,GREY]);
}));

test('a resize draws the new size',using('meter','',async page=>{
  await page.shows([0.35,0.45],[GREEN,GREY]);
  await page.send('Emulation.setDeviceMetricsOverride',{width:500,height:400,deviceScaleFactor:2,mobile:false});
  await page.until('the new size',`document.querySelector('canvas').getBoundingClientRect().width<500`);
  await page.shows([0.35,0.45],[GREEN,GREY]);
}));

test('without WebGPU error= hears why once, and the page works',using('meter',NO_GPU,async page=>{
  await page.says('failure','no WebGPU');
  expect(await page.text('failure')).toBe('This browser has no WebGPU. Show another view from error=.');
  await page.press('high');
  await page.says('level','Level 0.75');
  expect(await page.evaluate(`performance.getEntriesByType('resource').filter(({name})=>/worker|wasm/.test(name)).length`)).toBe(0);
}));

test('the mouse, the wheel, keys and focus arrive in their order',using('probe','',async page=>{
  await page.shows([0.5],['128,0,0']);
  await page.mouse('mouseMoved',10,20);
  await page.says('heard','Hover');
  await page.mouse('mousePressed',10,20,{button:'right',buttons:2,clickCount:1});
  await page.mouse('mouseMoved',30,40,{button:'right',buttons:2});
  await page.mouse('mouseReleased',30,40,{button:'right',clickCount:1});
  await page.says('heard','Up');
  await page.mouse('mouseWheel',30,40,{deltaX:0,deltaY:120});
  await page.says('heard','Wheel');
  await page.send('Input.dispatchKeyEvent',{type:'rawKeyDown',code:'KeyA',key:'a'});
  await page.says('heard','KeyA true');
  await page.evaluate(`document.activeElement.blur()`);
  await page.says('heard','KeyA false');
  expect(await page.heard()).toEqual(['args é 0.5 true','Hover 0 0 [10.0, 20.0] Mouse','Down 0 2 [10.0, 20.0] Mouse',
    'Move 0 2 [30.0, 40.0] Mouse','Up 0 2 [30.0, 40.0] Mouse','Wheel [0.0, 120.0] false','KeyA true a types a','KeyA false a']);
}));

test('a key has the text of its layout and its modifiers',using('probe','',async page=>{
  await page.shows([0.5],['128,0,0']);
  await page.evaluate(`document.querySelector('canvas').focus()`);
  const SHIFT=8,CONTROL=2,ALT=1,META=4;
  const hears=async(code,key,modifiers,press,release=`${code} false ${key}`)=>{
    const before=(await page.heard()).length;
    for(const type of ['rawKeyDown','keyUp'])await page.send('Input.dispatchKeyEvent',{type,code,key,modifiers});
    await page.until(code,`document.querySelector('[data-testid=heard]').textContent.split(';').length>${before+2}`);
    expect((await page.heard()).slice(before)).toEqual([press,release]);
  };
  await hears('KeyE','e',0,'KeyE true e types e');
  await hears('KeyE','E',SHIFT,'KeyE true E Shift types E','KeyE false E Shift');
  await hears('KeyC','c',CONTROL,'KeyC true c Control','KeyC false c Control');
  await hears('KeyF','f',ALT,'KeyF true f Alt','KeyF false f Alt');
  await hears('KeyC','c',META,'KeyC true c Meta','KeyC false c Meta');
  await hears('Enter','Enter',0,'Enter true Enter');
  await hears('Quote','Dead',0,'Quote true Dead');
  await hears('KeyE','é',0,'KeyE true é types é');
  // No command of the browser's protocol holds AltGr. Windows sends it as Control and Alt.
  const press=(key,held)=>page.evaluate(`(()=>{
    const canvas=document.querySelector('canvas');
    const event=new KeyboardEvent('keydown',{code:'KeyE',key:'${key}',bubbles:true,cancelable:true,${held}});
    canvas.dispatchEvent(event);
    canvas.dispatchEvent(new KeyboardEvent('keyup',{code:'KeyE',key:'${key}',bubbles:true,${held}}));
    return event.defaultPrevented;
  })()`);
  const last=async(press,release=press.split(' types ')[0].replace('true','false'))=>{
    await page.says('heard',`${press};${release.slice(0,12)}`);
    expect((await page.heard()).slice(-2)).toEqual([press,release]);
  };
  expect(await press('€','modifierAltGraph:true')).toBe(true);
  await last('KeyE true € types €');
  expect(await press('ę','modifierAltGraph:true,ctrlKey:true,altKey:true')).toBe(true);
  await last('KeyE true ę types ę');
  expect(await press('ė','altKey:true')).toBe(false);
  await last('KeyE true ė Alt');
  await page.evaluate(`Object.defineProperty(navigator,'platform',{value:'MacIntel'})`);
  expect(await press('´','altKey:true')).toBe(true);
  await last('KeyE true ´ types ´');
  expect(await press('ë','altKey:true,metaKey:true')).toBe(false);
  await last('KeyE true ë Alt Meta');
}));

/** Turns `inputmode` to text and gives the canvas the focus. */
async function types(page) {
  await page.shows([0.5],['128,0,0']);
  await page.press('type');
  await page.until('the field',`!!document.querySelector('canvas').parentElement.shadowRoot`);
  await page.evaluate(`document.querySelector('canvas').focus()`);
}
const FIELD=`document.querySelector('canvas').parentElement.shadowRoot.activeElement`;
const composes=(page,text)=>page.send('Input.imeSetComposition',{text,selectionStart:text.length,selectionEnd:text.length});

test('an input method drafts and commits once, and a key that it takes is no key',using('probe','',async page=>{
  await types(page);
  const before=(await page.heard()).length;
  const key=(type,key,code,more)=>page.send('Input.dispatchKeyEvent',{type,key,code,...more});
  const hears=async(...said)=>{
    await page.until(said.at(-1),`document.querySelector('[data-testid=heard]').textContent.split(';').length>${before+said.length}`);
    expect((await page.heard()).slice(before)).toEqual(said);
  };
  // The code 229 marks a key that the input method took.
  await key('rawKeyDown','Process','KeyN',{windowsVirtualKeyCode:229});
  await composes(page,'に');
  await key('keyUp','n','KeyN');
  await composes(page,'日本🗾');
  await page.send('Input.insertText',{text:'日本🗾'});
  const word=['draft に [0, 1]','draft 日本🗾 [0, 4]','commit 日本🗾'];
  await hears(...word);
  await key('keyDown','a','KeyA',{text:'a',windowsVirtualKeyCode:65});
  await key('keyUp','a','KeyA',{windowsVirtualKeyCode:65});
  const plain=['KeyA true a types a','KeyA false a'];
  await hears(...word,...plain);
  // A phone's keyboard has no key for what it types and takes back.
  await page.send('Input.insertText',{text:'é'});
  await key('keyDown','Backspace','',{commands:['deleteBackward']});
  const phone=['commit é','Delete { before: 1, after: 0, code_points: true }'];
  await hears(...word,...plain,...phone);
  await composes(page,'x');
  await composes(page,'');
  const cancelled=['draft x [0, 1]','commit '];
  await hears(...word,...plain,...phone,...cancelled);
  await composes(page,'y');
  await page.evaluate(`document.querySelector('[data-testid=tell]').focus()`);
  await hears(...word,...plain,...phone,...cancelled,'draft y [0, 1]','commit ');
}));

test('the field of a canvas is at its cursor, and Tab goes past both',using('probe','',async page=>{
  await types(page);
  const place=await page.evaluate(`(()=>{
    const canvas=document.querySelector('canvas').getBoundingClientRect(),field=${FIELD}.getBoundingClientRect();
    return [field.left-canvas.left,field.top-canvas.top,field.height,${FIELD}.getAttribute('aria-label')];
  })()`);
  expect(place).toEqual([40,30,20,'Probe']);
  const tab=async modifiers=>{
    for(const type of ['rawKeyDown','keyUp'])
      await page.send('Input.dispatchKeyEvent',{type,key:'Tab',code:'Tab',windowsVirtualKeyCode:9,modifiers});
    return page.evaluate(`document.activeElement.dataset.testid??document.activeElement.localName`);
  };
  expect(await tab(0)).toBe('glyphs');
  const rings=()=>page.evaluate(`['canvas','[data-testid=probe]'].map(it=>getComputedStyle(document.querySelector(it)).outlineStyle)`);
  expect(await rings()).toEqual(['none','none']);
  expect(await tab(8)).toBe('probe');
  expect(await rings()).toEqual(['none','solid']);
  expect(await page.evaluate(`${FIELD}?.localName`)).toBe('textarea');
  expect(await tab(8)).toBe('body');
}));

test('the ring of the browser stays through a turn, and shows when the field comes to a canvas in focus',using('plain','',async page=>{
  await types(page);
  const ring=()=>page.evaluate(`getComputedStyle(document.querySelector('canvas')).outlineStyle`);
  expect(await ring()).toBe('auto');
  await page.press('tell');
  await page.says('heard','from a timer');
  expect(await ring()).toBe('auto');
  await page.press('type');
  await page.until('the canvas in focus',`!${FIELD}`);
  await page.press('type');
  await page.until('the field in focus',`!!${FIELD}`);
  expect(await ring()).toBe('auto');
  await page.evaluate(`document.querySelector('[data-testid=tell]').focus()`);
  expect(await ring()).toBe('none');
}));

test('inputmode=none ends a draft, and the canvas has the keys again',using('probe','',async page=>{
  await types(page);
  await composes(page,'y');
  await page.says('heard','draft y');
  await page.press('type');
  await page.until('the canvas in focus',`document.activeElement.localName==='canvas'`);
  await page.says('heard','commit ;');
  for(const type of ['rawKeyDown','keyUp'])await page.send('Input.dispatchKeyEvent',{type,code:'KeyA',key:'a'});
  await page.says('heard','KeyA false');
  expect((await page.heard()).slice(-4)).toEqual(['draft y [0, 1]','commit ','KeyA true a types a','KeyA false a']);
}));

test('a shortcut that the browser also runs in a field is a key alone',using('probe','',async page=>{
  await types(page);
  const before=(await page.heard()).length,CONTROL=2;
  await page.send('Runtime.evaluate',{userGesture:true,expression:`document.addEventListener('copy',event=>{
    event.clipboardData.setData('text/plain','pasted');
    event.preventDefault();
  },{once:true});document.execCommand('copy')`});
  const press=(code,key,commands)=>page.send('Input.dispatchKeyEvent',{type:'rawKeyDown',code,key,modifiers:CONTROL,commands});
  await press('KeyV','v',['paste']);
  await press('Backspace','Backspace',['deleteWordBackward']);
  await press('Enter','Enter',['insertLineBreak']);
  await page.send('Input.insertText',{text:'é'});
  await page.says('heard','commit é');
  expect((await page.heard()).slice(before)).toEqual(['KeyV true v Control','Backspace true Backspace Control','Enter true Enter Control','commit é']);
}));

test('a tap opens the field and a drag does not',using('probe','',async page=>{
  await page.shows([0.5],['128,0,0']);
  await page.press('type');
  await page.until('the field',`!!document.querySelector('canvas').parentElement.shadowRoot`);
  await page.touch('touchStart',[20,20]);
  await page.touch('touchEnd');
  await page.until('the field in focus',`${FIELD}?.localName==='textarea'`);
  await page.evaluate(`document.querySelector('[data-testid=tell]').focus()`);
  await page.touch('touchStart',[20,20]);
  await page.touch('touchMove',[20,70]);
  await page.touch('touchEnd');
  await page.says('heard','Move');
  await page.until('the canvas in focus',`document.activeElement.localName==='canvas'`);
}));

test('a wheel has its modifiers, and a contact says what it is',using('probe','',async page=>{
  await page.shows([0.5],['128,0,0']);
  const wheel=async(modifiers,heard)=>{
    await page.mouse('mouseWheel',10,20,{deltaX:0,deltaY:120,modifiers});
    await page.says('heard',heard);
  };
  await wheel(1,'Wheel [0.0, 120.0] false Alt;');
  await wheel(8,'Wheel [120.0, 0.0] false Shift;');
  await page.mouse('mouseMoved',10,20,{pointerType:'pen'});
  await page.says('heard','Hover 0 0 [10.0, 20.0] Pen;');
  await page.touch('touchStart',[80,50]);
  await page.says('heard','Down 0 0 [80.0, 50.0] Touch;');
  await page.touch('touchStart',[80,50],[120,50]);
  await page.touch('touchMove',[20,50],[180,50]);
  await page.says('heard','Pinch Down');
  expect((await page.heard()).filter(text=>text.startsWith('Cancel')).every(text=>text.endsWith(' Touch'))).toBe(true);
}));

test('two fingers end their contacts and pinch',using('probe','',async page=>{
  await page.shows([0.5],['128,0,0']);
  await page.touch('touchStart',[80,50]);
  await page.touch('touchStart',[80,50],[120,50]);
  await page.touch('touchMove',[60,50],[140,50]);
  await page.touch('touchMove',[20,50],[180,50]);
  await page.touch('touchEnd');
  await page.says('heard','Pinch Up');
  const heard=await page.heard(),kinds=heard.map(text=>text.split(' ').slice(0,2).join(' '));
  expect(kinds.slice(0,3)).toEqual(['args é','Down 0','Down 1']);
  expect(kinds.filter(kind=>kind.startsWith('Cancel')).sort()).toEqual(['Cancel 0','Cancel 1']);
  expect(kinds.lastIndexOf('Cancel 1')).toBeLessThan(kinds.indexOf('Pinch Down'));
  const scale=heard.filter(text=>text.startsWith('Pinch Move')).reduce((all,text)=>all*text.split(' ')[2],1);
  expect(scale).toBeGreaterThan(1.9);
  expect(kinds.at(-1)).toBe('Pinch Up');
}));

test('text comes from the system and from a font of the Contract, in its own faces',using('probe','',async page=>{
  await page.shows([0.5],['128,0,0']);
  await page.press('glyphs');
  await page.says('heard','Term');
  await page.says('count','1');
  const [mono,term]=(await page.heard()).slice(-2).map(text=>text.split('|'));
  for(const [metrics,h,emoji,space] of [mono,term]){
    expect(metrics).toMatch(/ true true$/);
    const [kind,w,height,,top,bytes,full]=h.split(' ');
    expect([kind,Number(bytes),full]).toEqual(['alpha',w*height,'true']);
    expect(Math.abs(top-height)).toBeLessThanOrEqual(1);
    const [colors,ew,eh,,,size]=emoji.split(' ');
    if(colors==='color')expect(Number(size)).toBe(ew*eh*4);
    expect(space).toBe('alpha 0 0 0 0 0 false');
  }
  // The probe asks for bold, and gets the only face, unchanged.
  const width=await page.evaluate(`(async()=>{
    await document.fonts.load('40px Term');
    const context=new OffscreenCanvas(1,1).getContext('2d');
    context.font='40px Term';
    return context.measureText('0').width.toFixed(2);
  })()`);
  expect(term[0]).toStartWith(`Term ${width} `);
  expect(mono[0]).not.toContain(width);
}));

test('a page with a policy lets the worker of its surface start',()=>{
  expect(policies.probe).toContain("; worker-src 'self';");
});

test('a timer of the browser wakes a surface that rests',using('probe','',async page=>{
  await page.shows([0.5],['128,0,0']);
  await page.press('timer');
  await page.shows([0.5],['128,255,0']);
}));

test('a message from a timer of the browser arrives while the surface rests',using('probe','',async page=>{
  await page.shows([0.5],['128,0,0']);
  await page.press('tell');
  await page.says('heard','from a timer');
}));

test.each([['fail','The probe failed.'],['panic','The probe panicked.']])('%s ends the surface and tells error= once',(id,why)=>
  using('probe','',async page=>{
    await page.shows([0.5],['128,0,0']);
    await page.press(id);
    await page.says('failure',why);
    await page.press('glyphs');
    await Bun.sleep(200);
    expect(await page.text('failures')).toBe('1');
    expect(await page.text('heard')).not.toContain('Term');
  })());

test('a lost device is asked for again, and the picture comes back',using('meter','',async page=>{
  await page.shows([0.35,0.45],[GREEN,GREY]);
  await page.evaluate(`new BroadcastChannel('lose').postMessage(1)`);
  await page.until('a second device','devices===2');
  await page.press('high');
  await page.shows([0.7,0.8],[GREEN,GREY]);
  expect(await page.text('failure')).toBe('');
}));

test('a surface waits for its size with no frame, then draws',using('probe',UNSIZED,async page=>{
  await page.until('the device','devices===1');
  await Bun.sleep(500);
  expect(await page.evaluate('frames')).toBe(0);
  expect(await page.text('failure')).toBe('');
  await page.evaluate('resize()');
  await page.shows([0.5],['128,0,0']);
}));

test('a surface that cannot start says so before it has a size',using('probe',UNSIZED,async page=>{
  await page.press('broken');
  await page.says('failure','The probe cannot start.');
  expect(await page.text('failures')).toBe('1');
}));

const HIDE=`Object.defineProperty(document,'hidden',{value:true,configurable:true});document.dispatchEvent(new Event('visibilitychange'))`;
const SHOW=`delete document.hidden;document.dispatchEvent(new Event('visibilitychange'))`;
test('a canvas outside the viewport stays hidden when its page returns',using('probe','',async page=>{
  await page.shows([0.5],['128,0,0']);
  await page.evaluate(`document.head.insertAdjacentHTML('beforeend','<style id="away">canvas{transform:translateY(200vh)!important}</style>')`);
  await page.says('heard','visible false');
  await page.evaluate(HIDE);
  await page.evaluate(SHOW);
  await page.press('tell');
  await page.says('heard','from a timer');
  expect(await page.heard()).not.toContain('visible true');
  await page.evaluate("document.getElementById('away').remove()");
  await page.says('heard','visible true');
  expect((await page.heard()).filter(text=>text.startsWith('visible '))).toEqual(['visible false','visible true']);
}));

test.each([
  ['with no height',`document.head.insertAdjacentHTML('beforeend','<style id="flat">canvas{height:0!important}</style>')`,`document.getElementById('flat').remove()`],
  ['on a hidden page',HIDE,SHOW],
])('a surface %s asks for no frame, and draws the newest argument when it is seen',(_,away,back)=>
  using('meter','',async page=>{
    await page.shows([0.35,0.45],[GREEN,GREY]);
    await page.evaluate(away);
    await Bun.sleep(300);
    const before=await page.evaluate('frames');
    for(const level of ['low','high']){
      await page.press(level);
      await Bun.sleep(200);
    }
    expect(await page.evaluate('frames')).toBe(before);
    await page.evaluate(back);
    await page.shows([0.7,0.8],[GREEN,GREY]);
  })());

test('a surface that draws nothing outlives any number of lost devices',using('probe','',async page=>{
  await page.shows([0.5],['128,0,0']);
  await page.press('still');
  for(let made=2;made<9;made++){
    await Bun.sleep(200);
    await page.evaluate(`new BroadcastChannel('lose').postMessage(1)`);
    await page.until('device '+made,`devices===${made}`);
  }
  await Bun.sleep(200);
  expect(await page.text('failure')).toBe('');
}));

test('a wheel with steps is told from a trackpad, also where reading the mode first turns pixels to lines',using('probe','',async page=>{
  await page.shows([0.5],['128,0,0']);
  const turn=async(event,heard)=>{
    await page.evaluate(`(()=>{const event=${event};document.querySelector('canvas').dispatchEvent(event);})()`);
    await page.says('heard',heard);
  };
  const pixels=down=>`new WheelEvent('wheel',{deltaY:${down},cancelable:true})`;
  await turn(pixels(100),'Wheel [0.0, 100.0] false');
  await turn(pixels(-240),'Wheel [0.0, -240.0] false');
  await turn(pixels(37),'Wheel [0.0, 37.0] true');
  await turn(`(()=>{
    let read=false,lines=false;
    return Object.defineProperties(${pixels(49)},{
      deltaMode:{get(){lines||=!read;return Number(lines);}},
      deltaY:{get(){read=true;return lines?3:49;}},
    });
  })()`,'Wheel [0.0, 48.0] false');
}));

test('an argument whose type the build does not know goes by its value',using('meter','',async page=>{
  await page.shows([0.35,0.45],[GREEN,GREY]);
  expect(await page.text('failure')).toBe('');
},html=>{
  // The options are in the page's elements and in its script.
  const untyped=html.replaceAll('[[&quot;level&quot;,&quot;number&quot;]]','[[&quot;level&quot;,&quot;&quot;]]')
    .replaceAll('[[\\"level\\",\\"number\\"]]','[[\\"level\\",\\"\\"]]');
  expect(untyped).not.toMatch(/level[^,]*,[^,]*number/);
  return untyped;
}));

/** The middle of each canvas and of the box that comes after it, in the order of the page. */
const pairs=async page=>{
  const {data}=await page.send('Page.captureScreenshot',{format:'png'});
  return page.evaluate(`(async()=>{
    const image=await createImageBitmap(await (await fetch('data:image/png;base64,${data}')).blob());
    const c=new OffscreenCanvas(image.width,image.height).getContext('2d');
    c.drawImage(image,0,0);
    return [...document.querySelectorAll('canvas,[data-testid$=-box]')].map(node=>{
      const {x,y,width,height}=node.getBoundingClientRect();
      return c.getImageData(x+width/2,y+height/2,1,1).data.slice(0,3).join();
    });
  })()`);
};
async function showsPairs(page,colors){
  let now;
  for(let end=Date.now()+10000;Date.now()<end;await Bun.sleep(50)){
    now=await pairs(page);
    if(now.join(' ')===colors.join(' '))return;
  }
  expect(now).toEqual(colors);
}

test('a color is what a box at the same place shows, and a new scheme binds and draws once',using('paint','',async page=>{
  const shows=colors=>showsPairs(page,colors);
  const DAY='250,250,250',NIGHT='30,47,65';
  const light='[250, 250, 250, 255] [51, 102, 153, 255];',dark='[30, 47, 65, 255] [255, 204, 0, 128];';
  await shows([DAY,DAY,NIGHT,NIGHT]);
  expect(await page.text('page')).toBe(light);
  const night=await page.text('night');
  expect(night).toStartWith('[30, 47, 65, 255] ');
  expect(await page.evaluate('frames')).toBe(2);

  await page.press('dark');
  await shows([NIGHT,NIGHT,NIGHT,NIGHT]);
  expect(await page.text('page')).toBe(light+dark);
  expect(await page.evaluate('frames')).toBe(3);

  // Another argument goes with the same colors.
  await page.press('flip');
  await shows(['255,204,0',NIGHT,NIGHT,NIGHT]);
  expect(await page.text('page')).toBe(light+dark+dark);
  expect(await page.evaluate('frames')).toBe(4);

  // Nothing in a box without a layout tells of a change, so the canvas reads its colors when it is seen.
  await page.evaluate(`document.head.insertAdjacentHTML('beforeend','<style id="away">canvas{display:none!important}</style>')`);
  await Bun.sleep(200);
  await page.evaluate(`document.documentElement.style.colorScheme='light'`);
  await Bun.sleep(200);
  expect(await page.text('page')).toBe(light+dark+dark);
  await page.evaluate(`document.getElementById('away').remove()`);
  await shows(['51,102,153',DAY,NIGHT,NIGHT]);
  expect(await page.text('page')).toBe(light+dark+dark+light);
  expect(await page.text('night')).toBe(night);

  // A browser can write a color as rgb(). A form that nothing here reads leaves the last color.
  let heard=light+dark+dark+light;
  for(const [written,colors] of [
    ['rgba(1, 2, 3, 0.5)','[1, 2, 3, 128] [1, 2, 3, 128];'],
    ['rgb(4 5 6)','[4, 5, 6, 255] [4, 5, 6, 255];'],
    ['lab(50% 40 59.5)','[4, 5, 6, 255] [4, 5, 6, 255];'],
  ]){
    await page.evaluate(`{const read=CSSStyleDeclaration.prototype.getPropertyValue;
      CSSStyleDeclaration.prototype.getPropertyValue=function(name){return name.startsWith('--exact-surface-')?'${written}':read.call(this,name);}}`);
    await page.press('flip');
    heard+=colors;
    for(let end=Date.now()+5000;Date.now()<end&&await page.text('page')!==heard;)await Bun.sleep(50);
    expect(await page.text('page')).toBe(heard);
  }
}));

test('a token that follows a mode or a dial is what its box shows, and each change binds once',using('modes','',async page=>{
  const shown=(ground,line,pinned)=>[ground,ground,line,line,pinned,pinned];
  const bound=async count=>expect((await page.text('page')).split(';').length-1).toBe(count);
  await showsPairs(page,shown('250,250,250','116,96,168','255,255,255'));
  await bound(1);
  for(const [index,[press,...colors]] of [
    ['turn','250,250,250','163,86,59','255,255,255'],
    ['dark','30,47,65','246,168,141','0,0,0'],
    ['more','0,0,0','246,168,141','0,0,0'],
  ].entries()){
    await page.press(press);
    await showsPairs(page,shown(...colors));
    await bound(index+2);
  }
  // Three canvases drew once each, then three, all and one of them.
  expect(await page.evaluate('frames')).toBe(3+3+3+2);
}));

test('exact dev web builds the crates beside the app again after each edit, also after a first build that failed',async()=>{
  const dir=join(tmp,'dev'),app=join(dir,'app'),crate=join(dir,'crate'),meter=join(ROOT,'apps/surface-meter');
  mkdirSync(app,{recursive:true});
  for(const file of ['app.json','app.contract'])cpSync(join(meter,file),join(app,file));
  writeFileSync(join(app,'Cargo.toml'),'[dependencies]\nmeter-view = { path = "../crate" }\n');
  cpSync(join(meter,'src'),join(crate,'src'),{recursive:true});
  writeFileSync(join(crate,'Cargo.toml'),`[workspace]\n[package]\nname = "meter-view"\nversion = "0.1.0"\nedition = "2024"\n[dependencies]\nexact-gpu-surface = { path = "${ROOT}gpu/surface" }\nscale = { path = "../scale" }\n`);
  const scale=join(dir,'scale/src/lib.rs');
  mkdirSync(join(dir,'scale/src'),{recursive:true});
  writeFileSync(join(dir,'scale/Cargo.toml'),'[workspace]\n[package]\nname = "scale"\nversion = "0.1.0"\n');
  writeFileSync(scale,'fn broken(');
  const shader=join(crate,'src/bar.wgsl'),wgsl=readFileSync(shader,'utf8');
  writeFileSync(shader,wgsl+'\nfn broken(');
  const port=await freePort();
  const dev=Bun.spawn([webPublisher(process.env.EXACT_WEB_PUBLISHER),'dev','web','--port',String(port),'--no-interactive'],{cwd:app,stdin:'pipe',stdout:'ignore',stderr:'ignore'});
  const shown=async(what,signal)=>{
    for(let end=Date.now()+60000;Date.now()<end;await Bun.sleep(100)){
      const page=await fetch(`http://127.0.0.1:${port}/`).then(answer=>answer.text()).catch(()=>'');
      const found=signal(page);
      if(found)return found;
    }
    throw Error('No '+what);
  };
  try{
    await shown('refusal of the crate',page=>page.includes('must also build on this machine'));
    writeFileSync(scale,'');
    await shown('refusal of the WGSL',page=>page.includes('bar.wgsl'));
    writeFileSync(shader,wgsl);
    let module;
    const next=page=>{
      const [found]=page.match(/worlds\/[0-9a-f]{64}/)??[];
      return found&&found!==module&&(module=found);
    };
    await shown('page after the repair',next);
    writeFileSync(shader,wgsl+'\n// Edited.\n');
    await shown('page after an edit to the WGSL',next);
    const rust=join(crate,'src/lib.rs');
    writeFileSync(rust,readFileSync(rust,'utf8').replace('0.8, 0.8, 0.8','0.7, 0.7, 0.7'));
    await shown('page after an edit to the Rust',next);
  }finally{
    dev.kill();
    await dev.exited;
  }
},240000);
