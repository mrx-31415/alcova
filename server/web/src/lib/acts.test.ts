import { expect, test } from 'vitest'
import { marks, mostly, next, on, score, type Row } from './acts'
const row = (label: string, blocks: [number, number][], scores: number[], first: number | null = null): Row => ({ label, blocks, scores, first, skip_to: false, detail: false })
test('a name goes to its next stretch, and after the last one to the first', () => {
  const r = row('a', [[100, 200], [400, 500]], [], 93)
  expect([next(r, 0), next(r, 93), next(r, 150), next(r, 400)]).toEqual([93, 400, 400, 93])
  expect([on(r, 99), on(r, 100), on(r, 200)]).toEqual([false, true, false])
  expect(next(row('b', [], [], 7), 50)).toBe(7)
})
test('the line for the whole video stays with one while it lasts', () => {
  const a = row('a', [[0, 100]], [90, 90, 90, 80, 90, 90, 60, 60, 60, 60]), b = row('b', [[30, 200]], [0, 0, 0, 95, 0, 0, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90])
  // One surer frame of b doesn't cut a in two; from 60 s on it is surer for good.
  expect(mostly([a, b], 10, 600)).toEqual([{ row: 0, from: 0, to: 60 }, { row: 1, from: 60, to: 200 }])
  // Where nothing is on there is a gap, and a scan that is still going ends where it is.
  expect(mostly([row('a', [[0, 20], [50, 70]], [90, 90, 0, 0, 0, 90, 90])], 10, 600)).toEqual([{ row: 0, from: 0, to: 20 }, { row: 0, from: 50, to: 70 }])
  expect(mostly([b], 10, 60)).toEqual([{ row: 0, from: 30, to: 60 }]); expect(mostly([a], 0, 60)).toEqual([])
})
test('scores are read at their time, and as many times are written as fit', () => {
  expect([score(row('a', [], [1, 2, 3]), 14, 10), score(row('a', [], [1, 2, 3]), 999, 10), score(row('a', [], []), 5, 10)]).toEqual([2, 3, -1])
  expect([marks(600, 300), marks(600, 900).length, marks(5, 300)]).toEqual([[120, 240, 360, 480], 9, []])
})
