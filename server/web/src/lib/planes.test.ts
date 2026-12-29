import { expect, it } from 'vitest'
import { FIELD } from './backdrop'
import { KNOBS, full } from './tune'
import { SCENES, scene, shift, view } from './planes'
import { BACKDROPS } from './themes'
it('draws every scene the same each time, with few paths and only the theme\'s colours', () => {
  for (const [name, draw] of Object.entries(SCENES)) {
    const ours = full(name), s = draw(ours), pieces = s.planes.flatMap(p => p.pieces), text = JSON.stringify(s)
    expect(s, name).toEqual(draw(ours)); expect(BACKDROPS.map(b => b.id), name).toContain(name)
    expect(s.planes.length, name).toBeLessThan(10); expect(pieces.length, name).toBeLessThan(110); expect(text.length, name).toBeLessThan(650_000)
    for (const p of pieces) { expect(p.d, name).toMatch(/^M[-\d]/); expect(p.d, name).not.toMatch(/NaN|undefined/) }
    expect(text, name).not.toMatch(/#[0-9a-f]{3}|rgb|null/)
  }
})
it('is drawn once, and only for the ones it knows', () => {
  expect(scene('arches')).toBe(scene('arches', { strength: 50, movement: 0, mirrored: true })); expect(scene('arches', { draw: 1 })).not.toEqual(scene('arches'))
  const early = scene('swell'); for (let draw = 1; draw < 60; draw++) scene('arches', { draw })
  expect(scene('swell')).toEqual(early); expect(scene('swell')).not.toBe(early)
  expect(scene('facets')).toBeNull(); expect(scene('')).toBeNull()
})
it('draws well at both ends of every setting, in other drawings too', () => {
  for (const [name, { amount, shape }] of Object.entries(KNOBS)) for (let draw = 0; draw < 12; draw++) {
    const s = scene(name, { draw, amount: amount.range[draw % 2], shape: shape.range[draw % 4 < 2 ? 0 : 1], colour: 1 + (draw % 3) })!, text = JSON.stringify(s)
    expect(text, `${name} ${draw}`).not.toMatch(/NaN|Infinity|null|undefined/); expect(text.length).toBeLessThan(1_400_000); expect(s.planes.length).toBeGreaterThan(1)
    expect(s.focus).toBeGreaterThan(-300); expect(s.focus).toBeLessThan(1900)
  }
}, 30_000) // Some three hundred drawings, which take a while on a busy computer.
it('shows the whole width on a wide window, and what matters on a narrow one', () => {
  expect(view(1100, 1600, 1000)).toEqual({ x: 0, y: 0, ...FIELD })
  expect(view(1100, 1600, 500)).toEqual({ x: 0, y: 250, w: 1600, h: 500 })
  expect(view(1100, 400, 800)).toEqual({ x: 850, y: 0, w: 500, h: 1000 })
  expect(view(1500, 400, 800).x).toBe(1100); expect(view(10, 400, 800).x).toBe(0)
})
it('shifts less and less on a long page', () => {
  expect(shift(-50)).toBe(0); expect(shift(0)).toBe(0); expect(shift(1400)).toBeCloseTo(0.632, 3); expect(shift(1e6)).toBe(1)
})
