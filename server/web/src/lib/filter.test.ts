import { describe, expect, it } from 'vitest'
import { addGroup, around, blank, choose, chosen, cleared, closeGroup, dropGroup, groups, say, switchedOff, target, none, node, parts, question, tidy, joined, each, either, loosen, type Chip, type Choice, type Joined, type Part, type View, whole } from './filter'
const make = (f: (s: Choice) => void) => { const s = none(); f(s); return s }
const tag = (id: number, not = false) => ({ kind: 'tags' as const, id, name: 't' + id, not })
describe('a set as a question', () => {
  it('wants all tags, or any of them', () => {
    const s = make(s => (s.chips = [tag(1), tag(2), tag(3, true)])), is = (v: number[]) => ({ field: 'tags', op: 'any', value: v, children: true })
    expect(node(s)).toEqual({ all: [is([1]), is([2]), { not: is([3]) }] })
    s.any.tags = true
    expect(node(s)).toEqual({ all: [is([1, 2]), { not: is([3]) }] })
    expect(node(s, 'tags')).toEqual({ all: [{ not: is([3]) }] })
  })
  it('counts several studios as any of them, and never asks for what is below a performer', () => {
    const p = make(s => (s.chips = [{ kind: 'performers.tags', id: 4, name: 'Tall', not: false }, { kind: 'performers.tags', id: 5, name: 'New', not: true }])), of = (v: number) => ({ field: 'performers.tags', op: 'any', value: [v], children: true })
    expect(node(p).all).toEqual([of(4), { not: of(5) }]); expect(parts(p)[0].text).toBe('Performer with Tall')
    const s = make(s => (s.chips = [{ kind: 'studio', id: 1, name: 'a', not: false }, { kind: 'studio', id: 2, name: 'b', not: false }, { kind: 'performers', id: 3, name: 'c', not: false }]))
    expect(node(s).all).toEqual([{ field: 'performers', op: 'any', value: [3], children: false }, { field: 'studio', op: 'any', value: [1, 2], children: true }])
    const f = make(s => (s.chips = [{ kind: 'folder', id: '1/films', name: 'films', not: false }, { kind: 'folder', id: '1/new', name: 'new', not: false }, { kind: 'folder', id: '2', name: 'more', not: true }]))
    expect(node(f).all).toEqual([{ field: 'folder', op: 'any', value: ['1/films', '1/new'], children: true }, { not: { field: 'folder', op: 'any', value: ['2'], children: true } }]); expect(parts(f)[0].text).toBe('Folder: films')
    // A scene can be in several collections, so two mean both, unless any is enough.
    const k = make(s => (s.chips = [{ kind: 'collections', id: 4, name: 'Kites', not: false }, { kind: 'collections', id: 5, name: 'Tides', not: false }])), in1 = (value: number[]) => ({ field: 'collections', op: 'any', value, children: false })
    expect(node(k).all).toEqual([in1([4]), in1([5])]); k.any.collections = true; expect(node(k).all).toEqual([in1([4, 5])]); expect(parts(k)[0].text).toBe('Collection: Kites')
  })
  it('includes the last minute, year and half star of a range', () => {
    const s = make(s => (s.r = { min: ['10', '20'], year: ['2019', '2020'], stars: ['7', '9'] }))
    expect(node(s).all).toEqual([['duration', 'gte', 600], ['duration', 'lt', 1260], ['date', 'gte', '2019'], ['date', 'lt', '2021'], ['my.rating', 'gte', 70], ['my.rating', 'lt', 100]].map(([field, op, value]) => ({ field, op, value })))
  })
  it('asks about a moment of its own: its length, where it starts, and what it has', () => {
    const s = make(s => { s.r = { mlen: ['5', '30'], mat: ['2', '3'] }; s.chips = [{ kind: 'm.has', id: 'end', name: 'An end', not: false }, { kind: 'm.has', id: 'title', name: 'A title', not: true }] })
    expect(node(s).all).toEqual([{ field: 'moment.length', op: 'gte', value: 5 }, { field: 'moment.length', op: 'lte', value: 30 }, { field: 'moment.seconds', op: 'gte', value: 120 }, { field: 'moment.seconds', op: 'lt', value: 240 },
      { not: { field: 'moment.length', op: 'is_null' } }, { field: 'moment.title', op: 'is_null' }])
    expect(parts(s).map(p => p.text)).toEqual(['Moment with an end', 'Moment with a title', 'Moment length 5 to 30 s', 'Moment starts at 2 to 3 min'])
  })
  it('asks about any field, and a condition turns around and goes like a chip', () => {
    const s = make(s => (s.conds = [{ field: 'title', op: 'contains', value: 'rain', text: 'Title contains “rain”' }, { field: 'cover', op: 'is_null', text: 'Cover is there', invert: true }]))
    expect(node(s).all).toEqual([{ field: 'title', op: 'contains', value: 'rain' }, { not: { field: 'cover', op: 'is_null' } }])
    const [title, cover] = parts(s)
    expect([title.text, cover.not]).toEqual(['Title contains “rain”', false])
    s.conds![0].not = true
    expect((node(s).all as unknown[])[0]).toEqual({ not: { field: 'title', op: 'contains', value: 'rain' } })
    s.conds![1].not = true
    expect((node(s).all as unknown[])[1]).toEqual({ field: 'cover', op: 'is_null' })
    cover.drop()
    expect(s.conds).toHaveLength(1)
  })
  it('asks for one performer who fits everything', () => {
    const s = make(s => { s.r = { wage: ['', '29'], wcup: ['0', ''] }; s.chips = [{ kind: 'w.type', id: 'Natural', name: 'Natural', not: false }, { kind: 'w.butt', id: 'Small', name: 'Small', not: true }] })
    expect(node(s).all).toEqual([{ performer: { in: { type: ['Natural'] }, out: { butt: ['Small'] }, age: [null, 29], cup: [0, null] } }])
  })
  it('finds what is missing, and the rest', () => {
    const s = make(s => { s.height = 1080; s.unplayed = true; s.fav = true; s.chips = [{ kind: 'missing', id: 'studio', name: 'Studio', not: false }, { kind: 'missing', id: 'date', name: 'Date', not: true }] })
    expect(node(s).all).toEqual([{ field: 'height', op: 'gte', value: 1080 }, { field: 'my.plays', op: 'eq', value: 0 }, { field: 'my.favorite', op: 'eq', value: true }, { any: [{ field: 'studio', op: 'is_null' }] }, { not: { field: 'date', op: 'is_null' } }])
  })
})
describe('what is shown as chosen', () => {
  it('says it in words, and each can be taken away or turned around', () => {
    const s = make(s => { s.chips = [tag(1), { kind: 'missing', id: 'date', name: 'Date', not: false }, { kind: 'w.type', id: 'Fake', name: 'Fake', not: true }]; s.r = { min: ['5', ''], year: ['', '2020'], wcup: ['4', '5'], whips: ['', ''] }; s.height = 2000; s.unplayed = true; s.fav = true })
    expect(parts(s).map(p => p.text)).toEqual(['t1', 'Missing: Date', 'Performer: Fake', 'Length 5 min or more', 'Year up to 2020', 'Performer’s cup D to DD / E', '4K', 'Not watched yet', 'Favourites'])
    s.chips[0].not = true; expect(parts(s)[0].not).toBe(true)
    while (parts(s).length) parts(s)[0].drop()
    expect(s).toEqual({ ...none(), r: { whips: ['', ''] } })
    s.height = 720
    expect(parts(s)[0].text).toBe('720p or better')
  })
  it('chooses, turns around and takes away', () => {
    const s = none(), c = { kind: 'tags' as const, id: 1, name: 'a' }
    choose(s, c, false); expect(s.chips[0].not).toBe(false)
    choose(s, c, true); expect(s.chips).toEqual([{ ...c, not: true }])
    choose(s, c, true); expect(s.chips).toEqual([])
  })
})
it('keeps an imported condition intact until its chip is removed', () => {
  const v = blank(), filter = { field: 'organized', op: 'eq', value: true }
  v.sets[0].saved = { name: 'Ready', filter }
  v.desc = false
  expect(question(v)).toMatchObject({ filter: { all: [filter] }, desc: false })
  parts(v.sets[0])[0].drop()
  expect(question(v).filter).toBeNull()
})

describe('sets joined by or', () => {
  it('asks nothing, one thing, or either', () => {
    const v = blank()
    expect(question(v)).toEqual({ filter: null, q: '', sort: 'date', desc: true, seed: 7 })
    v.sets[0].unplayed = true; v.sort = 'title'
    expect(question(v)).toMatchObject({ filter: { all: [{ field: 'my.plays' }] }, desc: false })
    v.sets.push(none(), make(s => (s.fav = true)))
    expect(chosen(v)).toHaveLength(2)
    expect((question(v).filter as { any: unknown[] }).any).toHaveLength(2)
  })
  it('drops empty ones, but not the one being edited', () => {
    const v = blank(); v.sets[0].fav = true; v.sets.push(none(), none()); v.cur = 2
    tidy(v); expect([v.sets.length, v.cur]).toEqual([2, 1])
    tidy(v); expect(v.sets.length).toBe(2)
    const one = blank(); tidy(one); expect(one.sets.length).toBe(1)
  })
})

it('uses field defaults until the direction is overridden', () => {
  for (const [sort, desc] of [['title', false], ['date', true]] as const) {
    const v = blank(sort)
    v.q = 'seaside'
    expect(question(v)).toMatchObject({ sort, desc, q: 'seaside' })
    v.desc = !desc
    expect(question(v)).toMatchObject({ sort, desc: !desc, q: 'seaside' })
  }
})

it('clearing takes away what is chosen, and keeps the words and the order', () => {
  const v = { ...blank('title'), q: 'boat', desc: true, seed: 3 }
  v.sets[0].fav = true; v.sets.push({ ...none(), unplayed: true }); v.cur = 1
  expect(cleared(v)).toEqual({ ...blank('title'), q: 'boat', desc: true, seed: 3 })
})
it('a tag and a performer with one name are told apart', () => {
  const s = none()
  choose(s, { kind: 'tags', id: 1, name: 'Harbour' }, false); choose(s, { kind: 'performers', id: 1, name: 'Harbour' }, false)
  s.conds = [{ field: 'x', op: 'eq', text: 'Same' }, { field: 'y', op: 'eq', text: 'Same' }]
  expect(new Set(parts(s).map(p => p.key)).size).toBe(4)
  parts(s)[0].drop(); expect(parts(s).map(p => p.key)).toEqual(['performers:1', 'cond:0', 'cond:1'])
})

describe('groups', () => {
  const tag = (id: number) => ({ kind: 'tags' as const, id, name: 'T' + id })
  const has = (id: number) => ({ field: 'tags', op: 'any', value: [id], children: true })
  /** (T1 or T2) and not (T3 and T4 and a length of 5 to 30 minutes) */
  function both() {
    const v = blank()
    addGroup(v); choose(target(v), tag(1), false); choose(target(v), tag(2), false); closeGroup(v)
    addGroup(v); const g = target(v); g.mode = undefined; g.not = true; choose(g, tag(3), false); choose(g, tag(4), false); g.r.min = ['5', '30']; closeGroup(v)
    return v
  }
  const length = [{ field: 'duration', op: 'gte', value: 300 }, { field: 'duration', op: 'lt', value: 1860 }]
  it('ask for exactly what was built, and say it', () => {
    const v = both()
    expect(question(v).filter).toEqual({ all: [{ any: [has(1), has(2)] }, { not: { all: [has(3), has(4), ...length] } }] })
    expect(parts(v.sets[0]).map(p => (p.not ? 'not ' : '') + p.text)).toEqual(['(T1 or T2)', 'not (T3 and T4 and Length 5 to 30 min)'])
    v.sets[0].groups!.at(-1)!.not = false; expect(node(v.sets[0]).all).toContainEqual({ all: [has(3), has(4), ...length] })
    parts(v.sets[0])[0].drop(); expect(parts(v.sets[0]).map(p => p.key)).toEqual(['group:2'])
  })
  it('keep the two ends of a range together when any part is enough, and two ranges on one field apart', () => {
    const v = blank(); addGroup(v); const g = target(v)
    g.r.min = ['5', '30']; g.conds = [{ field: 'duration', op: 'gte', value: 7200, text: 'Length at least 120 min' }]; choose(g, tag(9), true)
    expect(question(v).filter).toEqual({ all: [{ any: [{ not: has(9) }, { all: length }, { field: 'duration', op: 'gte', value: 7200 }] }] })
    expect(say(g)).toBe('(not T9 or Length 5 to 30 min or Length at least 120 min)')
  })
  it('go inside each other, and what is being changed stays the same one when others go', () => {
    const v = both(), [first, second] = v.sets[0].groups!
    v.at = second.id; addGroup(v); const inner = target(v); inner.fav = true
    expect(groups(v.sets[0]).map(([g, depth]) => [g.id, depth])).toEqual([[1, 1], [2, 1], [3, 2]])
    dropGroup(v, first.id!); expect(target(v)).toBe(inner)
    expect(question(v).filter).toEqual({ all: [{ not: { all: [has(3), has(4), ...length, { any: [{ field: 'my.favorite', op: 'eq', value: true }] }] } }] })
    expect(say(second)).toBe('(T3 and T4 and Length 5 to 30 min and Favourites)')
    dropGroup(v, second.id!); expect([v.at, target(v) === v.sets[0], question(v).filter]).toEqual([undefined, true, null])
  })
  it('ask for nothing while empty, and go when they are left so', () => {
    const v = blank(); v.sets[0].fav = true; addGroup(v); addGroup(v)
    expect(question(v).filter).toEqual({ all: [{ field: 'my.favorite', op: 'eq', value: true }] }); expect(parts(v.sets[0])).toHaveLength(1)
    closeGroup(v); expect([v.at, v.sets[0].groups]).toEqual([undefined, []])
  })
  it('are counted within the rest of the filter', () => {
    const v = both(); choose(v.sets[0], tag(5), false)
    expect(around(v)).toEqual(node(v.sets[0]))
    v.at = 1; expect(around(v)).toEqual({ all: [has(5), { not: { all: [has(3), has(4), ...length] } }] })
    v.at = 2; expect(around(v)).toEqual({ all: [has(5), { any: [has(1), has(2)] }, has(3), has(4), ...length] })
    addGroup(v); expect(around(v, 'tags')).toEqual({ all: [has(5), { any: [has(1), has(2)] }] })
  })
})

describe('switching parts off', () => {
  const T = (id: number) => ({ kind: 'tags' as const, id, name: 'T' + id }), has = (id: number) => ({ field: 'tags', op: 'any', value: [id], children: true })
  const turn = (s: Choice, text: string) => parts(s).find(p => p.text === text)!.turn!()
  it('is as if they had never been chosen, also in a group with any and in one turned around, and all of it comes back', () => {
    const v = blank(), s = v.sets[0]
    choose(s, T(1), false); s.r.min = ['30', '5']; s.height = 720; s.unplayed = s.fav = true; s.saved = { name: 'Mine', filter: { field: 'id', op: 'any', value: [3] } }; s.conds = [{ field: 'size', op: 'between', value: [9, 1], text: 'Size' }]
    addGroup(v); choose(target(v), T(2), false); choose(target(v), T(3), false); target(v).not = true; closeGroup(v)
    const before = JSON.parse(JSON.stringify(v)), all = question(v)
    expect(parts(s).filter(p => p.wrong).map(p => p.text)).toEqual(['Length 30 to 5 min', 'Size'])
    for (const t of ['T1', 'Length 30 to 5 min', '720p or better', 'Not watched yet', 'Favourites', 'Mine', 'Size']) turn(s, t)
    expect(question(v).filter).toEqual({ all: [{ not: { any: [has(2), has(3)] } }] }); expect(switchedOff(s)).toHaveLength(7)
    const g = s.groups![0]; turn(g, 'T2'); expect(question(v).filter).toEqual({ all: [{ not: { any: [has(3)] } }] }); expect(say(g)).toBe('T3')
    turn(g, 'T3'); expect(question(v).filter).toBeNull(); expect(say(g)).toBe('(nothing, all of it is off)'); expect(chosen(v)).toHaveLength(1)
    expect(question(whole(v))).toEqual(all); expect(JSON.parse(JSON.stringify(whole(v)))).toEqual(before)
    turn(s, 'Mine'); turn(g, 'T2'); parts(s).find(p => p.group)!.turn!(); expect(question(v).filter).toEqual({ all: [{ field: 'id', op: 'any', value: [3] }] }); closeGroup(v); expect(s.groups).toHaveLength(1)
  })
  it('is forgotten for a part that is taken away, and one of two sets can be off', () => {
    const v = blank(), s = v.sets[0]; s.fav = true; s.unplayed = true; s.height = 720; s.r.year = ['2020', '']; s.saved = { name: 'Mine', filter: {} }
    for (const p of parts(s)) p.turn!()
    for (const p of parts(s)) p.drop()
    expect([parts(s), s.away]).toEqual([[], []]); s.fav = true; expect(parts(s)[0].off).toBe(false)
    v.sets.push({ ...none(), unplayed: true }); expect(question(v).filter).toHaveProperty('any'); parts(v.sets[1])[0].turn!(); expect(question(v).filter).toEqual({ all: [{ field: 'my.favorite', op: 'eq', value: true }] })
  })
  it('knows dates that are the wrong way round too', () => {
    const s = none(); s.conds = [{ field: 'date', op: 'between', value: ['2021-01-01', '2020-01-01'], text: 'Date' }, { field: 'date', op: 'between', value: ['2020-01-01', '2020-01-01'], text: 'Day' }]
    expect(parts(s).map(p => !!p.wrong)).toEqual([true, false])
  })
})

describe('the tags of the scene a moment is in', () => {
  it('are asked for apart from its own', () => {
    const s = none(); s.chips = [{ kind: 'tags', id: 1, name: 'Kite', not: false }, { kind: 'scene.tags', id: 2, name: 'Sunset', not: false }, { kind: 'scene.tags', id: 1, name: 'Kite', not: true }]
    const is = (field: string, id: number) => ({ field, op: 'any', value: [id], children: true })
    expect(node(s)).toEqual({ all: [is('tags', 1), is('scene.tags', 2), { not: is('scene.tags', 1) }] })
    expect(node(s, 'scene.tags')).toEqual({ all: [is('tags', 1), { not: is('scene.tags', 1) }] })
    expect(parts(s).map(p => p.text)).toEqual(['Kite', 'Scene: Sunset', 'Scene: Kite'])
  })
})

it('says between what is chosen what the question asks', () => {
  const chip = (kind: Chip['kind'], id: number, not = false): Chip => ({ kind, id, name: kind + id, not }), said = (j: Joined): string => j.all.map(x => ('all' in x ? `(${said(x)})` : x.text)).join(` ${j.by} `)
  const set = (chips: Chip[], more: Partial<Choice> = {}): Choice => ({ ...none(), chips, ...more })
  // Both tags have to fit, but a scene has one studio, so any of those will do, wherever they were chosen.
  expect(said(joined(set([chip('studio', 1), chip('tags', 1), chip('studio', 2), chip('tags', 2)])))).toBe('(studio1 or studio2) and tags1 and tags2')
  expect(said(joined(set([chip('tags', 1), chip('tags', 2), chip('performers', 1)], { any: { tags: true } })))).toBe('(tags1 or tags2) and performers1')
  expect(said(joined(set([chip('studio', 1), chip('studio', 2)])))).toBe('studio1 or studio2')
  // It stays together when a group comes after it.
  expect(said(joined(set([chip('studio', 1), chip('studio', 2)], { groups: [none()] })))).toBe('(studio1 or studio2)')
  expect(say(set([chip('studio', 1), chip('studio', 2), chip('tags', 1)]))).toBe('((studio1 or studio2) and tags1)')
  // What is left out is left out for each.
  expect(said(joined(set([chip('studio', 1, true), chip('studio', 2, true)])))).toBe('studio1 and studio2')
  // In a group where any is enough, what is asked of one performer stays together.
  expect(said(joined(set([chip('studio', 1), chip('tags', 1), chip('studio', 2)], { mode: 'any' })))).toBe('studio1 or studio2 or tags1')
  expect(said(joined(set([chip('tags', 1), chip('w.hair', 1), chip('w.hair', 2)], { mode: 'any', r: { wage: ['20', ''] } })))).toBe('tags1 or ((Performer: w.hair1 or Performer: w.hair2) and Performer’s age 20 or more)')
  expect(joined(none()).all).toEqual([])
})

describe('turning the word between two', () => {
  const T = (id: number, not = false): Chip => ({ kind: 'tags', id, name: 'T' + id, not }), start = (f: (s: Choice) => void) => { const v = blank(); f(v.sets[0]); return v }
  const part = (s: Choice, text: string) => { const find = (j: Joined): Part | Joined | undefined => j.all.find(x => ('all' in x ? find(x) : x.text === text)); return find(joined(s, parts(s)))! }
  const all = (v: View) => say(v.sets[0]), turn = (v: View, a: string, b?: string) => either(v, v.sets[0], part(v.sets[0], a), b ? part(v.sets[0], b) : undefined)
  it('makes one of the two enough, takes in a third, and goes back', () => {
    const v = start(s => { s.chips = [T(1), T(2), T(3)] }); turn(v, 'T1', 'T2'); expect(all(v)).toBe('(T3 and (T1 or T2))')
    turn(v, 'T3', '(T1 or T2)'); expect(all(v)).toBe('(T1 or T2 or T3)'); expect(v.sets[0].groups).toHaveLength(1)
    expect(question(v).filter).toEqual({ all: [{ any: [1, 2, 3].map(i => ({ field: 'tags', op: 'any', value: [i], children: true })) }] })
    each(v, v.sets[0], v.sets[0].groups![0]); expect(all(v)).toBe('(T1 and T2 and T3)'); expect(v.sets[0].groups).toEqual([])
  })
  it('makes one group of two, and leaves one alone that says more', () => {
    const v = start(s => { s.chips = [T(1), T(2), T(3), T(4, true)] }); turn(v, 'T1', 'T2'); turn(v, 'T3', 'T4'); expect(all(v)).toBe('((T1 or T2) and (T3 or not T4))')
    turn(v, '(T1 or T2)', '(T3 or T4)'.replace('T4', 'not T4')); expect(all(v)).toBe('(T3 or not T4 or T1 or T2)'); expect(v.sets[0].groups).toHaveLength(1)
    const w = start(s => { s.chips = [T(5)] }); addGroup(w); choose(target(w), T(1), false); choose(target(w), T(2), false); target(w).not = true; closeGroup(w)
    turn(w, 'T5', '(T1 or T2)'); expect(all(w)).toBe('(T5 or not (T1 or T2))')
  })
  it('moves conditions, single parts and what is switched off as they are', () => {
    const c = (text: string) => ({ field: text, op: 'eq', value: 1, text }), v = start(s => { s.conds = [c('A'), c('B'), c('C')]; s.height = 2000; s.unplayed = s.fav = true; s.r.min = ['5', '9']; s.away = ['fav', 'min']; s.saved = { name: 'Mine', filter: { field: 'id', op: 'any', value: [3] } } })
    turn(v, 'A', 'B'); turn(v, 'Favourites', '(A or B)'); expect(v.sets[0].groups![0].conds!.map(x => x.text)).toEqual(['A', 'B']); expect([v.sets[0].groups![0].away, v.sets[0].away]).toEqual([['fav'], ['min']])
    for (const t of ['4K', 'Not watched yet', 'Mine', 'Length 5 to 9 min', 'C']) either(v, v.sets[0], part(v.sets[0], t), joined(v.sets[0], parts(v.sets[0])).all.at(-1))
    const g = v.sets[0].groups![0]; expect(parts(v.sets[0])).toHaveLength(1); expect(parts(g)).toHaveLength(8); expect(parts(g).filter(p => p.off).map(p => p.key).sort()).toEqual(['fav', 'min'])
    each(v, v.sets[0], g); expect(parts(v.sets[0])).toHaveLength(8); expect(v.sets[0].height).toBe(2000)
  })
  it('keeps together what is one thing: any of several studios, and what one performer has to fit', () => {
    const v = start(s => { s.chips = [{ kind: 'studio', id: 1, name: 'S1', not: false }, T(1), { kind: 'studio', id: 2, name: 'S2', not: false }] }); either(v, v.sets[0], joined(v.sets[0]).all[0], part(v.sets[0], 'T1')); expect(all(v)).toBe('(S1 or S2 or T1)')
    const w = start(s => { s.chips = [T(1), { kind: 'w.hair', id: 'red', name: 'Red', not: false }]; s.r.wage = ['20', ''] }); turn(w, 'T1', 'Performer: Red'); expect(all(w)).toBe('(T1 or (Performer: Red and Performer’s age 20 or more))')
  })
  const red = (id = 'red', not = false): Chip => ({ kind: 'w.hair', id, name: id, not }), AGE = 'Performer’s age 37 or more', CUP = 'Performer’s cup H or more', age = { age: [37, null] }, cup = { cup: [8, null] }, hair = { in: { hair: ['red'] } }
  const person = (...chips: Chip[]) => start(s => { s.chips = chips; s.r = { wage: ['37', ''], wcup: ['8', ''] } }), asks = (v: View) => question(v).filter
  it('turns the word between two things asked of a performer, and back', () => {
    const v = person(); expect(asks(v)).toEqual({ all: [{ performer: { ...age, ...cup } }] }); turn(v, AGE, CUP); expect(all(v)).toBe(`(${AGE} or ${CUP})`); expect(asks(v)).toEqual({ all: [{ any: [{ performer: age }, { performer: cup }] }] })
    each(v, v.sets[0], v.sets[0].groups![0]); expect(all(v)).toBe(`(${AGE} and ${CUP})`); expect(asks(v)).toEqual({ all: [{ performer: { ...age, ...cup } }] })
  })
  it('adds what is chosen after "or" as one that is enough, also for a performer', () => {
    const v = start(s => { s.r.wage = ['37', ''] }); v.at = turn(v, AGE).id; target(v).r.wcup = ['8', '']; closeGroup(v); expect(all(v)).toBe(`(${AGE} or ${CUP})`)
    const w = blank(); addGroup(w); target(w).chips.push(red(), red('blond'), red('grey', true), red('bald', true)); target(w).r.wcup = ['8', '']; closeGroup(w)
    expect(asks(w)).toEqual({ all: [{ any: [{ performer: { in: { hair: ['red', 'blond'] } } }, { performer: { out: { hair: ['grey'] } } }, { performer: { out: { hair: ['bald'] } } }, { performer: cup }] }] })
  })
  it('stays with the same performer for the rest that is asked', () => {
    const v = person(red()); turn(v, AGE, CUP); expect(all(v)).toBe(`(Performer: red and (${AGE} or ${CUP}))`); expect(asks(v)).toEqual({ all: [{ performer: hair }, { any: [{ performer: { ...hair, ...age } }, { performer: { ...hair, ...cup } }] }] })
    // Another kind of the same goes along, and two answers to one question are about two performers.
    const g = v.sets[0].groups![0]; g.chips.push({ ...red('Large'), kind: 'w.butt' }, red('blond')); v.sets[0].r.wage = ['', '50']
    expect((asks(v) as { all: { any: unknown }[] }).all[1].any).toEqual([{ performer: { in: { hair: ['red'], butt: ['Large'] }, age: [null, 50] } }, { performer: { in: { hair: ['blond'] } } }, { performer: age }, { performer: { ...hair, age: [null, 50], ...cup } }])
    // Leaving out what is in the group has nothing to do with the one beside it.
    g.not = true; expect(JSON.stringify(asks(v))).toContain(JSON.stringify({ performer: cup }))
  })
  it('keeps one who fits all as one beside others, until that word is turned too', () => {
    const v = person(T(1)); either(v, v.sets[0], ...(joined(v.sets[0]).all as [Part, Joined])); expect(all(v)).toBe(`(T1 or (${AGE} and ${CUP}))`); expect(asks(v)).toEqual({ all: [{ any: [{ field: 'tags', op: 'any', value: [1], children: true }, { performer: { ...age, ...cup } }] }] })
    const g = v.sets[0].groups![0]; v.sets[0].chips.push(red()); either(v, v.sets[0], part(v.sets[0], 'Performer: red'), joined(v.sets[0], parts(v.sets[0])).all.at(-1)); expect(g.groups!.map(x => x.chips.map(c => c.id))).toEqual([['red']]); g.groups = []
    loosen(g); expect(all(v)).toBe(`(T1 or ${AGE} or ${CUP})`)
    // What one has to fit together stays together beside something else about a performer.
    const w = person(T(1)); turn(w, 'T1', undefined); w.sets[0].groups![0].r.wcm = ['170', '']; either(w, w.sets[0], joined(w.sets[0]), joined(w.sets[0], parts(w.sets[0])).all.at(-1)); expect(all(w)).toBe(`(T1 or Performer’s height 170 cm or more or (${AGE} and ${CUP}))`)
  })
  it('puts two lengths beside each other as groups, and one alone needs none', () => {
    const v = start(s => { s.r.min = ['5', '9'] }); v.at = turn(v, 'Length 5 to 9 min').id; choose(target(v), T(1), false); closeGroup(v); v.sets[0].r.min = ['20', '']
    either(v, v.sets[0], part(v.sets[0], 'Length 20 min or more'), joined(v.sets[0], parts(v.sets[0])).all.at(-1)); expect(all(v)).toBe('(T1 or Length 5 to 9 min or Length 20 min or more)')
    const w = start(s => { s.chips = [T(1), T(2)] }); w.at = turn(w, 'T1').id; expect(all(w)).toBe('(T2 and T1)'); closeGroup(w); expect([w.sets[0].groups, all(w)]).toEqual([[], '(T2 and T1)'])
  })
})
