// A video with a list of cuts. The tree has one box, which answers as a player does, in seconds of
// the file. In its shadow, `video` elements of the same file take turns: before a cut ends, the
// element of the next one already runs under it without sound, so that both reach the join together.
// Where that element is not ready in time, the one that shows seeks, as for `startTime`.
function mediaCutList(text) {
  let last = 0;
  const cuts = String(text).split(',').map(pair => pair.split(':').map(time => time.trim() ? Number(time) : NaN));
  return cuts.every(([start, end, more]) => {
    const good = more === undefined && start >= last && end > start && end < Infinity;
    last = end;
    return good;
  }) && cuts;
}

// The cut of a time. One in a gap belongs to the next cut, and one past the end to the last.
function mediaCutAt(st, time) {
  const at = st.cuts.findIndex(cut => time < cut[1]);
  return at < 0 ? st.cuts.length - 1 : at;
}

function mediaCut(st, at) {
  st.at = at;
  [st.part, st.next] = [st.cuts[at], st.cuts[at + 1]];
}

// The player stands still until it has a list for its file.
function mediaNoCuts(st) {
  st.cuts = st.part = st.next = st.seek = undefined;
  st.over = 0;
}

function mediaCuts(el, st, props, srcChanged) {
  const { player } = st;
  player.dress(srcChanged);
  if (props.cuts === st.list && !srcChanged) return;
  st.list = props.cuts;
  // The cuts of another file say nothing about this one.
  if (srcChanged) mediaNoCuts(st);
  const list = mediaCutList(st.list), cuts = list && player.fit(list);
  if (!list) mediaInvalid(el, 'cuts', st.list);
  if (!cuts) return;
  const fresh = !st.cuts, time = fresh ? cuts[0][0] : el.currentTime;
  st.cuts = cuts;
  // A new list keeps the place, also where the old one had ended. A move past the end starts nothing.
  const goesOn = st.over && !fresh && (props.paused === undefined ? player.ran() : !props.paused && !st.paused) && time < cuts.at(-1)[1];
  mediaCut(st, mediaCutAt(st, time));
  if (fresh && el.autoplay && props.paused === undefined) el.play().catch(() => {});
  if (fresh || st.over || time < st.part[0] || time >= st.part[1]) {
    st.over = 0;
    st.seek = st.own = time;
    if (el.readyState) st.onMeta();
  }
  if (goesOn) mediaPlay(el, st);
  player.plan();
}

function mediaTurns(el, st) {
  const player = new EventTarget(), stage = document.createElement('div'), waiting = new Map();
  const types = ['play', 'playing', 'pause', 'ended', 'timeupdate', 'durationchange', 'loadedmetadata', 'emptied', 'seeking', 'seeked', 'error', 'ratechange', 'canplay', 'waiting', 'volumechange'];
  // What the box said since it last started, waited or moved.
  const told = new Set();
  // The seconds that the next element runs before its cut.
  const lead = 0.5;
  let now, look, timer, tick, hushed, alone;
  let muted = el.hasAttribute('muted'), volume = 1, rate = 1, pitch = true, heard = String([muted, volume]);
  stage.style.cssText = 'display:grid;isolation:isolate;width:100%;height:100%;object-fit:inherit;object-position:inherit';
  el.attachShadow({ mode: 'open' }).append(stage);

  const dress = video => {
    for (const name of ['src', 'crossorigin', 'poster', 'aria-label', 'disableremoteplayback']) {
      const value = el.getAttribute(name);
      if (value === video.getAttribute(name)) continue;
      if (value === null) video.removeAttribute(name);
      else video.setAttribute(name, value);
    }
  };
  const make = () => {
    const video = document.createElement('video');
    video.style.cssText = 'grid-area:1/1;width:100%;height:100%;min-width:0;min-height:0;object-fit:inherit;object-position:inherit';
    video.playsInline = video.disablePictureInPicture = true;
    video.preservesPitch = pitch;
    video.preload = el.getAttribute('preload') ?? 'auto';
    for (const type of types) video.addEventListener(type, () => {
      if (video === now) player.dispatchEvent(new Event(type));
      else if (type === 'seeked') plan();
    });
    const frame = (time, data) => {
      if (st.retired) return;
      // The browser picks a picture for the moment when the screen will show it, ahead of the clock.
      // Firefox can name one that is much further ahead.
      const skew = data.mediaTime - video.currentTime;
      if (skew < 0.05) video.skew = Math.max(skew, (video.skew ?? 0) - 0.001);
      if (video === now) look(time, data);
      video.requestVideoFrameCallback(frame);
    };
    video.requestVideoFrameCallback?.(frame);
    stage.append(video);
    return video;
  };
  const show = video => {
    now = video;
    video.style.opacity = video.style.zIndex = 1;
    video.ariaHidden = null;
    video.volume = volume;
    // A new file starts at the default speed.
    video.defaultPlaybackRate = video.playbackRate = rate;
  };
  const free = video => {
    video.pause();
    video.style.opacity = video.style.zIndex = 0;
    video.ariaHidden = 'true';
    video.muted = true;
    waiting.delete(video.start);
    video.start = video.aim = undefined;
  };
  const freeAll = () => {
    for (const video of [...waiting.values()]) free(video);
  };
  const ready = video => video && !video.paused && !video.seeking && video.readyState > 2;

  // Prepares the elements of the cuts that come soon and starts each one in time.
  const plan = () => {
    clearTimeout(timer);
    cancelAnimationFrame(tick);
    if (alone || st.retired || !st.cuts || st.over || now.seeking || !now.readyState) return;
    // The seconds of the file until the cut starts.
    let ahead = st.part[1] - now.currentTime;
    const soon = new Map();
    for (let at = st.at + 1; at < st.cuts.length && soon.size < 3 && (!soon.size || ahead < 1.5); at++) {
      const [start, end] = st.cuts[at];
      if (start - st.cuts[at - 1][1] > 0.001) soon.set(start, ahead);
      ahead += end - start;
    }
    for (const [start, video] of [...waiting]) if (!soon.has(start)) free(video);
    for (const [start, ahead] of soon) {
      let video = waiting.get(start);
      if (!video) {
        video = [...stage.children].find(video => video !== now && video.start === undefined) ?? make();
        free(video);
        dress(video);
        video.start = start;
        waiting.set(start, video);
      }
      if (!video.readyState || video.seeking) continue;
      const late = start - video.currentTime - ahead;
      if (video.aim === undefined || !video.paused && Math.abs(late) > 0.1 * rate) {
        video.pause();
        video.currentTime = video.aim = Math.max(0, start - Math.min(lead * rate, Math.max(0, ahead)));
        continue;
      }
      if (now.paused) video.pause();
      else if (video.paused && video.readyState > 2 && late > -0.03 * rate) {
        // It runs under the one that shows. Chromium draws a video that was transparent, or under an
        // opaque one, a picture too late and then an old one.
        video.style.opacity = 1;
        now.style.opacity = 0.999;
        video.play().catch(() => {});
      }
      // It comes two pictures of the screen early, because it shows that much later.
      const wrong = late / rate + 0.038, speed = rate * (video.paused || Math.abs(wrong) < 0.004 ? 1 : 1 + Math.max(-0.25, Math.min(0.25, wrong * 5)));
      if (video.playbackRate !== speed) video.playbackRate = speed;
    }
    if (now.paused || !st.next) return;
    const left = (st.part[1] - now.currentTime) / rate - lead;
    if (left < 0) tick = requestAnimationFrame(join);
    else timer = setTimeout(plan, left * 1000);
  };
  const join = () => {
    if (st.retired || !st.next || now.paused || now.seeking) return;
    const video = waiting.get(st.next[0]);
    // The new picture shows on the screen after the next one.
    if (!ready(video) || (st.part[1] - now.currentTime - (now.skew ?? 0)) / rate > 0.018) return plan();
    video.muted = muted;
    // A browser that gives no sound to an element that nobody touched pauses it.
    if (video.paused) {
      alone = true;
      return freeAll();
    }
    const old = now;
    waiting.delete(video.start);
    show(video);
    free(old);
    mediaCut(st, st.at + 1);
    player.dispatchEvent(new Event('ended'));
    plan();
  };

  show(make());
  // The file comes before the settings, because a load cancels the events that wait.
  dress(now);
  now.muted = muted;
  if (now.requestVideoFrameCallback) player.requestVideoFrameCallback = run => { look = run; };
  player.plan = plan;
  player.dress = srcChanged => {
    if (srcChanged) freeAll();
    for (const video of [now, ...waiting.values()]) dress(video);
  };
  // Whether the list ended because it had played.
  player.ran = () => told.has('ended');
  // Whether the next element takes over at the end of this cut. A hidden or busy page draws too
  // late, so a time after the end calls it at once.
  player.turns = time => {
    if (!st.next || !ready(waiting.get(st.next[0]))) return false;
    if (time >= st.part[1]) join();
    return !alone;
  };
  // The cuts that the file has, if any. It can be shorter than the list says.
  player.fit = cuts => {
    if (!(cuts.at(-1)[1] > now.duration + 0.1)) return cuts;
    mediaInvalid(el, 'cuts', st.list);
    cuts = cuts.filter(cut => cut[0] < now.duration);
    return cuts.length && cuts;
  };

  const facade = {
    muted: { get: () => muted, set: value => { muted = now.muted = value; } },
    volume: { get: () => volume, set: value => { now.volume = volume = value; } },
    playbackRate: { get: () => rate, set: value => { now.defaultPlaybackRate = now.playbackRate = rate = value; } },
    preservesPitch: { get: () => pitch, set: value => { pitch = value; for (const video of stage.children) video.preservesPitch = value; } },
    autoplay: { get: () => el.hasAttribute('autoplay') },
    play: { value: () => { if (st.cuts) return now.play(); } },
    pause: { value: () => now.pause() },
    load: {
      value: () => {
        freeAll();
        for (const video of stage.children) {
          if (!el.hasAttribute('src')) video.removeAttribute('src');
          video.load();
        }
      },
    },
  };
  for (const name of ['paused', 'ended', 'duration', 'readyState', 'seeking', 'error']) facade[name] = { get: () => now[name] };
  Object.defineProperties(player, facade);
  Object.defineProperties(el, facade);
  // Only a move that the app or a person asks for sends `seeking` and `seeked`.
  const move = (time, hush) => {
    hushed = hush;
    for (const video of waiting.values()) video.aim = undefined;
    now.currentTime = time;
  };
  Object.defineProperty(player, 'currentTime', { get: () => now.currentTime, set: time => move(time, true) });
  Object.defineProperty(el, 'currentTime', {
    get: () => {
      const time = now.currentTime, [start, end] = st.part ?? [0, Infinity];
      return st.over ? end : Math.min(end, Math.max(start, time));
    },
    set: time => {
      move(time, st.hush);
      st.hush = false;
    },
  });
  mediaWatch(player, st);
  for (const type of types) player.addEventListener(type, () => {
    if (type === 'loadedmetadata' && st.cuts) {
      const cuts = player.fit(st.cuts);
      if (cuts) {
        st.cuts = cuts;
        mediaCut(st, mediaCutAt(st, st.part[0]));
      } else {
        mediaNoCuts(st);
        now.pause();
        mediaSyncPlayback(el, st);
      }
    }
    if (type === 'ended' && st.cuts) {
      const last = new Event('timeupdate');
      last._media = { currentTime: st.over || now.ended ? st.part[1] : st.cuts[st.at - 1][1] };
      el.dispatchEvent(last);
    }
    let quiet = hushed && ['seeking', 'seeked', 'waiting'].includes(type);
    if (type === 'seeked' || type === 'emptied') hushed = false;
    if (!quiet && ['play', 'seeking', 'waiting', 'emptied'].includes(type)) told.clear();
    // The browser says these again after each move, and an element that takes over can still say them.
    if (['playing', 'canplay'].includes(type)) quiet = told.has(type);
    // A join gives an element its sound.
    if (type === 'volumechange') quiet = heard === (heard = String([muted, volume]));
    told.add(type);
    if (!quiet) el.dispatchEvent(new Event(type));
    if (['play', 'pause', 'seeked', 'timeupdate', 'ratechange'].includes(type)) plan();
  });
  return player;
}
