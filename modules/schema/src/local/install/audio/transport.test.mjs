import assert from "node:assert/strict";
import test from "node:test";
import {implementation} from "./index.mjs";

test("a take has one frame origin and only its owner can stop it", async () => {
  let source, frames, audio;
  class AudioContext {
    currentTime = 3;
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
  const player = implementation({}, {AudioContext});
  const cue = {atMs: 1.25, gain: 0.5, sample: 0};
  const args = {durationMs: 100, samples: ["AEAAwA=="], cues: [
    cue, {...cue, atMs: 0}, {...cue, gain: 1},
  ]};
  const other = implementation({}, {AudioContext});
  const take = await player.scheduleSounds(args);
  assert.deepEqual(other.transportTime(), {take: 0, timeMs: 0});
  assert.deepEqual([frames[0], frames[59], frames[60], frames[61]], [0.25, 0, 0.75, -0.75]);
  const first = source;
  for (const bad of [{atMs: 100}, {atMs: 99.999}, {atMs: -1}, {sample: 1}, {gain: NaN}])
    await assert.rejects(player.scheduleSounds({...args, cues: [{...cue, ...bad}]}));
  await assert.rejects(player.scheduleSounds({...args, samples: ["AA=="]}));
  assert.equal(first.stopped, undefined);
  audio.currentTime = first.startAt + 0.0625;
  assert.deepEqual(player.transportTime(), {take, timeMs: 62.5});
  const abortStart = async () => {
    const controller = new AbortController();
    const start = player.scheduleSounds(args, controller);
    controller.abort();
    await assert.rejects(start, /cancelled/);
  };
  await abortStart();
  assert.deepEqual(player.transportTime(), {take, timeMs: 62.5});
  first.onended();
  assert.ok(audio.closed, "aborted replacement kept the context open");
  await abortStart();
  assert.ok(audio.closed);
  assert.deepEqual(player.transportTime(), {take, timeMs: 100});

  const replacement = await player.scheduleSounds(args);
  const previous = source;
  const next = await player.scheduleSounds(args);
  assert.notEqual(next, replacement);
  assert.ok(previous.stopped);
  previous.onended();
  assert.deepEqual(player.transportTime(), {take: next, timeMs: 0});
  source.onended();
  assert.deepEqual(player.transportTime(), {take: next, timeMs: 100});
  const pending = player.scheduleSounds(args);
  player.stopTransport();
  await assert.rejects(pending);
  assert.deepEqual(player.transportTime(), {take: 0, timeMs: 0});
  await player.scheduleSounds(args);
  const replacing = player.scheduleSounds(args);
  player.destroy();
  await assert.rejects(replacing);
  assert.ok(audio.closed && source.stopped);
});
