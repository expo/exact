import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { eighth } from './jpeg';

const read = (file: string) => eighth(readFileSync(new URL(file, import.meta.url)));

// The large and the small file of a style are separate encodings of one photo.
test.each(['challenger-eco-fleece-hoodie', 'everyday-canvas-tote', 'slinky-tank--black'])(
  'both sizes of %s show the same photo',
  (name) => {
    const large = read(`assets/p/${name}.jpg`);
    const small = read(`assets/t/${name}.jpg`);
    let off = 0;
    for (let y = 0; y < small.height; y++)
      for (let x = 0; x < small.width; x++) {
        const from =
          (Math.floor(((y + 0.5) * large.height) / small.height) * large.width +
            Math.floor(((x + 0.5) * large.width) / small.width)) *
          3;
        for (let c = 0; c < 3; c++)
          off += Math.abs(small.rgb[(y * small.width + x) * 3 + c]! - large.rgb[from + c]!);
      }
    expect(off / small.rgb.length).toBeLessThan(8);
  },
);

test('a file that ends early is refused', () => {
  const file = readFileSync(new URL('assets/t/everyday-canvas-tote.jpg', import.meta.url));
  expect(() => eighth(file.subarray(0, 400))).toThrow('cut short');
});
