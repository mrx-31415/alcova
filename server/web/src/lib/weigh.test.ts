import { expect, test } from 'vitest'
import { addGroup, blank, choose, closeGroup, parts, question, target } from './filter'
import { against, petals, areas, inside, long, tightest, weigh } from './weigh'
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
test('the areas of two and three circles add up to what each part has alone', () => {
  // Made of single things: which of the three each one fits.
  const things = ['0', '0', '0', '1', '2', '2', '01', '01', '02', '12', '012', '012', '012'], fit = (...is: number[]) => things.filter(t => is.every(i => t.includes(String(i)))).length
  const three = [0, 1, 2].map(i => ({ alone: fit(i), more: fit(...[0, 1, 2].filter(x => x !== i)) - fit(0, 1, 2) }))
  expect(areas(three, fit(0, 1, 2))).toEqual({ '0': 3, '1': 1, '2': 2, '01': 2, '02': 1, '12': 1, '012': 3 })
  // The one in the middle is off: the first and the last are left, in their own places.
  const two = [{ alone: fit(0), more: fit(2) - fit(0, 2) }, { alone: fit(1) }, { alone: fit(2), more: fit(0) - fit(0, 2) }], found = areas(two, fit(0, 2))
  expect(found).toEqual({ '0': 5, '2': 3, '02': 4 }); expect(found['0'] + found['02']).toBe(fit(0))
  expect(areas([{ alone: 5, more: 90 }, { alone: 7 }], 5)).toEqual({ '0': 5 }); expect(areas([{ alone: 5 }, { alone: 7 }], 100)).toEqual({})
  // Counted a moment apart, a library that changes can't give less than nothing.
  expect(areas([{ alone: 1, more: 0 }, { alone: 3, more: 0 }], 2)).toEqual({ '0': 0, '1': 1, '01': 2 })
})
test('a group is drawn by itself, whatever is around it and however its parts go together', () => {
  const v = blank(); v.q = 'kite'; v.sets[0].fav = true
  addGroup(v); choose(target(v), T(1), false); choose(target(v), T(2), false); target(v).not = true
  addGroup(v); for (const i of [3, 4, 5, 6]) choose(target(v), T(i), false); closeGroup(v)
  const [g, ...more] = inside(v); expect(more).toEqual([]); expect(g.at).toBe('0/group:1'); expect(g.parts.map(p => p.key)).toEqual(['tags:1', 'tags:2', 'group:2'])
  const four = { any: [has(3), has(4), has(5), has(6)] }
  expect(question(g.whole)).toMatchObject({ filter: { all: [has(1), has(2), four] }, q: '' }); expect(question(g.parts[0].alone).filter).toEqual({ all: [has(1)] }); expect(question(g.parts[2].without!).filter).toEqual({ all: [has(1), has(2)] })
  // One of its parts is off: it is still drawn, but counts for nothing.
  parts(parts(v.sets[0]).find(p => p.group)!.group!)[0].turn!(); const [h] = inside(v); expect(h.parts[0].without).toBeUndefined(); expect(question(h.whole).filter).toEqual({ all: [has(2), four] })
})
const p = (name: string, alone: number, more?: number) => ({ name, alone, more })
test('one part against the others: takes the one that keeps the most away, and the first of those that keep as many', () => {
  expect(against([p('a', 50, 0), p('b', 90, 4), p('c', 70, 2), p('d', 60, 4)], 0)).toEqual({ one: p('b', 90, 4), rest: { alone: 4, more: 90 } })
  expect(areas([{ alone: 90, more: 4 }, { alone: 4, more: 90 }], 0)).toEqual({ 0: 90, 1: 4, '01': 0 })
  expect(against([p('a', 50, 0), p('b', 90, 0)], 0)!.one.name).toBe('a')
})
test('one part against the others: leaves out what is switched off, and needs two that count', () => {
  expect(against([p('a', 50), p('b', 90, 4), p('c', 70, 2)], 1)).toEqual({ one: p('b', 90, 4), rest: { alone: 5, more: 89 } }); expect(against([p('a', 50), p('b', 90, 4)], 1)).toBeNull()
})
test('petals stand evenly around a middle that all of them cover, and leave each other an edge for the name', () => {
  for (const n of [3, 4, 5, 6, 7]) {
    const all = petals(n, 100, 50, 46, 30); expect(all).toHaveLength(n)
    for (const [i, p] of all.entries()) {
      expect(Math.hypot(p.x - 100, p.y - 50)).toBeCloseTo(30)
      // The end of the free edge is where the next circle begins.
      const next = all[(i + 1) % n], end = [p.x + 46 * Math.cos(p.turn + p.free), p.y + 46 * Math.sin(p.turn + p.free)]; expect(Math.hypot(end[0] - next.x, end[1] - next.y)).toBeCloseTo(46)
    }
  }
  expect(petals(3, 0, 0, 46, 30)[0].y).toBeCloseTo(-30); const [a] = petals(4, 0, 0, 46, 30); expect(a.x).toBeCloseTo(-a.y)
})

test('counts a part of a group about one file as one file too, and draws no circles of it', () => {
  const v = blank(); addGroup(v); const g = v.sets[0].groups![0]; g.mode = 'file'
  g.conds = ['mp4', 'mkv'].map(value => ({ field: 'container', op: 'any', value: [value], text: value }))
  const is = (x: string) => ({ field: 'container', op: 'any', value: [x] })
  expect(weigh(v).filter(w => !w.top).map(w => question(w.alone).filter)).toEqual([{ all: [{ file: { all: [is('mp4')] } }] }, { all: [{ file: { all: [is('mkv')] } }] }]); expect(inside(v)).toEqual([])
})
