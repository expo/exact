/** An MP4 box of `parts`. */
function box(type, ...parts) {
  const body = Buffer.concat(parts.map(part => Buffer.from(part)));
  const head = Buffer.alloc(8);
  head.writeUInt32BE(body.length + 8);
  head.write(type, 4, 'latin1');
  return Buffer.concat([head, body]);
}

function u32(...numbers) {
  const bytes = Buffer.alloc(4 * numbers.length);
  numbers.forEach((number, i) => bytes.writeUInt32BE(number, 4 * i));
  return bytes;
}

function u16(...numbers) {
  const bytes = Buffer.alloc(2 * numbers.length);
  numbers.forEach((number, i) => bytes.writeUInt16BE(number, 2 * i));
  return bytes;
}

function checksum(bytes, polynomial, width) {
  const top = 1 << (width - 1), mask = 2 ** width - 1;
  let sum = 0;
  for (const byte of bytes) {
    sum ^= byte << (width - 8);
    for (let i = 0; i < 8; i++) sum = (sum & top ? (sum << 1) ^ polynomial : sum << 1) & mask;
  }
  return sum;
}

/** Adds a tone to a silent MP4 of whole `seconds`: 500 Hz in the first second of the file, 700 Hz in
 * the next, and so on. The sound is FLAC without compression (RFC 9639), which each browser plays. */
export function withTone(silent, seconds) {
  const rate = 48000, block = 4800, length = seconds * rate, frames = [];
  for (let frame = 0; frame < length / block; frame++) {
    const head = Buffer.from([0xff, 0xf8, 0x7a, 0x08, frame, (block - 1) >> 8, (block - 1) & 255]);
    const samples = Buffer.alloc(block * 2);
    for (let i = 0; i < block; i++) {
      const sample = frame * block + i, hertz = 500 + 200 * Math.floor(sample / rate);
      samples.writeInt16BE(Math.round(8000 * Math.sin(2 * Math.PI * hertz * sample / rate)), i * 2);
    }
    const body = Buffer.concat([head, Buffer.from([checksum(head, 7, 8), 2]), samples]);
    frames.push(Buffer.concat([body, u16(checksum(body, 0x8005, 16))]));
  }
  // The old `moov` stays as free space, so no offset in it changes.
  const at = silent.indexOf('moov', 0, 'latin1') - 4;
  const moov = silent.subarray(at + 8, at + silent.readUInt32BE(at)), start = Buffer.from(silent);
  start.write('free', at + 4, 'latin1');
  const info = Buffer.alloc(34);
  info.writeUInt16BE(block, 0);
  info.writeUInt16BE(block, 2);
  info.writeUInt32BE(rate * 4096 + 15 * 16, 10);
  info.writeUInt32BE(length, 14);
  const matrix = u32(65536, 0, 0, 0, 65536, 0, 0, 0, 0x40000000);
  const entry = box('fLaC', u16(0, 0, 0, 1), u32(0, 0), u16(1, 16, 0, 0), u32(rate * 65536), box('dfLa', u32(0), [0x80, 0, 0, 34], info));
  const samples = box('stbl',
    box('stsd', u32(0, 1), entry),
    box('stts', u32(0, 1, frames.length, block)),
    box('stsc', u32(0, 1, 1, frames.length, 1)),
    box('stsz', u32(0, 0, frames.length, ...frames.map(frame => frame.length))),
    box('stco', u32(0, 1, start.length + 8)));
  const track = box('trak',
    box('tkhd', u32(7, 0, 0, 2, 0, seconds * 600, 0, 0), u16(0, 0, 0x100, 0), matrix, u32(0, 0)),
    box('mdia',
      box('mdhd', u32(0, 0, 0, rate, length), u16(0x55c4, 0)),
      box('hdlr', u32(0, 0), 'soun', u32(0, 0, 0), 'Tone\0'),
      box('minf', box('smhd', u32(0, 0)), box('dinf', box('dref', u32(0, 1), box('url ', u32(1)))), samples)));
  return Buffer.concat([start, box('mdat', ...frames), box('moov', moov, track)]);
}
