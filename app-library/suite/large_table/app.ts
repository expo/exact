type Chunk = { id: number; body: string };

const ONE_MIB = 1024 * 1024;

export function makeLarge(count: number): Chunk[] {
  const out: Chunk[] = [];
  for (let i = 0; i < count; i++) {
    const ch = String.fromCharCode(65 + (i % 26));
    out.push({ id: i, body: ch.repeat(ONE_MIB) });
  }
  return out;
}

export function measureLarge(chunks: Chunk[]): string {
  let idSum = 0;
  let bytes = 0;
  for (let i = 0; i < chunks.length; i++) {
    const row = chunks[i];
    idSum += row.id;
    bytes += row.body.length;
    const want = String.fromCharCode(65 + (i % 26));
    if (row.body[0] !== want || row.body[row.body.length - 1] !== want) {
      return "bad";
    }
  }
  return `${idSum}:${bytes}:ok`;
}
