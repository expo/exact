import assert from "node:assert/strict";
import test from "node:test";
import {implementation} from "./index.mjs";

async function readAlong(seed) {
  let current;
  let cancels = 0;
  const reader = implementation({}, {
    SpeechSynthesisUtterance: class { constructor(text) { this.text = text; } },
    speechSynthesis: {
      speak(u) { current = u; },
      cancel() { cancels++; current.onerror({error: "interrupted"}); },
    },
  });
  reader.cancelSpeech();
  assert.equal(cancels, 0);
  const stream = reader.speechSynthesisState();
  const take = async () => (await stream.next()).value;
  const idle = {utterance: "", charIndex: 0, charLength: 0};
  assert.deepEqual(await take(), idle);
  const tea = reader.speak({text: "🍵を飲む", lang: "ja-JP"});
  const first = current;
  first.onstart();
  assert.equal(first.lang, "ja-JP");
  first.onboundary({charIndex: seed === "code point offset" ? 1 : 2, charLength: 1});
  const mark = await take();
  assert.equal(mark.utterance, tea.id);
  assert.equal(first.text.slice(mark.charIndex, mark.charIndex + mark.charLength), "を");

  first.onboundary({charIndex: 4, charLength: 1});
  assert.deepEqual(await take(), {utterance: tea.id, charIndex: 4, charLength: 1});

  const next = reader.speak({text: "本を読む", lang: "ja-JP"});
  current.onstart();
  assert.notEqual(next.id, tea.id);
  assert.deepEqual(await take(), {...idle, utterance: next.id});
  current.onboundary({charIndex: 0, charLength: 1});
  first.onboundary({charIndex: 3, charLength: 1});
  if (seed === "wrong completion") first.onend = current.onend;
  first.onend();
  first.onerror();
  current.onboundary({charIndex: 3, charLength: 2});
  current.onboundary({charIndex: 2, charLength: 0});
  assert.deepEqual(await take(), {utterance: next.id, charIndex: 0, charLength: 1});
  current.onend();
  current.onboundary({charIndex: 1, charLength: 1});
  assert.deepEqual(await take(), idle);

  reader.cancelSpeech();
  assert.equal(cancels, 1);
  reader.speak({text: "🍵", lang: "ja-JP"});
  current.onstart();
  current.onboundary({charIndex: 0, charLength: 1});
  assert.equal((await take()).charLength, 0);
  reader.cancelSpeech();
  assert.equal(cancels, 2);
  current.onboundary({charIndex: 0, charLength: 2});
  assert.deepEqual(await take(), idle);
  const pending = stream.next();
  reader.destroy();
  assert.equal((await pending).done, true);
}

test("only the speaking utterance can move or clear a UTF-16 mark", async () => {
  await readAlong();
  await assert.rejects(readAlong("code point offset"), {code: "ERR_ASSERTION"});
  await assert.rejects(readAlong("wrong completion"), {code: "ERR_ASSERTION"});
});

async function endEach(seed) {
  const spoken = [];
  const reader = implementation({}, {
    SpeechSynthesisUtterance: class { constructor(text) { this.text = text; this.rate = 1; } },
    speechSynthesis: {
      speak(u) {
        if (u.text === "refused") throw Error("no voice");
        spoken.push(u);
      },
      cancel() {},
    },
  });
  const say = rate => ({...reader.speak({text: "明日は雨です", lang: "ja-JP", rate}), u: spoken.at(-1)});
  const end = ({id}) => reader.speechSynthesisEnd({utterance: id});

  const first = say(0.6);
  assert.equal(first.u.rate, 0.6);
  if (seed !== "no start") first.u.onstart();
  const replaced = end(first);
  const second = say(null);
  assert.equal(second.u.rate, 1);
  assert.deepEqual(await replaced, {utterance: first.id, error: "interrupted"});
  (seed === "late end" ? second : first).u.onerror({error: "interrupted"});
  first.u.onend();
  const both = Promise.all([end(second), end(second)]);
  second.u.onstart();
  second.u.onend();
  second.u.onerror({error: "synthesis-failed"});
  const finished = {utterance: second.id, error: null};
  assert.deepEqual(await both, [finished, finished]);
  assert.deepEqual(await end(second), finished);
  assert.deepEqual(await end(first), {utterance: first.id, error: "interrupted"});

  const failed = say(1);
  failed.u.onerror({error: seed === "other error" ? "canceled" : "network"});
  assert.equal((await end(failed)).error, "network");
  const waiting = say(1);
  reader.cancelSpeech();
  assert.equal((await end(waiting)).error, "canceled");
  assert.throws(() => reader.speak({text: "refused", lang: "ja-JP"}), /no voice/);
  assert.equal((await end({id: String(Number(waiting.id) + 1)})).error, "synthesis-failed");
  for (const rate of [0, 0.09, 10.1, NaN]) assert.throws(() => say(rate), /0\.1 to 10/);
  assert.throws(() => reader.speechSynthesisEnd({utterance: "unknown"}), /last utterances/);

  const [oldest, next] = Array.from({length: 32}, () => say(10));
  const current = say(1);
  assert.equal((await end(oldest)).error, "canceled");
  current.u.onend();
  assert.throws(() => end(oldest), /last utterances/);
  assert.equal((await end(next)).error, "canceled");
  const open = end(say(1));
  reader.destroy();
  assert.equal((await open).error, "canceled");
}

test("each utterance answers once how it ended", async () => {
  await endEach();
  for (const seed of ["no start", "late end", "other error"])
    await assert.rejects(endEach(seed), {code: "ERR_ASSERTION"}, seed);
});

test("queued speech changes the mark only on start and ends independently", async () => {
  const spoken = [];
  const reader = implementation({}, {
    SpeechSynthesisUtterance: class {},
    speechSynthesis: {speak(u) { spoken.push(u); }, cancel() {}},
  });
  const say = queue => {
    const {id} = reader.speak({text: "Tea", lang: "en", queue});
    return {id, u: spoken.at(-1), end: reader.speechSynthesisEnd({utterance: id})};
  };
  const stream = reader.speechSynthesisState();
  const current = async () => (await stream.next()).value.utterance;
  const a = say();
  assert.equal(await current(), "");
  a.u.onstart();
  const b = say(true);
  assert.equal(await current(), a.id);
  a.u.onend();
  assert.equal((await a.end).error, null);
  assert.equal((await reader.speechSynthesisState().next()).value.utterance, a.id);
  b.u.onstart();
  assert.equal(await current(), b.id);
  const c = say(true);
  say();
  c.u.onstart();
  assert.equal(await current(), "");
  assert.equal((await b.end).error, "interrupted");
  assert.equal((await c.end).error, "canceled");
  reader.destroy();
});
