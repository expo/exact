import assert from "node:assert/strict";
import test from "node:test";
import {implementation} from "./index.mjs";

test("a take has one frame origin and only its owner can stop it", async () => {
  let source, frames, audio;
  class AudioContext {
    currentTime = 3;
    stamp = {contextTime: 0, performanceTime: 0};
    getOutputTimestamp() { return this.stamp; }
    async resume() { audio = this; }
    close() { this.closed = true; }
    createBuffer(channels, count, rate) {
      assert.deepEqual([channels, count, rate], [1, 4800, 48000]);
      frames = new Float32Array(count);
      return {getChannelData: () => frames};
    }
    createBufferSource() {
      return source = {connect() {}, start(t) { this.startAt = t; }, stop() { this.stopped = true; }};
    }
  }
  const player = implementation({}, {AudioContext, performance: {now: () => 8923.25}});
  const cue = {atMs: 1.25, gain: 0.5, sample: 0};
  const half = {sample: 1, atMs: 1 / 96, gain: 0.2};
  const args = {durationMs: 100, samples: ["AEAAwA==", "yTI=", "AEA="], cues: [
    half, {...half, gain: 0.1},
    cue, {...cue, sample: 2, atMs: 0}, {...cue, gain: 1},
  ]};
  const other = implementation({}, {AudioContext, performance: {now: () => 8923.25}});
  const take = await player.scheduleSounds(args);
  assert.deepEqual(other.transportTime(), {clockMs: 8923.25, take: 0, timeMs: 0, startClockMs: null});
  assert.deepEqual([frames[0], frames[59], frames[60], frames[61]], [0.25, 0, 0.75, -0.75]);
  assert.equal(frames[1], Math.fround(0.119027704));
  const first = source;
  for (const bad of [{atMs: 100}, {atMs: 99.999}, {atMs: -1}, {sample: 3},
                     {atMs: NaN}, {sample: Number.MAX_SAFE_INTEGER}, {gain: NaN}])
    await assert.rejects(player.scheduleSounds({...args, cues: [{...cue, ...bad}]}));
  await assert.rejects(player.scheduleSounds({...args, samples: ["AA=="]}));
  assert.equal(first.stopped, undefined);
  audio.currentTime = first.startAt + 0.0625;
  assert.deepEqual(player.transportTime(), {clockMs: 8923.25, take, timeMs: 62.5, startClockMs: null});
  // A browser can have no time for the output yet.
  for (const performanceTime of [undefined, NaN, 0, Infinity]) {
    audio.stamp = {contextTime: first.startAt + 0.0425, performanceTime};
    assert.equal(player.transportTime().startClockMs, null);
  }
  // The frame that is at the output now was rendered 20 ms ago.
  audio.stamp = {contextTime: first.startAt + 0.0425, performanceTime: 6842.5};
  assert.ok(Math.abs(player.transportTime().startClockMs - 6800) < 1e-6);
  // Playback stalls for 200 ms.
  audio.stamp = {contextTime: first.startAt + 0.0425, performanceTime: 7042.5};
  const {startClockMs} = player.transportTime();
  assert.ok(Math.abs(startClockMs - 7000) < 1e-6, `started at ${startClockMs}`);
  const abortStart = async () => {
    const controller = new AbortController();
    const start = player.scheduleSounds(args, controller);
    controller.abort();
    await assert.rejects(start, /cancelled/);
  };
  await abortStart();
  assert.deepEqual(player.transportTime(), {clockMs: 8923.25, take, timeMs: 62.5, startClockMs});
  first.onended();
  assert.ok(audio.closed, "aborted replacement kept the context open");
  await abortStart();
  assert.ok(audio.closed);
  assert.deepEqual(player.transportTime(), {clockMs: 8923.25, take, timeMs: 100, startClockMs});

  // The app first asks after the end.
  const unread = await player.scheduleSounds(args);
  audio.stamp = {contextTime: source.startAt + 0.1, performanceTime: 8100};
  source.onended();
  const late = player.transportTime();
  assert.ok(late.take === unread && Math.abs(late.startClockMs - 8000) < 1e-6, `started at ${late.startClockMs}`);

  const replacement = await player.scheduleSounds(args);
  const previous = source;
  const next = await player.scheduleSounds(args);
  assert.notEqual(next, replacement);
  assert.ok(previous.stopped);
  previous.onended();
  // The output still plays what came before the first frame.
  audio.stamp = {contextTime: source.startAt - 0.01, performanceTime: 8000};
  assert.deepEqual(player.transportTime(), {clockMs: 8923.25, take: next, timeMs: 0, startClockMs: null});
  source.onended();
  assert.deepEqual(player.transportTime(), {clockMs: 8923.25, take: next, timeMs: 100, startClockMs: null});
  const pending = player.scheduleSounds(args);
  player.stopTransport();
  await assert.rejects(pending);
  assert.deepEqual(player.transportTime(), {clockMs: 8923.25, take: 0, timeMs: 0, startClockMs: null});
  await player.scheduleSounds(args);
  const replacing = player.scheduleSounds(args);
  player.destroy();
  await assert.rejects(replacing);
  assert.ok(audio.closed && source.stopped);
});

test("only a successful start supersedes another pending resume", async () => {
  const resumes = [];
  let audio;
  class AudioContext {
    currentTime = 0;
    resume() {
      audio = this;
      return new Promise(resolve => resumes.push(resolve));
    }
    close() { this.closed = true; }
    createBufferSource() {
      assert.ok(!this.closed);
      return {connect() {}, start() {}, stop() {}};
    }
    createBuffer() { return {getChannelData: () => new Float32Array(48)}; }
  }
  const player = implementation({}, {AudioContext, performance: {now: () => 8923.25}});
  const args = {durationMs: 1, samples: ["AAA="], cues: [{sample: 0, atMs: 0, gain: 1}]};
  const first = player.scheduleSounds(args);
  const cancel = new AbortController();
  const second = player.scheduleSounds(args, cancel);
  cancel.abort();
  resumes[1]();
  await assert.rejects(second, /cancelled/);
  resumes[0]();
  assert.equal(await first, 1);

  const stale = player.scheduleSounds(args);
  player.stopTransport();
  const fresh = player.scheduleSounds(args);
  resumes[2]();
  await assert.rejects(stale, /cancelled/);
  resumes[3]();
  const take = await fresh;
  assert.deepEqual(player.transportTime(), {clockMs: 8923.25, take, timeMs: 0, startClockMs: null});
  player.stopTransport();

  const controller = new AbortController();
  const waiting = player.scheduleSounds(args, controller);
  controller.abort();
  assert.ok(audio.closed, "the last abort must release a suspended context");
  resumes[4]();
  await assert.rejects(waiting, /cancelled/);
});

test("a loop keeps its first output timestamp across passes", async () => {
  let audio, source, frames;
  class AudioContext {
    currentTime = 0;
    async resume() { audio = this; }
    close() {}
    createBufferSource() {
      return source = {connect() {}, start(t) { this.startAt = t; }, stop() { this.stopped = true; }};
    }
    createBuffer(_, count) {
      frames = new Float32Array(count);
      return {getChannelData: () => frames};
    }
    getOutputTimestamp() { return {contextTime: this.currentTime, performanceTime: this.now}; }
  }
  const player = implementation({}, {AudioContext, performance: {now: () => audio.now}});
  const args = {durationMs: 100, samples: ["AEA="], cues: [{sample: 0, atMs: 0, gain: 1}]};
  const take = await player.loopSounds(args);
  assert.ok(source.loop && frames.length === 4800 && frames[0] === 0.5);
  audio.currentTime = source.startAt;
  audio.now = 1000;
  assert.deepEqual(player.transportTime(), {clockMs: 1000, take, timeMs: 0, startClockMs: 1000});
  audio.currentTime += 0.25;
  audio.now = 1251;
  assert.deepEqual(player.transportTime(), {clockMs: 1251, take, timeMs: 250, startClockMs: 1000});
  await assert.rejects(player.scheduleSounds({...args, durationMs: 60001}));
  assert.ok(!source.stopped);
  player.stopTransport();
  assert.ok(source.stopped);
  assert.deepEqual(player.transportTime(), {clockMs: 1251, take: 0, timeMs: 0, startClockMs: null});
  await player.scheduleSounds({...args, durationMs: 60000});
  assert.equal(frames.length, 2880000);
  assert.ok(!source.loop);
  player.destroy();
});
