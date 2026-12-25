import {expect, test} from 'bun:test';
import {mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {webPublisher} from './support/browser.mjs';

const source = `sound "assets/pulse.wav"
type Hit = { src: string, at: number, gain: number, group: string }
component Pad:
  action hit:
    playSound("assets/pulse.wav", gain=0.8, group="pad")
  action hits:
    playSounds([${[100,225,350].map(at => `Hit(src="assets/pulse.wav", at=performanceNow() + ${at}, gain=0.8, group="pad")`).join(', ')}])
  action slide:
    setSounds(group="pad", playbackRate=2, pan=1)
  action quiet:
    stopSounds(group="pad")
  view:
    column:
      button "Hits" press=hits
      button "Slide" press=slide
      button "Quiet" press=quiet
      button "Hit" press=hit
`;

test('scheduled group hits, live rate and stop reach Chrome output', async () => {
  const app = mkdtempSync(join(tmpdir(), 'exact-pad-')), out = join(app, 'site');
  const cli = webPublisher(process.env.EXACT_WEB_PUBLISHER);
  let browser, server;
  try {
    mkdirSync(join(app, 'assets'));
    // A one-second periodic probe with a known maximum difference between adjacent samples.
    const header = readFileSync(join(import.meta.dir,'../../semantics/corpus/actions/assets/tick.wav')).subarray(0,44);
    const pcm = Buffer.alloc(96000);
    for(let i=0;i<48000;i++) pcm.writeInt16LE(Math.round(12000*Math.cos(i*Math.PI/96)), i*2);
    header.writeUInt32LE(pcm.length+36,4);
    header.writeUInt32LE(pcm.length,40);
    writeFileSync(join(app,'assets/pulse.wav'), Buffer.concat([header,pcm]));
    writeFileSync(join(app,'app.json'), '{"name":"Pad","app":{"name":"Pad","id":"dev.exact.pad"}}');
    const check = text => {
      writeFileSync(join(app,'app.contract'),text);
      return Bun.spawnSync([cli,'check','web','--json'], {cwd:app});
    };
    const refused = check(source.replace(/^sound .*\n/, ''));
    expect(refused.exitCode).toBe(1);
    expect(refused.stdout.toString()).toContain('type-sound-undeclared');
    const result = check(source);
    expect(result.exitCode, result.stdout.toString()).toBe(0);
    const build = Bun.spawnSync([cli,'--static-web','build',app,'--out',out,'--json']);
    expect(build.exitCode, build.stdout.toString()).toBe(0);
    server = Bun.serve({hostname:'127.0.0.1',port:0,fetch(req) {
      const path = new URL(req.url).pathname;
      return new Response(Bun.file(join(out,path==='/'?'index.html':path)));
    }});
    browser = await suiteBrowser();
    const page = await browser.newPage();
    await page.addInitScript(() => {
      globalThis.exactClock = {now:()=>1234};
      // Model 10 ms output latency and an origin different from the document's.
      globalThis.AudioContext = class extends OfflineAudioContext {
        constructor() {super(2, 36000, 48000); globalThis.ctx = this;}
        get state() {return this.allowed ? 'running' : 'suspended';}
        resume() {this.allowed = true; return Promise.resolve();}
        getOutputTimestamp() {return {contextTime:0,performanceTime:1244};}
        async decodeAudioData(bytes) {
          const decoded = await super.decodeAudioData(bytes);
          globalThis.decodes = (globalThis.decodes || 0)+1;
          return decoded;
        }
      };
    });
    await page.goto(server.url.href);
    await page.waitForFunction(()=>globalThis.decodes);
    await page.evaluate(() => document.querySelectorAll('button')[3].click());
    await page.getByText('Hits').click();
    const samples = await page.evaluate(async () => {
      const slide = ctx.suspend(.4), stop = ctx.suspend(.6);
      const rendering = ctx.startRendering();
      await slide;
      document.querySelectorAll('button')[1].click();
      await OfflineAudioContext.prototype.resume.call(ctx);
      await stop;
      document.querySelectorAll('button')[2].click();
      await OfflineAudioContext.prototype.resume.call(ctx);
      const audio = await rendering;
      const left = audio.getChannelData(0), right = audio.getChannelData(1);
      const range = (start,end) => right.slice(start*48,end*48);
      const crossings = data => data.filter((x,i)=>x>=0 && data[i-1]<0).length;
      return {decodes, blocked:range(0,80).every(x=>x===0), hits:[90,215,340].map(t=>range(t-5,t+5).findIndex((x,i,a)=>x>.18 && a[i-1]<.05)/48-5),
        before:crossings(range(350,390)), after:crossings(range(450,490)),
        jump:Math.max(...range(395,430).map((x,i,a)=>Math.abs(x-(a[i-1]??x)))),
        panned:left.slice(480*48,500*48).every(x=>Math.abs(x)<.001),
        silent:[left,right].every(data=>data.slice(605*48).every(x=>x===0))};
    });
    console.info(samples);
    for(const delta of samples.hits) expect(Math.abs(delta)).toBeLessThan(3);
    expect(samples).toMatchObject({decodes:1,blocked:true,before:10,after:20,panned:true,silent:true});
    expect(samples.jump).toBeLessThan(.025);

    // Also exercise a real gesture and context, with teardown before the last hit.
    const live = await browser.newPage();
    await live.addInitScript(() => {
      const {start, stop} = AudioBufferSourceNode.prototype;
      globalThis.ends = [];
      globalThis.cancelled = 0;
      AudioBufferSourceNode.prototype.stop = function(time) {
        if (time===0) cancelled++;
        return stop.call(this,time);
      };
      AudioBufferSourceNode.prototype.start = function(...args) {
        ends.push(new Promise(done => this.addEventListener('ended', () => done())));
        if (ends.length===3) queueMicrotask(() => document.body.dispatchEvent(new Event('exact-retire')));
        return start.apply(this,args);
      };
    });
    await live.goto(server.url.href);
    await live.getByText('Hits').click();
    await live.waitForFunction(()=>ends.length===3, null, {timeout:5000});
    const ended = await live.evaluate(async () => {
      await Promise.all(ends);
      return cancelled;
    });
    expect(ended).toBe(3);
  } finally {
    await browser?.close();
    server?.stop(true);
    rmSync(app,{recursive:true,force:true});
  }
},30000);
