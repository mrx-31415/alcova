import { expect, test, vi } from 'vitest'
import { EDGE, follow, lap, signed, turned } from './jump'
test('a turn is fine near the middle and fast on the outer circle', () => {
  expect([lap(1800, 5), lap(1800, 40), lap(1800, 110)]).toEqual([{ seconds: 0, name: '' }, { seconds: 30, name: 'Fine' }, { seconds: 300, name: 'Fast' }])
  // A short video still moves, and a long one can still be aimed at.
  expect([lap(60, 110).seconds, lap(9000, 110).seconds]).toEqual([60, 600])
  // Along the edge it stays what it was.
  expect([lap(1800, EDGE + 5, 'Fine').name, lap(1800, EDGE + 11, 'Fine').name, lap(1800, EDGE - 5, 'Fast').name, lap(1800, EDGE - 11, 'Fast').name]).toEqual(['Fine', 'Fast', 'Fast', 'Fine'])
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
