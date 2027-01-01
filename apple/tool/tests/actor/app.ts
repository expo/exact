const rows: string[] = []
let visits = 0

export function readList(n: number): string {
  if (n !== visits) throw new Error("unexpected client lifetime")
  visits++
  for (let i = 0; i < 128; ++i) rows[i] = "task " + i + " revision " + n
  return rows[127]
}
