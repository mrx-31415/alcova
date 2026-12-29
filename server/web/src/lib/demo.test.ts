import { expect, test } from 'vitest'
import type { Schemas } from './api'
import { moments, pair } from './demo.svelte'
const card = (id: number, more: object = {}) => ({ id, title: 'T' + id, cover: 'c' + id, duration: 600 + id * 100, studio: { id: 1, name: 'North' }, performers: [{ id: 5, name: 'Ada' }], ...more }) as unknown as Schemas['Card']
test('the example for matching mixes up two that are near each other, and tells them apart by length', () => {
  const other = { studio: { id: 2, name: 'South' }, performers: [{ id: 6, name: 'Bea' }] }
  expect(pair([card(1), card(2, other), card(3)])!.map(c => c.id)).toEqual([1, 3])
  expect(pair([card(1), card(2, { duration: 720 })])).toBeNull(); expect(pair([card(1), card(2, { cover: null })])).toBeNull(); expect(pair([])).toBeNull()
})
test('an example moment is put among those that are there, by time', () => {
  const there = [{ id: 1, seconds: 10, title: 'A' }, { id: 2, seconds: 90, title: 'B' }], it = moments(there, 100)
  expect(it.some).toEqual(there); expect(it.more(45).map(m => m.title)).toEqual(['A', 'Your moment', 'B'])
  const none = moments([], 100); expect(none.some).toHaveLength(2); expect(none.more(45).every(m => m.id < 0)).toBe(true)
})
