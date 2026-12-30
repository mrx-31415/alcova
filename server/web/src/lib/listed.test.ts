import { describe, expect, it } from 'vitest'
import { besides, byTag, itemOf, leaves, maybe, named, nearest, pairs, pathOf } from './listed'
import { treeOf } from './tag-tree'
const tag = (id: number, name: string, parents: number[] = [], aliases: string[] = []) => ({ id, name, parents, aliases })
const item = (id: string, name: string, tag: number | null = null, parents: string[] = []) => ({ id, name, tag, parents })
const tags = [tag(1, 'Clothes'), tag(2, 'Hats', [1]), tag(3, 'Red hat', [2, 9], ['Crimson cap']), tag(9, 'Red'), tag(7, 'Round', [8]), tag(8, 'Loop', [7])]
const m = new Map(tags.map(t => [t.id, t]))
describe('a list whose items can stand for tags', () => {
  it('reads what the plugin names, and nothing else', () => {
    expect(itemOf({ c: 5, n: 'A', t: 3, up: ['x'] }, { id: 'c', name: 'n', tag: 't', parents: 'up' })).toEqual(item('5', 'A', 3, ['x']))
    expect(itemOf({ c: 'a', n: 'A', t: null }, { id: 'c', name: 'n', tag: 't', parents: 'up' })).toEqual(item('a', 'A')); expect(itemOf({ c: 'a', n: 'A', t: 3 }, { id: 'c', name: 'n' })).toEqual(item('a', 'A'))
  })
  it('has a few words about each', () => { const at = { id: 'c', name: 'n', note: 'w' }; expect(itemOf({ c: 'a', n: 'A', w: '3 yes' }, at).note).toBe('3 yes'); expect(itemOf({ c: 'a', n: 'A' }, at)).toEqual(item('a', 'A')) })
  it('knows what was said of each', () => { const at = { id: 'c', name: 'n', marks: [{ field: 'part' }, { field: 'old' }] }; expect(itemOf({ c: 'a', n: 'A', part: true, old: false }, at).marks).toEqual(['part']); expect(itemOf({ c: 'a', n: 'A' }, at)).toEqual(item('a', 'A')) })
  it('has what is needed to change it', () => {
    const at = { id: 'c', name: 'n', about: 'd', revision: 'r', counts: 'k', away: { field: 'gone' } }
    expect(itemOf({ c: 'a', n: 'A', d: 'All of it', r: 4, k: { yes: 2 }, gone: true }, at)).toEqual({ ...item('a', 'A'), about: 'All of it', revision: 4, counts: { yes: 2 }, away: true })
    expect(itemOf({ c: 'a', n: 'A', gone: false }, at)).toEqual({ ...item('a', 'A'), about: '', revision: 0 })
  })
  it('knows which are wanted without a tag', () => { const at = { id: 'c', name: 'n', alone: 'a' }; expect(itemOf({ c: 'a', n: 'A', a: true }, at).alone).toBe(true); expect(itemOf({ c: 'a', n: 'A', a: false }, at)).toEqual(item('a', 'A')) })
  it('goes by the name of its tag, while that is there', () => expect(named([item('a', 'Old', 2), item('b', 'Gone', 404), item('c', 'Mine')], m).map(i => i.name)).toEqual(['Hats', 'Gone', 'Mine']))
  it('passes over tags that are gone', () => { const odd = new Map([[1, tag(1, 'A', [404])]]); expect(nearest(1, odd, new Map())).toEqual([]); expect(pathOf(1, odd)).toBe(''); expect(pathOf(404, odd)).toBe('') })
  it('is under the nearest tags above that have an item, also through ones without', () => {
    const l = [item('a', 'Clothes', 1), item('b', 'Red hat', 3), item('c', 'Red', 9), item('d', 'Mine', null, ['a', 'gone'])]
    expect(nearest(3, m, byTag(l)).sort()).toEqual(['a', 'c'])
    const t = leaves(l, m); expect(t.get('b')!.parents.sort()).toEqual(['a', 'c']); expect(t.get('a')!.children.sort()).toEqual(['b', 'd']); expect(t.get('d')!.parents).toEqual(['a'])
    // With an item for the tag between, it is under that one.
    expect(leaves([...l, item('e', 'Hats', 2)], m).get('b')!.parents.sort()).toEqual(['c', 'e'])
    expect(nearest(7, m, byTag([item('r', 'Round', 7)]))).toEqual([]); expect(nearest(404, m, new Map())).toEqual([])
  })
  it('finds what may be the same, and never takes it for granted', () => {
    expect(maybe(tags[2], [item('x', 'crimson cap'), item('y', ' RED HAT ')])).toEqual({ item: item('y', ' RED HAT '), exact: true })
    expect(maybe(tags[2], [item('x', 'crimson cap')])?.exact).toBe(false); expect(maybe(tags[2], [item('y', 'Red hat', 4)])).toBeUndefined()
    expect(pairs([item('a', 'hats'), item('b', 'Red', 9), item('c', 'red'), item('d', 'New')], tags).map(p => [p.item.id, p.tag.id])).toEqual([['a', 2]])
    expect(pairs([item('a', 'hats')], [...tags, tag(20, 'HATS')])).toEqual([])
  })
  it('offers what one could be kept apart from: those beside it first, and none above or below it', () => {
    const l = [item('a', 'Clothes', 1), item('b', 'Hats', 2), item('c', 'Red hat', 3), item('d', 'Shoes', null, ['a']), item('e', 'Boots', null, ['d']), item('f', 'Mine')], ids = (id: string) => { const r = besides(id, l, m); return [r.near.map(i => i.id), r.other.map(i => i.id)] }
    expect(ids('b')).toEqual([['d'], ['e', 'f']]); expect(ids('e')).toEqual([[], ['b', 'f', 'c']]); expect(ids('a')).toEqual([[], ['f']]); expect(ids('f')[0]).toEqual([]); expect(ids('gone')[0]).toEqual([])
    const at = { id: 'c', name: 'n', apart: { field: 'x' } }; expect(itemOf({ c: 'a', n: 'A', x: ['b'] }, at).apart).toEqual(['b']); expect(itemOf({ c: 'a', n: 'A' }, at).apart).toEqual([])
    // Two that are each under the other, which a plugin could say.
    expect(besides('x', [item('x', 'X', null, ['y']), item('y', 'Y', null, ['x'])], m)).toEqual({ near: [], other: [] })
  })
  it('says where a tag is', () => { expect(pathOf(3, m)).toBe('Clothes › Hats'); expect(pathOf(1, m)).toBe(''); expect(pathOf(7, m)).toBe('Loop') })
  it('makes rows: closed at first, all open when narrowed, with what is above', () => {
    const t = leaves([item('a', 'Clothes', 1), item('b', 'Red hat', 3), item('c', 'Red', 9)], m), order = (a: { name: string }, b: { name: string }) => a.name.localeCompare(b.name), how = { narrowed: false, open: [] as string[], bycat: false, order }
    expect(treeOf(t, new Set(t.keys()), how).map(r => [r.t!.id, r.depth, r.kids])).toEqual([['a', 0, 1], ['c', 0, 1]])
    expect(treeOf(t, new Set(t.keys()), { ...how, open: ['a'] }).map(r => r.key)).toEqual(['/a', '/a/b', '/c'])
    expect(treeOf(t, new Set(['b']), { ...how, narrowed: true }).map(r => [r.key, r.dim])).toEqual([['/a', true], ['/a/b', false], ['/c', true], ['/c/b', false]])
  })
})
