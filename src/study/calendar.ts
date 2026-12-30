// Calendar arithmetic uses civil dates. Today comes from the Rust local day.
function first(day: string, offset = 0) {
  const d = new Date(day.slice(0, 7) + '-01T00:00:00Z')
  d.setUTCMonth(d.getUTCMonth() + offset)
  return d
}
function lengthOfMonth(day: string) {
  const d = first(day, 1)
  d.setUTCDate(0)
  return d.getUTCDate()
}
export function shift(day: string, offset: number) {
  const d = first(day, offset)
  if (d.getUTCFullYear() < 1 || d.getUTCFullYear() > 9999) return day
  const month = d.toISOString().slice(0, 7)
  return (
    month +
    '-' +
    String(Math.min(Number(day.slice(8)), lengthOfMonth(month))).padStart(
      2,
      '0',
    )
  )
}
export function grid(day: string) {
  return {
    offset: (first(day).getUTCDay() + 6) % 7,
    days: Array.from(
      { length: lengthOfMonth(day) },
      (_, i) => day.slice(0, 8) + String(i + 1).padStart(2, '0'),
    ),
  }
}
export function percent(progress: number, target: number) {
  if (!target) return '—'
  const n = (100 * progress) / target
  if (progress > 0 && n < 0.01) return '<0.01%'
  if (progress < target && n >= 99.995) return '>99.99%'
  if (progress > target && n < 100.005) return '>100%'
  return Number(n.toFixed(2)) + '%'
}

export function localDate(ms: number) {
  return new Date(ms).toLocaleString('sv-SE', {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  })
}
