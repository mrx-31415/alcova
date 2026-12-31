import { expect, test } from 'vitest'
import { around, keyOf, left, moves, tells, type Pair } from './versus'
const pair = (l: number, r: number) => ({ left: { id: l, name: '', picture: null, scenes: [] }, right: { id: r, name: '', picture: null, scenes: [] }, scene: null }) as unknown as Pair

test('the same two are the same, whichever side they are on', () => {
  expect(keyOf(pair(12, 3))).toBe(keyOf(pair(3, 12)))
})
test('what an earlier visit left is only used when it is whole', () => {
  expect(left(JSON.stringify([{ request: 'a', pair: pair(1, 2), says: 'tie' }, { request: 'b' }, null]))).toHaveLength(1)
  expect([left('{'), left(null), left('{}')]).toEqual([[], [], []])
})
test('the ladder shows the best one and those asked about with their neighbours', () => {
  const all = Array.from({ length: 20 }, (_, i) => i + 1)
  expect(around(all, [10])).toEqual([1, { more: 7, after: 1 }, 9, 10, 11, { more: 9, after: 11 }])
  expect(around(all, [4, 99])).toEqual([1, 2, 3, 4, 5, { more: 15, after: 5 }])
  expect([around(all, null), around([1, 2, 3], [2]), around(all, []).slice(-2)]).toEqual([all, [1, 2, 3], [7, { more: 13, after: 7 }]])
})
test('who went up or down, and who is new', () => {
  expect(moves([1, 2, 3], [3, 1, 2, 4], [3, 2, 4, 9])).toEqual([{ id: 3, by: 2, first: false }, { id: 2, by: -1, first: false }, { id: 4, by: 0, first: true }])
})
test('tells what is worth telling about a pick', () => {
  const l = (ids: number[], n = 9) => ids.map(id => ({ id, name: `P${id}`, won: n, lost: 0, same: 0 }))
  expect(tells(l([1, 2, 3, 4, 5]), l([2, 1, 3, 4, 5]), [2, 1], false, 3)).toMatchObject({ name: 'P2', text: 'is your new #1', big: true })
  expect(tells(l([1, 2, 3, 4, 5]), l([1, 5, 2, 3, 4]), [5, 2], false, 3)).toMatchObject({ name: 'P5', text: 'came from #5 and beat #2' })
  expect(tells(l([1, 2, 3, 4], 2), l([1, 2, 3, 4], 3), [2, 3], true, 3)).toMatchObject({ name: 'P2', text: 'has a place now: #2' })
  expect(tells(l([1, 2, 3, 4]), l([1, 2, 3, 4]), [1, 2], false, 3)).toBeNull(); expect(tells([], [], [1, 2], false, 3)).toBeNull()
})
