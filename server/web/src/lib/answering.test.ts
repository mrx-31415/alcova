import { expect, test } from 'vitest'
import { again, certain, face, fresh, groupsOf, inputOf, keyOf, left, lit, picture, placed, pressed, rated, spanned, spoken, trying, turned, undressed, without, word } from './answering'
test('a word for one time is new each time', () => { expect(word()).toMatch(/^[0-9a-f]{24}$/); expect(word()).not.toBe(word()) })
test('pressed again, an answer goes round', () => { expect(['yes', 'no', 'unsure', 'lookalike'].map(turned)).toEqual(['no', 'unsure', 'yes', 'yes']); expect([spoken('man-only'), spoken('')]).toEqual(['Man only', '']); expect(without({ a: 'yes', b: 'no' }, 'a')).toEqual({ b: 'no' }) })
test('choices go by one name, and empty groups are left out', () => expect(groupsOf([{ name: 'Red', choices: [{ class: 'c-1', name: 'Kite' }] }, { name: 'Blue', choices: [] }], 'class')).toEqual([{ name: 'Red', choices: [{ id: 'c-1', name: 'Kite' }] }]))
test('a choice keeps what it is under and what it looks like', () => { const pictures = [{ scene: 1, at: 2 }]; expect(groupsOf([{ name: '', choices: [{ choice: 1, name: 'Kite', parents: [2], pictures }] }], 'choice')).toEqual([{ name: '', choices: [{ id: '1', name: 'Kite', parents: ['2'], pictures }] }]) })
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

test('what is likely is chosen and taken back, with its details', () => {
  const p = (...ids: string[]) => ({ name: ids.join(' + '), says: Object.fromEntries(ids.map(i => [i, 'yes'])) }), all = [p('kite', 'tail'), p('kite'), p('ball', 'tail'), p('hat')], yes = (...ids: string[]) => p(...ids).says
  expect(lit(all, {})).toEqual([false, false, false, false])
  const one = pressed(all, { sun: 'no' }, 0); expect(one).toEqual({ sun: 'no', ...yes('kite', 'tail') })
  // Only the one that says most is lit. The lesser one takes its place.
  expect(lit(all, one)).toEqual([true, false, false, false]); expect(pressed(all, one, 1)).toEqual({ sun: 'no', ...yes('kite') }); expect(pressed(all, yes('kite'), 0)).toEqual(yes('kite', 'tail'))
  // What two of them say stays until both are taken back.
  const two = pressed(all, one, 2); expect(lit(all, two)).toEqual([true, false, true, false]); expect(pressed(all, two, 0)).toEqual({ sun: 'no', ...yes('ball', 'tail') }); expect(pressed(all, yes('ball', 'tail'), 2)).toEqual({})
  expect(lit(all, { kite: 'no', hat: 'yes' })).toEqual([false, false, false, true])
})

test('only what is nearly certain is offered to confirm', () => { const p = (sure?: number) => ({ name: 'a', says: { a: 'yes' }, sure }), q = p(.9); expect([certain(), certain([p(), p(.89)]), certain([p(.2), q])]).toEqual([undefined, undefined, q]) })
test('a button keeps its place while it is likely', () => {
  const p = (...ids: string[]) => ({ name: ids.join(), says: Object.fromEntries(ids.map(i => [i, 'yes'])) }), names = (before: ReturnType<typeof p>[], next: ReturnType<typeof p>[]) => placed(before.map(keyOf), next).map(x => x.name)
  const [a, b, c, d] = ['a', 'b', 'c', 'd'].map(i => p(i))
  expect(names([], [b, a])).toEqual(['b', 'a']); expect(names([a, b, c], [d, c, a])).toEqual(['a', 'd', 'c'])
  // One whose place is gone moves up. The same things in another order are the same.
  expect(names([a, b, c], [c, d])).toEqual(['c', 'd']); expect(names([a, p('b', 'c')], [d, p('c', 'b')])).toEqual(['d', 'c,b']); expect(names([a], [])).toEqual([])
})
test('a button shows a part of a picture, or all of it', () => { expect(face({ scene: 1, at: 2.5, part: [0, .25, .5, 1] })).toBe('/api/v1/scenes/1/frame?at=2.5&exact=true&part=0,0.25,0.5,1'); expect(face({ scene: 1, at: 2, part: [] })).toBe('/api/v1/scenes/1/frame?at=2&exact=true') })
test('a part for a button has its shape and stays in the picture', () => {
  expect(spanned(.5, .5, 1, 16 / 9)).toEqual([.125, 0, .875, 1]); expect(spanned(.5, .5, .5, 4 / 3)).toEqual([.25, .25, .75, .75])
  expect(spanned(0, 1, .5, 4 / 3)).toEqual([0, .5, .5, 1]); expect(spanned(1, 0, 1, .75)).toEqual([0, 0, 1, .5625])
})

test('a button loses its small picture and the others keep theirs', () => {
  const pictures = [{ scene: 1, at: 2 }], a = { name: 'A', says: { a: 'yes' }, pictures }, b = { name: 'B', says: { b: 'yes' }, pictures }
  const i = undressed({ views: [{ scene: 5, at: 1, likely: [a, b] }, { scene: 5, at: 9 }], how: 'x' }, keyOf(a))
  expect(i.views[0].likely!.map(p => p.pictures)).toEqual([undefined, pictures]); expect(i.views[1]).toEqual({ scene: 5, at: 9 }); expect(i.how).toBe('x')
})
test('one miss is nothing to talk about, and many say why', () => { const e = new Error('The plugin didn’t answer'); expect([1, 2, 5].map(n => trying(e, n))).toEqual(['', 'This takes longer than usual. Trying again.', 'The plugin didn’t answer. Trying again.']) })
