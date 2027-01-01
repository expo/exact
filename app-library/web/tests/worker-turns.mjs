// Drive the generated page transport at the boundary between posting a turn
// and receiving it. No delay or particular worker speed is needed.
import assert from 'node:assert/strict';
import { start } from './carrier.mjs';
import { Writer, Reader } from './services.mjs';
import { EVENT_CALL, WORK_ANSWER, WORK_STREAM_OPEN, WORK_STREAM_EMIT, WORK_STREAM_END } from './abi.mjs';

const args = new Writer();
args.list(0);
const ask = name => session.ask(name, args.buf.slice(0, args.length));
let onTurn;
let tick;
globalThis.setInterval = callback => { tick = callback; };
globalThis.clearInterval = () => { tick = undefined; };
globalThis.Worker = class {
  counter = 0;
  postMessage({ records }) {
    if (!records) return;
    const work = [];
    for (const [kind, id, name] of new Reader(records).readValue()) {
      if (kind !== EVENT_CALL) continue;
      if (name === 'count') {
        work.push([WORK_ANSWER, id, ++this.counter]);
        onTurn?.(work);
      } else {
        work.push([WORK_STREAM_OPEN, id, 2, 2]);
      }
    }
    const w = new Writer();
    w.list(work.length);
    for (const row of work) {
      w.list(row.length);
      for (const value of row) w.number(value);
    }
    setImmediate(() => this.onmessage({ data: { records: w.buf.slice(0, w.length), views: [] } }));
  }
  terminate() {}
};

const session = start({ expected: ['ticks', 'count'] }, { send() {}, stop() {} });
if (process.argv[2] === 'slow') {
  onTurn = () => { for (let i = 0; i < 61; ++i) tick?.(); };
  assert.equal(new Reader(await ask('count')).readValue(), 1);
} else {
  const kept = ask('ticks');
  const other = (await kept).readable.getReader();
  for (let n = 1; n <= 300; ++n) {
    const dropped = ask('ticks');
    const reader = (await dropped).readable.getReader();
    onTurn = work => {
      reader.cancel();
      work.push([WORK_STREAM_EMIT, dropped.id, n], [WORK_STREAM_EMIT, kept.id, n]);
      if (n % 2) work.push([WORK_STREAM_END, dropped.id]);
    };
    const value = other.read();
    const result = await Promise.all([ask('count'), value]);
    assert.equal(new Reader(result[0]).readValue(), n);
    assert.equal(new Reader(result[1].value.bytes).readValue(), n);
  }
  // Leave the page after the first sample, with the second in flight.
  const pending = other.read();
  onTurn = work => {
    session.close();
    work.push([WORK_STREAM_EMIT, kept.id, 301]);
  };
  const closed = { kind: 'unavailable', message: 'the session closed' };
  await Promise.all([
    assert.rejects(ask('count'), closed),
    assert.rejects(pending, closed),
  ]);
}
session.close();
console.log("done");
