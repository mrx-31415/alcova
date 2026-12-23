import { expect, test } from 'vitest'
import { addGroup, blank, choose, closeGroup, parts, question, target } from './filter'
import { long, tightest, weigh } from './weigh'
const T = (id: number) => ({ kind: 'tags' as const, id, name: 'T' + id }), has = (id: number) => ({ field: 'tags', op: 'any', value: [id], children: true })
const fav = { field: 'my.favorite', op: 'eq', value: true }
test('each part is counted alone and left out, also in groups and those turned around', () => {
  const v = blank(); v.sets[0].fav = true; choose(v.sets[0], T(9), true)
  addGroup(v); choose(target(v), T(1), false); choose(target(v), T(2), false); target(v).not = true; closeGroup(v)
  const before = JSON.stringify(v), group = { not: { any: [has(1), has(2)] } }, all = weigh(v), of = (at: string) => all.find(w => w.at === at)!
  const alone = (at: string) => question(of(at).alone).filter, without = (at: string) => question(of(at).without!).filter
  expect(all.map(w => [w.at, w.top])).toEqual([['0/tags:9', true], ['0/fav', true], ['0/group:1', true], ['0/group:1/tags:1', false], ['0/group:1/tags:2', false]])
  expect(alone('0/tags:9')).toEqual({ all: [{ not: has(9) }] }); expect(without('0/tags:9')).toEqual({ all: [fav, group] })
  expect(alone('0/group:1')).toEqual({ all: [group] }); expect(without('0/group:1')).toEqual({ all: [{ not: has(9) }, fav] })
  // Inside a group turned around it is the part itself that is counted, not its opposite.
  expect(alone('0/group:1/tags:1')).toEqual({ all: [has(1)] }); expect(without('0/group:1/tags:1')).toEqual({ all: [{ not: has(9) }, fav, { not: { any: [has(2)] } }] })
  expect(JSON.stringify(v)).toBe(before)
})
test('what is off is still counted alone, and the search is a part too', () => {
  const v = blank(); v.q = 'kite'; v.sets[0].fav = true; choose(v.sets[0], T(1), false); parts(v.sets[0])[0].turn!()
  addGroup(v); choose(target(v), T(2), false); const g = target(v); closeGroup(v); parts(g)[0].turn!()
  const all = weigh(v), of = (at: string) => all.find(w => w.at === at)
  expect(of('0/tags:1')!.without).toBeUndefined(); expect(question(of('0/tags:1')!.alone)).toMatchObject({ filter: { all: [has(1)] }, q: '' })
  expect(of('0/group:1')).toBeUndefined(); expect(question(of('0/group:1/tags:2')!.alone).filter).toEqual({ all: [has(2)] })
  expect(question(of('q')!.alone)).toMatchObject({ filter: null, q: 'kite' }); expect(question(of('q')!.without!)).toMatchObject({ filter: { all: [fav] }, q: '' })
})
test('bars grow by a step for each ten times more, and only one part can be the tightest', () => {
  expect([long(0, 100), long(5, 0), long(100, 100), long(200, 100)]).toEqual([0, 0, 1, 1])
  expect(long(12, 12000)).toBeGreaterThan(.25); expect(long(120, 12000) - long(12, 12000)).toBeCloseTo(long(1200, 12000) - long(120, 12000), 1)
  const w = (at: string, more?: number, top = true) => ({ at, top, more })
  expect(tightest([w('a', 3), w('b', 9), w('c', 50, false), w('d')])).toBe('b')
  expect([tightest([w('a', 9)]), tightest([w('a', 9), w('b', 9)]), tightest([w('a', 0), w('b', -4)]), tightest([])]).toEqual([null, null, null, null])
})
