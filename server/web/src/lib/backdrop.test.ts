import { expect, it } from 'vitest'
import { DRAWN, FIELD, facets, hue, stars } from './backdrop'
it('draws the same shapes every time, and covers the whole field with facets', () => {
  for (const [name, draw] of Object.entries(DRAWN)) {
    const all = draw()
    expect(all, name).toEqual(draw()); expect(all.length, name).toBeLessThan(400)
    for (const s of all) { expect(s.d, name).toMatch(/^M[-\d]/); expect(s.d, name).not.toContain('NaN') }
  }
  expect(stars()).toEqual(stars())
  const all = facets().flatMap(f => f.d.match(/-?\d+ -?\d+/g)!.map(p => p.split(' ').map(Number)))
  expect(Math.min(...all.map(p => p[0]))).toBeLessThan(0); expect(Math.max(...all.map(p => p[0]))).toBeGreaterThan(FIELD.w)
  expect(Math.min(...all.map(p => p[1]))).toBeLessThan(0); expect(Math.max(...all.map(p => p[1]))).toBeGreaterThan(FIELD.h)
  expect(facets().length + stars().lines.length).toBeLessThan(700)
})
it('uses only the theme\'s colours', () => {
  expect(hue(0, 0, 1)).toBe('color-mix(in oklab,color-mix(in oklab,var(--accent) 100%,var(--accent2)) calc(var(--deep) * 1.00),var(--bg))')
  expect(hue(9999, 9999, 0.5)).toContain('var(--accent2) 45%,var(--accent3)')
})
