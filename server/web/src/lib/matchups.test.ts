import { describe, expect, it } from 'vitest'
import { after, ask, begin, board, filled, order, over, placed, slots, two, type One, type Run, type Two, type World } from './matchups'

/** `n` performers; the one with the lower id is the better one. */
function world(n: number, more: Partial<World> = {}): World {
  const all: One[] = Array.from({ length: n }, (_, i) => ({ id: i + 1, name: `P${i + 1}`, scenes: 1 + ((i * 7) % 20), favorite: i % 5 === 0, rating: i % 4 ? null : 60 }))
  return { all, by: new Map(all.map(o => [o.id, o])), ladder: [], picks: new Map(), met: new Map(), later: new Set(), given: [], ...more }
}
const better = ([l, r]: Two): 'left' | 'right' => (l < r ? 'left' : 'right')
function play(s: Run, w: World, most = 100) { const asked: Two[] = []; for (let t = ask(s, w); t && asked.length < most; t = ask(s, w)) { asked.push(t); s = after(s, w, t, better(t)) } return { s, asked } }

describe('who meets whom', () => {
  it('asks something new every time, and nobody twice in a row', () => {
    for (const mode of ['mixed', 'new'] as const) {
      const w = world(40, { met: new Map([[two(1, 6), 1]]), later: new Set([two(1, 11)]) }), { asked } = play(begin[mode](), w, 60), keys = asked.map(t => two(...t))
      expect(asked.length).toBe(60); expect(new Set(keys).size).toBe(60)
      expect(keys).not.toContain(two(1, 6)); expect(keys).not.toContain(two(1, 11))
      for (let i = 1; i < asked.length; i++) expect(asked[i].some(x => asked[i - 1].includes(x))).toBe(false)
    }
  })
  it('stops when everything among a few was asked', () => {
    expect(play(begin.mixed(), world(4)).asked.length).toBe(6)
    expect(ask(begin.mixed(), world(1))).toBeNull(); expect(ask(begin.mixed(), world(0))).toBeNull()
  })
  it('takes what a plugin made ahead first, but only of those who are in question', () => {
    const w = world(20, { given: [[99, 1], [3, 4], [4, 5], [7, 8]] }), { asked } = play(begin.mixed(), w, 2)
    expect(asked).toEqual([[3, 4], [7, 8]])
  })
  it('gives those without picks their place first', () => {
    const w = world(12, { ladder: [1, 2, 3, 4], picks: new Map([1, 2, 3, 4].map(i => [i, 5])) }), { asked } = play(begin.new(), w, 4)
    expect(placed(w)).toBe(4); for (const t of asked) expect(t.some(x => x > 4)).toBe(true)
  })
  it('finds the place of one who climbs in a few picks', () => {
    const w = world(41, { ladder: Array.from({ length: 40 }, (_, i) => (i < 12 ? i + 1 : i + 2)) }), { s, asked } = play(begin.climb(w, 13), w)
    expect(over(s)).toBe(true); expect(s).toMatchObject({ lo: 12, hi: 12 }); expect(asked.length).toBeLessThan(7); for (const t of asked) expect(t).toContain(13)
    // Not now takes someone next to them instead, and both the same is a place too.
    const c = begin.climb(w, 13), t = ask(c, w)!, d = after(c, w, t, 'later')
    expect(ask(d, w)).not.toEqual(t); expect(d).toMatchObject({ n: 0, done: false }); expect(over(after(c, w, t, 'tie'))).toBe(true)
  })
  it('keeps the crown until someone wins, who then has it', () => {
    const w = world(30, { ladder: [5, 1, 9], met: new Map([[two(1, 5), 5]]) }), s = begin.crown(w)
    expect(s.id).toBe(5); expect(s.left.length).toBe(10); expect(s.left).not.toContain(1)
    const kept = after(s, w, ask(s, w)!, 'left'); expect(kept).toMatchObject({ id: 5, streak: 1, kings: [5] })
    const t = ask(kept, w)!, taken = after(kept, w, t, 'right'); expect(taken).toMatchObject({ id: t[1], streak: 1, kings: [5, t[1]] })
    expect(over(play(s, w).s)).toBe(true); expect(begin.crown(w, 9).id).toBe(9)
  })
  it('shows every match of a cup, also those decided before', () => {
    const w = world(20), c = begin.cup(w, 8), first = board(c); expect(first.map(r => r.length)).toEqual([4, 2, 1]); expect(first[0][0]).toMatchObject({ a: c.order[0], b: c.order[1], won: undefined }); expect(first[1][0].a).toBeUndefined()
    const { s } = play(c, w), all = board(s as typeof c); expect(all.flat().every(m => m.won && [m.a, m.b].includes(m.won))).toBe(true); expect(all[2][0].won).toBe((s as typeof c).round[0])
    const known = world(20, { met: new Map([[two(c.order[0], c.order[1]), c.order[1]]]) }); expect(board(begin.cup(known, 8))[1][0].a).toBe(c.order[1])
  })
  it('stops a quick round when its time is up', () => {
    const w = world(20), s = begin.quick(); expect(ask(s, w)).toHaveLength(2); expect(over(s)).toBe(false); expect(ask({ ...s, over: true }, w)).toBeNull(); expect(over({ ...s, over: true })).toBe(true)
  })
  it('fills the slots by a third for each pick', () => {
    const w = world(20), of = slots(w, 4); expect(of).toHaveLength(4); w.picks = new Map([[of[0].id, 3], [of[1].id, 1], [of[2].id, 9]]); expect(filled(w, of)).toBeCloseTo(7 / 12); expect(slots(w, 4)).toEqual(of)
  })
  it('knows how a final ended, and nothing of the rounds before', () => {
    const w = world(20)
    for (const says of ['left', 'tie', 'later'] as const) { let s: Run = begin.cup(w, 8); for (let t = ask(s, w); t; t = ask(s, w)) { const last = s.mode === 'cup' && s.round.length === 2; s = after(s, w, t, last ? says : 'left'); if (!last) expect(s).toMatchObject({ final: undefined }) } expect(s).toMatchObject({ final: says }) }
  })
  it('plays a cup until one is left, without asking what was picked before', () => {
    const w = world(20), { s, asked } = play(begin.cup(w, 16), w)
    expect(over(s)).toBe(true); expect(asked.length).toBe(15); expect(s).toMatchObject({ round: [Math.min(...order(w).slice(0, 16))] })
    const [a, b, c, d] = order(w), known = world(20, { met: new Map([[two(a, b), a], [two(c, d), c]]) }), again = play(begin.cup(known, 8), known)
    expect(again.asked.length + (again.s as { earlier: number }).earlier).toBe(7); expect((again.s as { earlier: number }).earlier).toBeGreaterThan(1)
    expect(begin.cup(w, 8, 3).order).not.toEqual(begin.cup(w, 8, 4).order)
  })
})
