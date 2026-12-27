import { describe, expect, it } from 'vitest'
import { after, changing, fewest, idOf, joined, pair, shows, versioned, wordsOf } from './given'
const r = (scene: number, says = {}, revision = 1) => ({ scene, at: 5, says, revision })
const item = (id: string, name: string, counts?: Record<string, number>, revision?: number) => ({ id, name, tag: null, parents: [], ...(counts ? { counts } : {}), ...(revision == null ? {} : { revision }) })
describe('what was answered before', () => {
  it('has each picture once, also when the list moved', () => expect(joined([r(1), r(2)], [r(2), r(3), r(3)]).map(idOf)).toEqual(['1 5', '2 5', '3 5']))
  it('is changed with the version that was looked at', () => {
    expect(changing({ thing: 'a' }, r(1, {}, 4), { a: 'no' }, [], 'q')).toEqual({ thing: 'a', request: 'q', scene: 1, at: 5, revision: 4, says: { a: 'no' } })
    expect(changing({}, r(1), {}, ['a'], 'q')).toMatchObject({ says: {}, clear: ['a'] })
  })
  it('is afterwards what the plugin says, or else what was asked', () => {
    const one = r(1, { a: 'yes', b: 'no' }, 2)
    expect(after(one, { a: 'no' }, ['b'])).toEqual(r(1, { a: 'no' }, 3))
    expect(after(one, {}, ['a'], { says: { c: 'yes' }, revision: 9 })).toEqual(r(1, { c: 'yes' }, 9))
  })
  it('says in words what is in it', () => expect(shows(r(1, { a: 'yes', b: 'no', c: 'yes' }), k => k.toUpperCase())).toBe('A, C'))
})
describe('a list with numbers', () => {
  const all = [item('a', 'Kites', { yes: 3, no: 0 }), item('b', 'Balls', { yes: 1 }), item('c', 'Hats')]
  it('puts what has the fewest first, and then goes by name', () => { expect(fewest(all, 'yes').map(i => i.id)).toEqual(['c', 'b', 'a']); expect(fewest(all, 'no').map(i => i.id)).toEqual(['b', 'c', 'a']) })
  it('has the words of the plugin', () => { expect(wordsOf(all)).toEqual(['yes', 'no']); expect(wordsOf([all[2]])).toEqual([]) })
  it('sends the version along where there is one', () => {
    const from = { id: 'thing', revision: 'rev' }, a = item('a', 'A', undefined, 2), b = item('b', 'B')
    expect(versioned(from, a, 'q')).toEqual({ request: 'q', thing: 'a', rev: 2 }); expect(versioned({ id: 'thing' }, a, 'q')).toEqual({ request: 'q', thing: 'a' }); expect(versioned(from, b, 'q')).toEqual({ request: 'q', thing: 'b' })
    expect(pair(from, a, b)).toEqual({ from: 'a', into: 'b', fromRevision: 2, intoRevision: 0 }); expect(pair(from, b, a)).toMatchObject({ fromRevision: 0, intoRevision: 2 }); expect(pair({}, a, b)).toEqual({ from: 'a', into: 'b' })
  })
})
