import { expect, test } from 'vitest'
import { below, beside, columns, MOST, paged, ring, tall, under } from './wheel'
const SCREENS = [[320, 568], [390, 844], [844, 390], [768, 1024], [1920, 1080]]
test('nothing touches or leaves the screen, wherever the finger is', () => {
  for (const [w, h] of SCREENS) for (let n = 1; n <= MOST; n++) for (const [x, y] of [[0, 0], [w, h], [w / 2, h / 2], [w, 0]]) {
    const r = ring(n, { x, y }, w, h), all = [r, ...r.spots]
    expect(r.spots).toHaveLength(n)
    all.forEach((p, i) => {
      expect(p.x - r.size / 2, `${w}x${h} ${n}`).toBeGreaterThanOrEqual(0); expect(p.x + r.size / 2).toBeLessThanOrEqual(w); expect(p.y - r.size / 2).toBeGreaterThanOrEqual(0); expect(p.y + r.size / 2).toBeLessThanOrEqual(h)
      for (const q of all.slice(i + 1)) expect(Math.max(Math.abs(p.x - q.x), Math.abs(p.y - q.y)), `${w}x${h} ${n}`).toBeGreaterThanOrEqual(r.size)
    })
  }
})
test('two columns stay on the screen and apart, with room for a name above each', () => {
  for (const [w, h] of SCREENS) for (const [x, y] of [[0, 0], [w, h], [w / 2, h / 2]]) for (const [a, b] of [[tall(w, h), 1], [1, tall(w, h)], [tall(w, h), tall(w, h)]]) {
    const r = columns(a, b, { x, y }, w, h), all = [r, ...r.spots]
    expect(r.spots).toHaveLength(a + b); for (const p of r.heads) expect(p.y, `${w}x${h}`).toBeGreaterThanOrEqual(30)
    all.forEach((p, i) => { expect(p.x - r.size / 2, `${w}x${h}`).toBeGreaterThanOrEqual(0); expect(p.x + r.size / 2).toBeLessThanOrEqual(w); expect(p.y - r.size / 2).toBeGreaterThanOrEqual(0); expect(p.y + r.size / 2).toBeLessThanOrEqual(h); for (const q of all.slice(i + 1)) expect(Math.max(Math.abs(p.x - q.x), Math.abs(p.y - q.y))).toBeGreaterThanOrEqual(r.size) })
  }
})
test('beside something are the others below what it is under', () => {
  const list = [{ id: 'lace', name: 'Lace' }, { id: 'sock', name: 'Socks' }, { id: 'ls', name: 'Lace socks', parents: ['sock', 'lace'] }, { id: 'lb', name: 'Lace bra', parents: ['lace'] }, { id: 'lt', name: 'Lace top', parents: ['lace'] }, { id: 'ss', name: 'Sheer socks', parents: ['sock'] }, { id: 'one', name: 'Hat' }], all = new Map(list.map(c => [c.id, c])), kids = below(list)
  expect(beside('ls', all, kids)).toEqual([{ name: 'Lace', ids: ['lb', 'lt'] }, { name: 'Socks', ids: ['ss'] }]); expect(beside('lb', all, kids)).toEqual([{ name: 'Lace', ids: ['ls', 'lt'] }]); expect([beside('one', all, kids), beside('gone', all, kids)]).toEqual([[], []])
})
test('with room it opens around the finger, the first on top', () => { const r = ring(4, { x: 400, y: 500 }, 768, 1024); expect([r.x, r.y]).toEqual([400, 500]); expect(r.spots[0].x).toBe(400); expect(r.spots[0].y).toBeLessThan(500); expect(r.spots[1].x).toBeGreaterThan(400) })
test('a finger is on the nearest, on the middle, or out of it', () => {
  const r = ring(6, { x: 195, y: 500 }, 390, 844)
  r.spots.forEach((p, i) => expect(under(r, { x: p.x + 5, y: p.y - 5 })).toBe(i))
  expect(under(r, { x: r.x + 3, y: r.y })).toBe(-1); expect(under(r, { x: r.x, y: 5 })).toBeUndefined()
})
test('more than fit come on the next page, and then the first again', () => {
  const all = Array.from({ length: 10 }, (_, i) => i)
  expect(paged(all.slice(0, 8), 0)).toEqual({ shown: all.slice(0, 8), more: false })
  expect(paged(all, 0)).toEqual({ shown: all.slice(0, 7), more: true }); expect(paged(all, 1).shown).toEqual([7, 8, 9]); expect(paged(all, 2).shown).toEqual(all.slice(0, 7))
})
test('what is below each comes from its parents, those that are there', () => expect([...below([{ id: 'a' }, { id: 'b', parents: ['a', 'a', 'gone', 'b'] }, { id: 'c', parents: ['b', 'a'] }])]).toEqual([['a', ['b', 'c']], ['b', ['c']]]))
