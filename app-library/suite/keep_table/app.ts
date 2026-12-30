type Item = { id: number; active: boolean; label: string };

let held: Item[] | null = null;

export function makeItems(count: number, tag: string): Item[] {
  const out: Item[] = [];
  for (let i = 0; i < count; i++) {
    out.push({ id: i, active: i % 2 === 0, label: `${tag}-${i}` });
  }
  return out;
}

export function rememberItems(items: Item[]): string {
  held = items;
  return `kept:${items.length}`;
}

export function readKept(_tick: number): string {
  if (!held || held.length === 0) return "empty";
  let sum = 0;
  for (const item of held) sum += item.id;
  return `${held.length}:${sum}:${held[0].label}:${held[held.length - 1].label}`;
}
