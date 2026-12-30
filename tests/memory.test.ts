import { test } from 'node:test'
import assert from 'node:assert/strict'
import { schedule, type StudyCard } from '../src/memory/schedule'
const input: StudyCard = {
  id: 1,
  memory: null,
  due: 0,
  revision: 0,
  deck: 'test',
}
const base = new Date('2026-01-01T00:00:00Z')
test('FSRS 6.0 · fixed inputs, four grades', () => {
  const results = ([1, 2, 3, 4] as const).map((n) =>
    schedule(input, n, 0.9, base),
  )
  assert.deepEqual(
    results.map((x) => x.card.due.getTime() - base.getTime()),
    [60000, 360000, 600000, 691200000],
  )
  assert.deepEqual(
    results.map((x) => x.log.rating),
    [1, 2, 3, 4],
  )
  assert.deepEqual(
    results.map((x) => x.card.stability),
    [0.212, 1.2931, 2.3065, 8.2956],
  )
  assert.equal(results[2].card.difficulty, 2.11810397)
})
test('FSRS · serialize + review again', () => {
  const first = schedule(input, 3, 0.9, base)
  const second = schedule(
    { ...input, revision: 1, memory: JSON.parse(JSON.stringify(first.card)) },
    3,
    0.9,
    first.card.due,
  )
  assert.equal(second.card.reps, 2)
  assert.equal(second.log.due.getTime(), base.getTime())
  assert.ok(second.card.due > first.card.due)
})
