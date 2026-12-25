// One output per document. Mounts share decoded files but own their voices.
const soundCommand = (() => {
  const files = new Map(SOUND_FILES);
  r._exactClockOrigin ??= globalThis.exactClock?.now() ?? performance.now();
  const output = document._exactSounds ??= {buffers:new Map()};
  const voices = r._exactVoices ??= new Set();
  const drop = why => console.warn('Sound dropped', why);
  let prepared = false;
  function prepare(event) {
    if (events.signal.aborted || !r.isConnected || !globalThis.AudioContext) return;
    const ctx = output.ctx ??= new AudioContext();
    if (event?.isTrusted) {
      if (event.type === 'pointerdown' || event.type === 'keydown') {
        output.cancel?.();
        output.cancel = null;
      }
      output.activated = true;
      if (ctx.state !== 'running' && navigator.userActivation?.isActive !== false && !output.cancel) {
        // A trusted click can run before resume resolves. Never replay it on a later press.
        let cancel;
        const blocked = new Promise(done => { cancel = () => done(false); });
        output.cancel = cancel;
        output.unlock = Promise.race([ctx.resume().then(() => true, () => false), blocked])
          .finally(() => { if (output.cancel === cancel) output.cancel = null; });
      }
    }
    if (prepared) return;
    prepared = true;
    for (const [url] of files.values()) {
      if (output.buffers.has(url)) continue;
      const decoded = fetch(url).then(response => response.arrayBuffer())
        .then(bytes => ctx.decodeAudioData(bytes))
        .then(data => { output.buffers.set(url,data); return data; }).catch(drop);
      output.buffers.set(url, decoded);
    }
  }
  const events = new AbortController();
  for (const name of ['pointerdown','pointerup','keydown','click'])
    document.addEventListener(name, prepare, {capture:true, signal:events.signal});
  requestAnimationFrame(() => (globalThis.requestIdleCallback ?? setTimeout)(() => prepare()));
  function stop(v, time) {
    v.cut = time;
    v.source?.stop(time);
    if (time <= output.ctx.currentTime || time <= v.start) voices.delete(v);
  }
  function retire() {
    for (const v of voices) stop(v, 0);
    events.abort();
    observer.disconnect();
  }
  const observer = new MutationObserver(() => { if (!r.isConnected) retire(); });
  observer.observe(document, {subtree:true, childList:true});
  r.addEventListener('exact-retire', retire, {signal:events.signal});
  addEventListener('pagehide', e => { if (!e.persisted) retire(); }, {signal:events.signal});

  function change(param, value, now, ramp) {
    if (value == null) return;
    const current = param.value;
    if (param.cancelAndHoldAtTime) param.cancelAndHoldAtTime(now);
    else param.cancelScheduledValues(now);
    param.setValueAtTime(current, now);
    if (ramp) param.linearRampToValueAtTime(value, now+ramp);
    else param.setValueAtTime(value, now);
  }
  function remaining(v, t) {
    const elapsed = t-v.anchor, linear = Math.min(elapsed,v.ramp);
    return v.left - elapsed*v.rate - linear*(v.from-v.rate)*(1-linear/(v.ramp||1)/2);
  }
  function active(v, t) {
    return v.start <= t && t < v.cut && remaining(v,t) > 0;
  }
  function checkWaiting(now) {
    if (voices.size <= 32) return;
    const scheduled = [...voices].sort((a,b) => a.start-b.start);
    for (const [i,v] of scheduled.entries()) {
      if (v.start<=now) continue;
      let count = 0;
      for (let j=0; j<i; j++) {
        if (active(scheduled[j],v.start) && ++count===32) {
          stop(v,now);
          drop('32 voices sounding');
          break;
        }
      }
    }
  }
  function full(v) {
    for (const t of [v.start, ...Array.from(voices, w => w.start)]) {
      if (!active(v,t)) continue;
      let count = 0;
      for (const w of voices)
        if ((!v.group || w.group !== v.group) && active(w,t) && ++count >= 32) return true;
    }
    return false;
  }
  function play([src,at,gain,group,rate,pan], ctx, now) {
    if (events.signal.aborted) return;
    const [url, length] = files.get(src) ?? [];
    if (!url) return drop('Declare '+src+' with sound');
    if (!output.activated || !ctx) return drop('Audio is blocked');
    if (at != null && !Number.isFinite(at)) return drop('Invalid at');
    let start = now;
    if (at != null) {
      const stamp = ctx.getOutputTimestamp?.();
      const target = at+r._exactClockOrigin;
      start = Math.max(now, stamp?.performanceTime
        ? stamp.contextTime+(target-stamp.performanceTime)/1000
        : now+(target-performance.now())/1000);
    }
    let buffer = output.buffers.get(url);
    if (ctx.state !== 'running') {
      if (!output.cancel) return drop('Audio is blocked');
      const decoded = buffer;
      buffer = output.unlock.then(allowed => {
        if (allowed && ctx.state === 'running') return decoded;
        drop('Audio is blocked');
      });
    }
    if (!buffer) return drop('Audio is not ready');
    const v = {start,group,cut:Infinity,anchor:start,left:length,
      rate:rate??1,from:rate??1,ramp:0};
    if (start>now && [...voices].filter(w=>w.start>now).length>=256) return drop('256 voices waiting');
    if (group) for (const w of voices)
      if (w.group===group && w.start>start) v.cut=Math.min(v.cut,w.start);
    if (full(v)) return drop('32 voices sounding');
    if (group) for (const w of voices)
      if (w.group===group && w.start<=start && w.cut>start) stop(w,start);
    voices.add(v);
    function begin(data) {
      if (!voices.has(v) || !data || ctx.state!=='running') return voices.delete(v);
      const source = v.source = ctx.createBufferSource();
      source.buffer = data;
      const level = ctx.createGain(), stereo = ctx.createStereoPanner();
      source.connect(level).connect(stereo).connect(ctx.destination);
      source.onended = () => voices.delete(v);
      level.gain.value = v.gain ?? gain ?? 1;
      stereo.pan.value = v.pan ?? pan ?? 0;
      source.playbackRate.value = v.rate;
      v.params = [level.gain, source.playbackRate, stereo.pan];
      source.start(start);
      if (v.cut<Infinity) source.stop(v.cut);
    }
    if (buffer.then) buffer.then(begin);
    else begin(buffer);
  }
  const clamp = (x,lo,hi) => x == null ? null : Math.max(lo,Math.min(hi,x));
  function command([name,...args]) {
    const ctx = output.ctx, now = ctx?.currentTime;
    if (name==='playSounds') {
      for (const hit of args[0]) command(['playSound',...hit]);
      return;
    }
    const playing = name==='playSound';
    const [group,gain,rate,pan,ramp=20] = playing ? [args[3],args[2],args[4],args[5]] : args;
    if ([gain,rate,pan,ramp].some(x=>x!=null&&!Number.isFinite(x))) return drop('Nonfinite parameter');
    const values = [clamp(gain,0,1),clamp(rate,.25,4),clamp(pan,-1,1)];
    if (playing) return play([args[0],args[1],values[0],group,values[1],values[2]],ctx,now);
    for (const v of voices) {
      if (group!=null && v.group!==group) continue;
      if (name==='stopSounds') { stop(v,now); continue; }
      const duration = v.start>now ? 0 : Math.max(0,ramp??20)/1000;
      v.params?.forEach((p,i)=>change(p,values[i],now,duration));
      if (gain!=null) v.gain=values[0];
      if (pan!=null) v.pan=values[2];
      if (rate!=null) {
        const t = Math.max(v.start,now);
        v.left = remaining(v,t);
        v.from = v.ramp ? v.from+(v.rate-v.from)*Math.min(1,(t-v.anchor)/v.ramp) : v.rate;
        v.anchor=t;
        v.rate=values[1];
        v.ramp=duration;
      }
    }
    if (rate!=null) checkWaiting(now);
  }
  return command;
})();
