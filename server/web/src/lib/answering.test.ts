import { expect, test } from 'vitest'
import { again, fresh, groupsOf, inputOf, left, picture, rated, spoken, turned, without, word } from './answering'
test('a word for one time is new each time', () => { expect(word()).toMatch(/^[0-9a-f]{24}$/); expect(word()).not.toBe(word()) })
test('pressed again, an answer goes round', () => { expect(['yes', 'no', 'unsure', 'lookalike'].map(turned)).toEqual(['no', 'unsure', 'yes', 'yes']); expect([spoken('man-only'), spoken('')]).toEqual(['Man only', '']); expect(without({ a: 'yes', b: 'no' }, 'a')).toEqual({ b: 'no' }) })
test('choices go by one name, and empty groups are left out', () => expect(groupsOf([{ name: 'Red', choices: [{ class: 'c-1', name: 'Kite' }] }, { name: 'Blue', choices: [] }], 'class')).toEqual([{ name: 'Red', choices: [{ id: 'c-1', name: 'Kite' }] }]))
test('a scene comes once, and one without pictures not at all', () => { const i = (s: number) => ({ views: [{ scene: s, at: 1 }] }); expect(fresh([i(1), i(2), { views: [] }, i(3), i(3)], [1])).toEqual([i(2), i(3)]) })
test('a changed rating names the one it changes', () => {
  expect(inputOf({ class: 'c-1' }, { scene: 1, at: 2 }, { a: 'yes' })).toEqual({ class: 'c-1', request: expect.any(String), scene: 1, at: 2, says: { a: 'yes' } })
  expect(inputOf({}, { scene: 1, at: 2, rating: { says: {}, revision: 3 } }, { a: 'no' })).toMatchObject({ revision: 3 })
  expect(inputOf({}, { scene: 1, at: 2, rating: { says: {}, revision: 3 } })).not.toHaveProperty('revision')
  expect(picture({ scene: 1, at: 2.5 })).toBe('/api/v1/scenes/1/frame?at=2.5&exact=true&large=true')
})
test('undo gives one picture the rating it has now', () => { const i = { views: [{ scene: 1, at: 1 }, { scene: 1, at: 2, rating: { says: {}, revision: 1 } }] }; expect(rated(i, 1, { says: { a: 'no' }, revision: 3 }).views).toEqual([{ scene: 1, at: 1 }, { scene: 1, at: 2, rating: { says: { a: 'no' }, revision: 3 } }]); expect(rated(i, 1)).toEqual(i) })
test('only what can still work is sent again', () => { expect([{}, { status: 502 }, { status: 409 }, { status: 404 }, { status: 429 }].map(again)).toEqual([true, true, false, false, true]) })
test('what was left unsent is read back, unless it is broken', () => { const j = { ask: 'save', input: { request: 'x', scene: 1, at: 1 }, item: { views: [] }, view: 0, says: {} }; expect(left(JSON.stringify([j, { ask: 1 }, null]))).toEqual([j]); expect([left(null), left('{'), left('{}')]).toEqual([[], [], []]) })
