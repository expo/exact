// Gives a web machine each step of a file, and compares what it does.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const [machinePath, stepsPath] = process.argv.slice(2);
const { Machine, decode, encode } = await import(pathToFileURL(machinePath));
const [texts, ...steps] = readFileSync(stepsPath, 'utf8').split('\n').map(line => JSON.parse(line));
for (const text of texts.whole) assert.ok(encode(decode(text)).split('\n')[1] === text.split('\n')[1], text);
for (const text of texts.damaged) assert.equal(decode(text), null, text);
let machine, saved = [];
for (const [i, { input, random, effects, operations }] of steps.entries()) {
  if (input.type === 'Launch') machine = new Machine();
  const given = machine.step(input, random).map(e => (e.type === 'Save' ? (saved.push([e.record, encode(e.record)]), { ...e, record: encode(e.record) }) : e));
  const read = machine.operations().map(({ record, state }) => [encode(record), state]);
  assert.deepEqual({ effects: given, operations: read }, { effects, operations }, `step ${i}: ${JSON.stringify(input)}`);
}
for (const [record, text] of saved) assert.equal(encode(record), text, 'a saved record changed later');
