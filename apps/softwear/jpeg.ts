/** Three bytes of red, green and blue for each pixel. */
export type Picture = { width: number; height: number; rgb: Uint8Array };

type Component = { id: number; h: number; v: number; table: number; stride: number; blocks: Int16Array };
type Codes = { quick: Uint16Array; count: Uint8Array; symbols: Uint8Array };

const QUICK = 9;

function codes(count: Uint8Array, symbols: Uint8Array): Codes {
  // Each entry holds a symbol and the length of its code, for codes of up to nine bits.
  const quick = new Uint16Array(1 << QUICK);
  let code = 0;
  let next = 0;
  for (let length = 1; length <= QUICK; length++) {
    for (let i = 0; i < count[length - 1]!; i++, code++, next++) {
      const first = code << (QUICK - length);
      quick.fill((symbols[next]! << 4) | length, first, first + (1 << (QUICK - length)));
    }
    code <<= 1;
  }
  return { quick, count, symbols };
}

/**
 * Reads a JPEG at an eighth of its size. The DC term of each 8 by 8 block is the block's mean colour, so the
 * reader skips the other terms and needs no inverse transform (ITU-T T.81, A.3.3). A progressive file has
 * the DC terms in its first scan.
 */
export function eighth(file: Uint8Array): Picture {
  const dc: Codes[] = [];
  const ac: Codes[] = [];
  const scale: number[] = [];
  const parts: Component[] = [];
  let width = 0;
  let height = 0;
  let progressive = false;
  let restart = 0;
  let waiting = 0;
  let hmax = 1;
  let vmax = 1;
  let at = 2;
  const word = (i: number) => (file[i]! << 8) | file[i + 1]!;

  while (at + 4 <= file.length) {
    if (file[at] !== 0xff) {
      at++;
      continue;
    }
    const marker = file[at + 1]!;
    if (marker === 0xff || marker === 0 || (marker >= 0xd0 && marker <= 0xd8)) {
      at += marker === 0xff ? 1 : 2;
      continue;
    }
    if (marker === 0xd9) break;
    const start = at + 4;
    const end = at + 2 + word(at + 2);
    at = end;
    if (marker === 0xdb) {
      for (let i = start; i < end; ) {
        const wide = file[i]! >> 4;
        scale[file[i]! & 15] = wide ? word(i + 1) : file[i + 1]!;
        i += wide ? 129 : 65;
      }
    } else if (marker === 0xc4) {
      for (let i = start; i < end; ) {
        const count = file.subarray(i + 1, i + 17);
        const total = count.reduce((sum, n) => sum + n, 0);
        (file[i]! >> 4 ? ac : dc)[file[i]! & 15] = codes(count, file.subarray(i + 17, i + 17 + total));
        i += 17 + total;
      }
    } else if (marker === 0xdd) {
      restart = word(start);
    } else if (marker === 0xc0 || marker === 0xc1 || marker === 0xc2) {
      progressive = marker === 0xc2;
      height = word(start + 1);
      width = word(start + 3);
      waiting = file[start + 5]!;
      for (let i = 0, p = start + 6; i < waiting; i++, p += 3)
        parts.push({ id: file[p]!, h: file[p + 1]! >> 4, v: file[p + 1]! & 15, table: file[p + 2]!, stride: 0, blocks: new Int16Array(0) });
      hmax = Math.max(...parts.map((p) => p.h));
      vmax = Math.max(...parts.map((p) => p.v));
      for (const p of parts) {
        p.stride = Math.ceil(width / (8 * hmax)) * p.h;
        p.blocks = new Int16Array(p.stride * Math.ceil(height / (8 * vmax)) * p.v);
      }
    } else if (marker === 0xda) {
      const n = file[start]!;
      const first = file[start + 1 + 2 * n]!;
      const shift = file[start + 3 + 2 * n]!;
      if (first === 0 && shift >> 4 === 0) {
        const scan = [];
        for (let i = 0; i < n; i++) {
          const tables = file[start + 2 + 2 * i]!;
          scan.push({ part: parts.find((p) => p.id === file[start + 1 + 2 * i])!, dc: dc[tables >> 4]!, ac: ac[tables & 15]! });
        }
        readScan(scan, end, shift & 15);
        waiting -= n;
        if (waiting <= 0) break;
      }
    } else if (marker > 0xc2 && marker <= 0xcf && marker !== 0xc8 && marker !== 0xcc) {
      throw new Error("This kind of JPEG is not supported.");
    }
  }
  if (waiting > 0 || !parts.length) throw new Error("The JPEG is cut short.");
  return paint();

  function readScan(scan: { part: Component; dc: Codes; ac: Codes }[], from: number, shift: number) {
    let pos = from;
    let bits = 0;
    let held = 0;
    const need = (n: number) => {
      while (held < n) {
        let byte = pos < file.length ? file[pos]! : 0;
        if (byte === 0xff) {
          // A stuffed zero follows a data byte of 255. Anything else is a marker, and zeros stand in for the rest.
          if (file[pos + 1] === 0) pos += 2;
          else byte = 0;
        } else pos++;
        bits = ((bits << 8) | byte) & 0xffffff;
        held += 8;
      }
    };
    const take = (n: number) => {
      if (n === 0) return 0;
      need(n);
      held -= n;
      return (bits >> held) & ((1 << n) - 1);
    };
    const symbol = (t: Codes) => {
      need(QUICK);
      const quick = t.quick[(bits >> (held - QUICK)) & ((1 << QUICK) - 1)]!;
      if (quick) {
        held -= quick & 15;
        return quick >> 4;
      }
      let code = 0;
      let first = 0;
      let index = 0;
      for (let length = 0; length < 16; length++) {
        code = (code << 1) | take(1);
        const count = t.count[length]!;
        if (code - first < count) return t.symbols[index + code - first]!;
        index += count;
        first = (first + count) << 1;
      }
      throw new Error("The JPEG has a code that its tables lack.");
    };
    const last = scan.map(() => 0);
    const block = (i: number, slot: number) => {
      const { part, dc, ac } = scan[i]!;
      const size = symbol(dc);
      const raw = take(size);
      last[i] = last[i]! + (size && raw < 1 << (size - 1) ? raw - (1 << size) + 1 : raw);
      part.blocks[slot] = last[i]! << shift;
      if (progressive) return;
      for (let k = 1; k < 64; k++) {
        const run = symbol(ac);
        if (run === 0) break;
        k += run >> 4;
        take(run & 15);
      }
    };

    // A scan of one component holds only the blocks that the picture covers.
    const alone = scan.length === 1 ? scan[0]!.part : null;
    const across = Math.ceil((width * (alone ? alone.h : 1)) / (8 * hmax));
    const down = Math.ceil((height * (alone ? alone.v : 1)) / (8 * vmax));
    for (let unit = 0; unit < across * down; unit++) {
      if (restart && unit && unit % restart === 0) {
        held = 0;
        last.fill(0);
        while (pos + 1 < file.length && !(file[pos] === 0xff && file[pos + 1]! >= 0xd0 && file[pos + 1]! <= 0xd7)) pos++;
        pos += 2;
      }
      const x = unit % across;
      const y = (unit / across) | 0;
      if (alone) block(0, y * alone.stride + x);
      else
        for (let i = 0; i < scan.length; i++) {
          const { h, v, stride } = scan[i]!.part;
          for (let j = 0; j < v; j++) for (let k = 0; k < h; k++) block(i, (y * v + j) * stride + x * h + k);
        }
    }
  }

  function paint(): Picture {
    const w = Math.ceil(width / 8);
    const h = Math.ceil(height / 8);
    const rgb = new Uint8Array(w * h * 3);
    const level = (p: Component, x: number, y: number) =>
      (p.blocks[((y * p.v) / vmax | 0) * p.stride + ((x * p.h) / hmax | 0)]! * scale[p.table]!) / 8;
    const byte = (n: number) => (n < 0 ? 0 : n > 255 ? 255 : n);
    for (let y = 0, o = 0; y < h; y++)
      for (let x = 0; x < w; x++, o += 3) {
        const l = level(parts[0]!, x, y) + 128;
        const cb = parts.length > 2 ? level(parts[1]!, x, y) : 0;
        const cr = parts.length > 2 ? level(parts[2]!, x, y) : 0;
        rgb[o] = byte(l + 1.402 * cr);
        rgb[o + 1] = byte(l - 0.344136 * cb - 0.714136 * cr);
        rgb[o + 2] = byte(l + 1.772 * cb);
      }
    return { width: w, height: h, rgb };
  }
}
