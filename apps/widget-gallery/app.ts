// Each entry advances the sample by one step. WidgetKit chooses when to display it.
export function samples(now: number) {
  const interval = 5 * 60 * 1000
  const start = Math.floor(now / interval)
  const entries = []
  for (let i = 0; i < 30; i++) {
    entries.push({ date: (start + i) * interval, props: { phase: (start + i) % 30 } })
  }
  return entries
}
