type Item = { id: number; active: boolean; label: string };

export function makeItems(count: number, tag: string): Item[] {
  const out: Item[] = [];
  for (let i = 0; i < count; i++) {
    out.push({ id: i, active: i % 2 === 0, label: `${tag}-${i}` });
  }
  return out;
}

export function echoItems(items: Item[]): Item[] {
  return items;
}

export function sumItems(items: Item[]): string {
  if (items.length === 0) return "empty";
  let sum = 0;
  for (const item of items) sum += item.id;
  return `${items.length}:${sum}:${items[0].label}:${items[items.length - 1].label}`;
}
