import { expect, it } from 'vitest'
import { FIELD } from './backdrop'
import { SCENES, scene, shift, view } from './planes'
import { BACKDROPS } from './themes'
it('draws every scene the same each time, with few paths and only the theme\'s colours', () => {
  for (const [name, draw] of Object.entries(SCENES)) {
    const s = draw(), pieces = s.planes.flatMap(p => p.pieces), text = JSON.stringify(s)
    expect(s, name).toEqual(draw()); expect(BACKDROPS.map(b => b.id), name).toContain(name)
    expect(s.planes.length, name).toBeLessThan(10); expect(pieces.length, name).toBeLessThan(40); expect(text.length, name).toBeLessThan(400_000)
    for (const p of pieces) { expect(p.d, name).toMatch(/^M[-\d]/); expect(p.d, name).not.toMatch(/NaN|undefined/) }
    expect(text, name).not.toMatch(/#[0-9a-f]{3}|rgb|null/)
  }
})
it('is drawn once, and only for the ones it knows', () => {
  expect(scene('arches')).toBe(scene('arches')); expect(scene('facets')).toBeNull(); expect(scene('')).toBeNull()
})
it('shows the whole width on a wide window, and what matters on a narrow one', () => {
  expect(view(1100, 1600, 1000)).toEqual({ x: 0, y: 0, ...FIELD })
  expect(view(1100, 1600, 500)).toEqual({ x: 0, y: 250, w: 1600, h: 500 })
  expect(view(1100, 400, 800)).toEqual({ x: 850, y: 0, w: 500, h: 1000 })
  expect(view(1500, 400, 800).x).toBe(1100); expect(view(10, 400, 800).x).toBe(0)
})
it('shifts less and less on a long page', () => {
  expect(shift(-50)).toBe(0); expect(shift(0)).toBe(0); expect(shift(1400)).toBeCloseTo(0.632, 3); expect(shift(1e6)).toBe(1)
})
