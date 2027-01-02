import { expect, test } from 'bun:test';
import { sameFrame } from './upload-order.mjs';

const write = (buffer, offset, at, length) => {
  const bytes = new Uint8Array(28), view = new DataView(bytes.buffer);
  for (const [n, word] of [10, buffer, 1, offset, 0, at, length].entries()) view.setUint32(n * 4, word, true);
  return bytes;
};
const frame = (...parts) => {
  const out = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 8));
  let at = 0;
  for (const part of parts) { out.set(part, at); at += part.length; }
  return out.fill(parts.length, at);
};
const head = new Uint8Array(13).fill(7), draw = new Uint8Array(9).fill(3);
const poses = write(1, 40, 0, 40), uniforms = write(3, 0, 40, 64);
const native = frame(head, poses, uniforms, draw);

test('a page may exchange two adjacent writes and nothing else', () => {
  expect(sameFrame(native, native)).toBe(true);
  expect(sameFrame(frame(head, uniforms, poses, draw), native)).toBe(true);

  expect(sameFrame(frame(head, uniforms, uniforms, draw), native)).toBe(false);
  expect(sameFrame(frame(head, uniforms, poses, draw, draw), native)).toBe(false);
  expect(sameFrame(frame(head, draw, poses, uniforms), native)).toBe(false);
  for (const changed of [write(3, 0, 40, 60), write(3, 4, 40, 64), write(4, 0, 40, 64)]) {
    expect(sameFrame(frame(head, changed, poses, draw), native)).toBe(false);
  }
  for (const at of [0, 20, 50, 70]) {
    const page = frame(head, uniforms, poses, draw);
    page[at] ^= 1;
    expect(sameFrame(page, native)).toBe(false);
  }
});
