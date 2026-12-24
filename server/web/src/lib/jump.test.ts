import { expect, test } from 'vitest'
import { EDGE, lap, signed, turned } from './jump'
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
