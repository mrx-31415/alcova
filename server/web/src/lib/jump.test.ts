import { expect, test, vi } from 'vitest'
import { RINGS, follow, lap, signed, turned } from './jump'
test('a turn is finer the closer it is to the middle', () => {
  expect([5, 30, 65, 110].map(r => lap(1800, r))).toEqual([{ seconds: 0, name: '' }, { seconds: 10, name: 'Fine' }, { seconds: 45, name: 'Medium' }, { seconds: 450, name: 'Fast' }])
  // A short video still moves, and a long one can still be aimed at.
  expect([lap(60, 110).seconds, lap(9000, 110).seconds]).toEqual([90, 900])
  // Along an edge it stays what it was.
  const [fine, medium] = RINGS.map(x => x.to)
  expect([lap(1800, fine + 5, 'Fine').name, lap(1800, fine + 9, 'Fine').name, lap(1800, fine - 5, 'Medium').name, lap(1800, fine - 9, 'Medium').name]).toEqual(['Fine', 'Medium', 'Medium', 'Fine'])
  expect([lap(1800, medium + 5, 'Medium').name, lap(1800, medium + 9, 'Medium').name, lap(1800, medium - 5, 'Fast').name, lap(1800, medium - 9, 'Fast').name]).toEqual(['Medium', 'Fast', 'Fast', 'Medium'])
  // A quick finger can skip the circle between.
  expect([lap(1800, 120, 'Fine').name, lap(1800, 20, 'Fast').name]).toEqual(['Fast', 'Fine'])
})
test('a turn goes the shorter way round', () => {
  expect(turned(0, Math.PI / 2)).toBeCloseTo(0.25); expect(turned(3, -3)).toBeCloseTo((2 * Math.PI - 6) / (2 * Math.PI)); expect(turned(-3, 3)).toBeLessThan(0)
  expect([signed(2.34), signed(-30), signed(95)]).toEqual(['+2.3 s', '−30 s', '+1:35'])
})
test('small steps ask for a frame near the place, large ones for the quickest, and a rest for the exact one', async () => {
  vi.useFakeTimers(); vi.stubGlobal('window', globalThis); const asked: string[] = []
  vi.stubGlobal('fetch', async (u: string) => { asked.push(u); return new Response('x') })
  const f = follow((at, exact, near) => `${at} ${exact ? 'exact' : near ? 'near' : 'quick'}`, () => {})
  f.to(5, true); await vi.advanceTimersByTimeAsync(50); f.to(90); await vi.advanceTimersByTimeAsync(50); f.to(91, true); await vi.advanceTimersByTimeAsync(400); f.stop()
  expect(asked).toEqual(['5 near', '90 quick', '91 near', '91 exact']); vi.unstubAllGlobals(); vi.useRealTimers()
})
