import assert from "node:assert/strict";
import test from "node:test";
import {implementation} from "./index.mjs";

const named = name => Object.assign(Error(name), {name});
const ramp = (first, length) => Float32Array.from({length}, (_, i) => first + i);

/** A page whose clock, microphone and audio device the test drives. */
function page({latency, refuse, loading} = {}) {
  const made = [], listeners = new Set();
  let now = 0;
  const host = {
    performance: {now: () => now},
    document: {
      hidden: false,
      addEventListener: (_, listener) => listeners.add(listener),
      removeEventListener: (_, listener) => listeners.delete(listener),
    },
    navigator: {mediaDevices: {async getUserMedia({audio}) {
      const mic = made.at(-1);
      mic.asked = audio;
      await loading;
      if (refuse) throw named(refuse);
      mic.track = {muted: false, stopped: false, stop() { this.stopped = true; }, getSettings: () => ({latency})};
      return {getTracks: () => [mic.track], getAudioTracks: () => [mic.track]};
    }}},
    AudioWorkletNode: class {
      port = {};
      constructor(audio) { audio.node = this; }
    },
    AudioContext: class {
      sampleRate = 48000;
      state = "running";
      audioWorklet = {addModule: async () => {}};
      constructor() { made.push(this); }
      turn(state) {
        this.state = state;
        this.onstatechange?.();
      }
      async resume() { this.turn("running"); }
      async suspend() { this.turn("suspended"); }
      async close() { this.state = "closed"; }
      createMediaStreamSource() { return {connect() {}}; }
    },
  };
  return {host, made, listeners, hear: (mic, samples, at) => {
    now = at;
    mic.node.port.onmessage({data: samples});
  }, show(shown) {
    host.document.hidden = !shown;
    for (const listener of listeners) listener();
  }};
}
function read(microphone, overlapMs = 0) {
  const {samples, ...rest} = microphone.readMicrophone({overlapMs});
  return {...rest, heard: [...new Float32Array(samples.buffer)]};
}
const near = (value, expected) => assert.ok(Math.abs(value - expected) < 1e-6, `${value} is not ${expected}`);

test("samples keep their time, however late a message or a read is", async () => {
  const {host, made, hear} = page({latency: 0.01});
  const microphone = implementation({}, host);
  const nothing = {heard: [], sampleRate: 0, clockMs: null, repeated: 0, missed: 0, state: "closed"};
  assert.deepEqual(read(microphone), nothing);
  assert.equal(await microphone.openMicrophone({echoCancellation: false}), "granted");
  const [mic] = made;
  assert.deepEqual(mic.asked,
    {echoCancellation: false, noiseSuppression: false, autoGainControl: false, channelCount: 1});
  assert.deepEqual(read(microphone, 50), {...nothing, sampleRate: 48000, state: "listening"});
  // Sample zero was rendered at 1,000 ms and heard 10 ms earlier. The first message is 7 ms late.
  hear(mic, ramp(0, 960), 1027);
  hear(mic, ramp(960, 960), 1040);
  const first = read(microphone);
  assert.deepEqual(first.heard, [...ramp(0, 1920)]);
  near(first.clockMs, 990);
  hear(mic, ramp(1920, 960), 1075);
  const second = read(microphone, 5);
  assert.deepEqual([second.repeated, second.heard], [240, [...ramp(1680, 1200)]]);
  near(second.clockMs, 1025);
  assert.deepEqual(read(microphone, 5), {...nothing, sampleRate: 48000, state: "listening"});

  // The app does not read for two and a half seconds.
  for (let i = 3; i < 128; i++) hear(mic, ramp(i * 960, 960), 1020 + i * 20);
  const late = read(microphone, 1000);
  assert.deepEqual([late.missed, late.repeated, late.heard.length], [24000, 0, 96000]);
  assert.deepEqual(late.heard.slice(0, 2), [26880, 26881]);
  assert.equal(late.heard.at(-1), 122879);
  near(late.clockMs, 1550);
  assert.equal(read(microphone).missed, 0);

  // The device stalls for 100 ms. Within two seconds the times are right again.
  for (let i = 128; i < 230; i++) hear(mic, ramp(i * 960, 960), 1120 + i * 20);
  near(read(microphone).clockMs, 990 + 100 + 130 * 20);
  for (const overlapMs of [-1, 1001, NaN]) assert.throws(() => microphone.readMicrophone({overlapMs}), RangeError);
});

test("a hidden page and a call pause the microphone, and nothing is joined across the pause", async () => {
  const {host, made, listeners, hear, show} = page();
  const microphone = implementation({}, host);
  await microphone.openMicrophone({echoCancellation: true});
  const [mic] = made;
  assert.deepEqual(mic.asked,
    {echoCancellation: true, noiseSuppression: true, autoGainControl: true, channelCount: 1});
  hear(mic, ramp(0, 960), 1020);
  show(false);
  assert.deepEqual([mic.state, read(microphone).state], ["suspended", "paused"]);
  assert.equal(mic.state, "suspended", "a read on a hidden page starts nothing");
  show(true);
  assert.equal(mic.state, "running");
  // This block began before the pause.
  hear(mic, ramp(960, 960), 5000);
  hear(mic, ramp(5000, 960), 5020);
  const back = read(microphone, 1000);
  assert.deepEqual([back.repeated, back.heard, back.state], [0, [...ramp(5000, 960)], "listening"]);
  near(back.clockMs, 5000);

  mic.track.muted = true;
  assert.equal(read(microphone).state, "paused");
  mic.track.muted = false;
  mic.turn("interrupted");
  assert.equal(read(microphone).state, "listening", "a read after the call resumes");

  // The microphone is unplugged.
  mic.track.onended();
  assert.equal(read(microphone).state, "closed");
  assert.deepEqual([mic.track.stopped, mic.state, listeners.size], [true, "closed", 0]);
});

test("a refusal and a missing microphone are answers", async () => {
  for (const [refuse, answer] of [["NotAllowedError", "denied"], ["SecurityError", "denied"],
    ["NotFoundError", "unavailable"], ["NotReadableError", "unavailable"], ["OverconstrainedError", "unavailable"]]) {
    const {host, made, listeners} = page({refuse});
    assert.equal(await implementation({}, host).openMicrophone({echoCancellation: false}), answer);
    assert.deepEqual([made[0].state, listeners.size], ["closed", 0]);
  }
  const {host} = page({refuse: "TypeError"});
  await assert.rejects(implementation({}, host).openMicrophone({echoCancellation: false}), /TypeError/);
  assert.equal(await implementation({}, {navigator: {}}).openMicrophone({echoCancellation: false}), "unavailable");
});

test("closing, cancelling and opening again release the microphone", async () => {
  for (const leave of [microphone => microphone.closeMicrophone(), microphone => microphone.destroy(),
                       (_, call) => call.abort()]) {
    let answer;
    const {host, made, listeners} = page({loading: new Promise(done => { answer = done; })});
    const microphone = implementation({}, host), call = new AbortController();
    const opening = microphone.openMicrophone({echoCancellation: false}, call);
    leave(microphone, call);
    answer();
    await assert.rejects(opening, /closed/);
    assert.deepEqual([made[0].track.stopped, made[0].state, listeners.size], [true, "closed", 0]);
    assert.equal(read(microphone).state, "closed");
  }
  const {host, made, listeners} = page();
  const microphone = implementation({}, host);
  await microphone.openMicrophone({echoCancellation: false});
  await microphone.openMicrophone({echoCancellation: true});
  assert.deepEqual(made.map(mic => mic.track.stopped), [true, false]);
  // The first track ends late.
  made[0].track.onended();
  assert.equal(read(microphone).state, "listening");
  microphone.destroy();
  assert.deepEqual([made[1].track.stopped, listeners.size], [true, 0]);
});

test("the audio thread joins its small blocks and hands them over whole", async () => {
  let Processor;
  const sent = [];
  Object.assign(globalThis, {
    AudioWorkletProcessor: class { port = {postMessage: (block, moved) => sent.push([block, moved])}; },
    registerProcessor: (name, type) => { Processor = type; },
  });
  try {
    await import("./index.mjs?audio-thread");
  } finally {
    delete globalThis.AudioWorkletProcessor;
    delete globalThis.registerProcessor;
  }
  const tap = new Processor();
  assert.ok(tap.process([[]]), "it stays alive before the first samples");
  for (let i = 0; i < 17; i++) assert.ok(tap.process([[ramp(i * 128, 128)]]));
  assert.deepEqual(sent.map(([block]) => [...block]), [0, 1024].map(first => [...ramp(first, 1024)]));
  assert.ok(sent.every(([block, moved]) => moved[0] === block.buffer));
});
