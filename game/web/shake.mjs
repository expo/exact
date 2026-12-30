/**
 * Recognizes one shake in a device's motion. The returned function takes each sample's
 * acceleration with gravity (m/s²) and its time (ms), and is true once for a shake however
 * many peaks it has. A shake is three swings, each against the last, over 150 ms or more:
 * a knock is shorter, and a step or a turn is weaker. Another shake counts after half a
 * second with no swing. `ExactShake.java` applies the same rule; both answer to
 * `tests/shake-samples.txt`.
 */
export function recognizer() {
  const SWING = 12, GAP = 500, SPAN = 150, SMOOTH = 250;
  let gravity, last, swing, first, at = -Infinity, swings = 0, done = false;
  return (x, y, z, now) => {
    const sample = [x, y, z];
    if (![...sample, now].every(Number.isFinite)) return false;
    const step = now - last;
    last = now;
    if (!(step >= 0 && step <= GAP)) { gravity = sample; at = -Infinity; swings = 0; done = false; return false; }
    gravity = gravity.map((g, i) => g + (sample[i] - g) * step / (SMOOTH + step));
    const moved = sample.map((v, i) => v - gravity[i]);
    if (now - at > GAP) { swings = 0; done = false; }
    if (Math.hypot(...moved) < SWING) return false;
    if (!swings) first = now;
    if (!swings || moved.reduce((sum, v, i) => sum + v * swing[i], 0) < 0) { swings++; swing = moved; }
    at = now;
    if (done || swings < 3 || now - first < SPAN) return false;
    return done = true;
  };
}

/** Reads the device's motion only while a binding wants a shake and the page is in front. The page's build writes this function into its host. */
export function watch(recognizer, send, signal, active, win = window, doc = document) {
  let wanted = false, reading = false, front = doc.hasFocus(), shaken;
  const sampled = e => { const a = e.accelerationIncludingGravity; if (shaken(a?.x, a?.y, a?.z, e.timeStamp)) send(e); };
  const update = () => {
    const next = wanted && front && !signal.aborted && active();
    if (next === reading) return;
    reading = next;
    shaken = recognizer();
    win[next ? 'addEventListener' : 'removeEventListener']('devicemotion', sampled);
  };
  for (const [name, on] of [['focus', true], ['blur', false]]) win.addEventListener(name, () => { front = on; update(); }, { signal });
  doc.addEventListener('visibilitychange', update, { signal });
  signal.addEventListener('abort', update);
  /** Whether a sample arrives, wanted or not: a browser with no sensor sends an empty one, or none. An abort counts as an empty one. */
  const sampling = () => new Promise(resolve => {
    const found = e => { clearTimeout(timer); win.removeEventListener('devicemotion', found); signal.removeEventListener('abort', found); const a = e?.accelerationIncludingGravity; resolve([a?.x, a?.y, a?.z].every(Number.isFinite)); };
    const timer = setTimeout(found, 1000);
    win.addEventListener('devicemotion', found);
    signal.addEventListener('abort', found);
  });
  const open = () => { if (signal.aborted) throw Error('session closed; fix: open a new game'); };
  return {
    update, sampling,
    want(value) { wanted = !!value; update(); },
    async allow() {
      open();
      const Motion = win.DeviceMotionEvent;
      let refusal = 'unavailable';
      if (!win.isSecureContext || !Motion) return 'unavailable';
      if (Motion.requestPermission) {
        const answer = await Motion.requestPermission().catch(error => { throw Error(`motion permission was not asked (${error.message}); fix: call allowShake() first thing in a button's click handler`); });
        if (answer === 'denied') return answer;
        refusal = answer === 'granted' ? refusal : 'denied'; // A question put away unanswered.
      }
      open();
      const sampled = await sampling();
      open();
      return sampled ? 'granted' : refusal;
    },
  };
}
