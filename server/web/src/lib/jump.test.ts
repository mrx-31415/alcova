import { expect, test, vi } from 'vitest'
import { RINGS, follow, lap, pace, signed, turned, unknown } from './jump'
test('a turn is finer near the middle', () => {
  expect([5, 25, 60, 200].map(r => lap(r))).toEqual([{ seconds: 0, name: '' }, { seconds: 10, name: 'Fine' }, { seconds: 45, name: 'Coarse' }, { seconds: 45, name: 'Coarse' }])
  // Along the edge it stays what it was.
  const edge = RINGS[0].to
  expect([lap(edge + 5, 'Fine').name, lap(edge + 9, 'Fine').name, lap(edge - 5, 'Coarse').name, lap(edge - 9, 'Coarse').name]).toEqual(['Fine', 'Coarse', 'Coarse', 'Fine'])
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
test('the wheel is pointed out until it was turned twice, or shown three times', () => {
  expect([unknown(0), unknown(1, 2), unknown(2), unknown(0, 3)]).toEqual([true, true, false, false])
})
test('two fingers go further the faster they slide, within limits', () => {
  expect([pace(0.1), pace(0.5), pace(1), pace(50)]).toEqual([0.02, 0.02, 0.04, 0.2])
})
