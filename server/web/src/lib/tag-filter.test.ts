import { expect, it } from 'vitest'
import { fitting, none, ONLY, reach, type Tag, type TagChoice } from './tag-filter'
const tag = (id: number, more: Partial<Tag> = {}): Tag => ({ id, name: 't' + id, aliases: [], category: null, scenes: 0, total: 0, moments: 0, performers: 0, parents: [], children: [], ...more })
// 1 and 2 are both above 3, which is above 4; 5 is alone; 6 and 7 go round in a loop.
const all = [
  tag(1, { children: [3], scenes: 0, total: 5 }), tag(2, { children: [3], scenes: 2, total: 6, category: 'Place' }), tag(3, { parents: [1, 2], children: [4], scenes: 3, total: 5, aliases: ['Shore'] }),
  tag(4, { parents: [3], scenes: 2, total: 2, moments: 4 }), tag(5), tag(6, { parents: [7], children: [7], scenes: 1, total: 1 }), tag(7, { parents: [6], children: [6], performers: 1 }),
]
const ids = (c: Partial<TagChoice>) => fitting(all, { ...none(), ...c }).map(t => t.id)
it('nothing chosen lets everything through', () => { expect(ids({})).toEqual([1, 2, 3, 4, 5, 6, 7]); expect(ids({ uses: { own: {} } })).toHaveLength(7) })
it('below and above a tag, also through a shared one, and round a loop without itself', () => {
  expect(ids({ under: [1] })).toEqual([3, 4]); expect(ids({ under: [2] })).toEqual([3, 4]); expect(ids({ above: [4] })).toEqual([1, 2, 3])
  expect(ids({ under: [1], above: [4] })).toEqual([3]); expect(ids({ under: [6] })).toEqual([7]); expect(ids({ under: [5] })).toEqual([])
  expect(ids({ under: [99] })).toEqual([]); expect(reach([1, 3], 'children', new Map(all.map(t => [t.id, t])))).toEqual(new Set([4]))
})
it('scenes with it, scenes only through tags below it and moments are counted apart', () => {
  expect(ids({ uses: { own: { from: 1 } } })).toEqual([2, 3, 4, 6]); expect(ids({ uses: { own: { to: 0 }, below: { from: 1 } } })).toEqual([1])
  expect(ids({ uses: { below: { from: 2, to: 4 } } })).toEqual([2, 3]); expect(ids({ uses: { moments: { from: 4, to: 4 } } })).toEqual([4])
})
it('kinds and categories go together', () => {
  const of = Object.fromEntries(Object.keys(ONLY).map(k => [k, ids({ only: [k] })]))
  expect(of).toEqual({ moments: [4], unused: [5], once: [6], top: [1, 2], loose: [5], many: [3], nocat: [1, 3, 4, 5, 6, 7], alias: [3], noalias: [1, 2, 4, 5, 6, 7] })
  expect(ids({ cats: ['Place', ''], only: ['top'] })).toEqual([1, 2]); expect(ids({ cats: ['Place'] })).toEqual([2]); expect(ids({ only: ['not known'] })).toEqual([])
})
