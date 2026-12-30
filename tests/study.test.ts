import assert from 'node:assert/strict'
import test from 'node:test'
import { grid, shift, percent } from '../src/study/calendar'

test('civil month boundaries, Monday first and leap years', () => {
  assert.equal(grid('2024-01-15').offset, 0)
  assert.equal(grid('2026-02-01').offset, 6)
  assert.equal(grid('1900-02-01').days.length, 28)
  assert.equal(grid('2000-02-01').days.at(-1), '2000-02-29')
  assert.equal(shift('2024-03-31', -1), '2024-02-29')
  assert.equal(shift('2025-01-31', 1), '2025-02-28')
  assert.equal(shift('2025-12-31', 1), '2026-01-31')
  assert.equal(shift('2025-01-01', -1), '2024-12-01')
  assert.equal(shift('0001-01-01', -1), '0001-01-01')
  assert.equal(grid('9999-12-31').days.length, 31)
})
test('progress labels preserve zero and excess', () => {
  assert.equal(percent(0, 0), '—')
  assert.equal(percent(3, 0), '—')
  assert.equal(percent(0, 10), '0%')
  assert.equal(percent(7, 12), '58.33%')
  assert.equal(percent(12.5, 10), '125%')
  assert.equal(percent(999999, 1000000), '>99.99%')
})

import { schedule } from '../src/memory/schedule'
test('entry grades use FSRS intervals and resume serialized memory', () => {
  const at = new Date('2026-01-01T00:00:00Z')
  const entry = { id: 'entry-a', revision: 0, memory: null }
  for (const rating of [1, 2, 3, 4] as const) {
    const g = schedule(entry, rating, 0.9, at)
    assert.equal(g.card_id, entry.id)
    assert.equal(g.log.rating, rating)
    assert.equal(
      g.card.due.getTime() - at.getTime(),
      [1, 6, 10, 11520][rating - 1] * 60000,
    )
    const memory = JSON.parse(JSON.stringify(g.card))
    const next = schedule({ ...entry, revision: 1, memory }, 3, 0.9, g.card.due)
    assert.equal(next.card.reps, 2)
    assert.equal(next.log.due.getTime(), at.getTime())
  }
})
